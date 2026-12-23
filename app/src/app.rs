//! Nối giao diện (Slint) với engine. Mọi trạng thái ứng dụng nằm ở luồng giao diện;
//! việc nặng chạy ở luồng khác rồi gửi kết quả về bằng `on_ui`.
mod backdrops;
mod check;
mod effects;
mod library;
mod settings;
mod shortcuts;
mod update;

use crate::store::Store;
use crate::*;
use pb_engine::camera::{Camera, CameraDevice, CameraEvent, CameraMode, list_devices};
use pb_engine::compose::{self, ComposeInput, Composer, EXPORT_SCALE, Layout, Placed};
use pb_engine::engine::{Engine, EnginePaths, Events, Raw, Settings, Stats, Style, ArDef, load_ar};
use pb_engine::filters;
use pb_engine::frame::Frame;
use pb_engine::gpu::{Gpu, wgpu};
use pb_engine::lang::{self, tr, trf};
use pb_engine::params::{BG_COLORS, DEFS, LIP_COLORS, P};
use pb_engine::pose::{self, Pose};
use pb_engine::sound::{self, Sound};
use image::RgbaImage;
use slint::{Color, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel, Weak};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

type Pixels = SharedPixelBuffer<Rgba8Pixel>;
type Shots = Vec<Option<Arc<RgbaImage>>>;
/// Đánh dấu yêu cầu xử lý lại ảnh đã chụp (khác với ảnh vừa bấm máy).
const REDO: u64 = 1 << 63;
const AUTO: &str = DEFS[P::AUTO as usize].key;
const AUTO_MIN: f32 = 5.0;

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Some(app) = a.borrow_mut().as_mut() {
            f(app)
        }
    })
}
pub fn on_ui(f: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with_app(f));
}
fn later(ms: u64, f: impl FnOnce(&mut App) + 'static) {
    Timer::single_shot(Duration::from_millis(ms), move || with_app(f));
}
fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(f);
}

/// Lượt chụp đang diễn ra.
struct Shoot {
    slots: VecDeque<usize>,
    waiting: usize,
    /// Chụp lại một tấm: huỷ thì quay về màn ghép, giữ ảnh cũ.
    retake: bool,
}

struct Sticker {
    uid: i32,
    at: Placed,
    image: Image,
    ratio: f32,
}

/// Gợi ý tạo dáng.
#[derive(Default)]
struct Coach {
    on: bool,
    all: Vec<Pose>,
    thumbs: HashMap<usize, Image>,
    /// Dáng hợp với nhóm hiện tại, theo thứ tự nên thử.
    order: Vec<usize>,
    at: usize,
    /// Số người đang dùng để gợi ý và số người mới thấy (phải ổn định một lúc mới đổi).
    people: usize,
    seen: usize,
    seen_since: Option<Instant>,
    /// id dáng đang gợi ý.
    current: String,
    score: f32,
    hint: String,
    hint_next: String,
    hint_since: Option<Instant>,
    ticked: Option<Instant>,
}

pub struct App {
    ui: Weak<AppWindow>,
    pub engine: Arc<Engine>,
    composer: Arc<Composer>,
    store: Store,
    dirty: bool,

    devices: Vec<CameraDevice>,
    modes: Vec<CameraMode>,
    camera: Option<Camera>,
    camera_link: String,
    camera_gen: u64,
    turns: Arc<AtomicU8>,
    /// Camera mà người dùng đã tự xoay tay: không tự xoay nữa.
    turned_by_hand: Option<String>,
    pub synthetic: bool,
    last_frame: Instant,
    minimized: bool,
    stats: Stats,

    stills: Vec<PathBuf>,
    still_gen: u64,

    layout: &'static Layout,
    shots: Shots,
    /// Bản gốc của từng tấm để chỉnh lại sau khi chụp.
    raws: Vec<Option<Arc<Raw>>>,
    redo_gen: u64,
    redo_left: usize,
    redo: Timer,
    coach: Coach,
    library: library::Library,
    panel: settings::Panel,
    backdrops: backdrops::Backdrops,
    updates: update::Updates,
    effects: effects::Effects,
    /// Thư mục model AI.
    models: PathBuf,
    /// Đang lưu để thoát.
    leaving: bool,
    /// Các tấm lẻ của lượt này đã ghi ra thư mục.
    singles_saved: bool,
    paused: bool,
    /// Lúc bắt đầu hiện màn chờ; None = đã vào app.
    loading: Option<Instant>,
    machine: settings::Machine,
    /// Số lần sửa tấm ghép và số lần sửa đã được lưu: lệch nhau là còn thay đổi chưa lưu.
    edits: u64,
    saved_edits: u64,
    /// Phụ kiện AR: đồ đã tải trước, đồ có sẵn sau. `ar_images` cùng thứ tự.
    ar_defs: Vec<ArDef>,
    ar_images: Vec<Image>,
    shoot: Option<Shoot>,
    shoot_gen: u64,
    ticker: Timer,

    stickers: Vec<Sticker>,
    next_uid: i32,
    caption: String,
    date: String,
    studio: mpsc::Sender<Box<dyn FnOnce() + Send>>,
    preview_gen: Arc<AtomicU64>,
    thumbs_gen: Arc<AtomicU64>,
    frame_thumbs: HashMap<String, Image>,
    filter_thumbs: HashMap<&'static str, Image>,
    sticker_thumbs: HashMap<String, Image>,
    thumbs_at: Option<Instant>,
    thumbs_had_face: bool,

    params: Rc<VecModel<ParamInfo>>,
    shots_model: Rc<VecModel<ShotInfo>>,
    placed_model: Rc<VecModel<PlacedSticker>>,
    toast: Timer,
    clock: Timer,
}

// ------------------------------------------------------------------ cầu nối engine -> UI

#[derive(Default)]
struct Bridge {
    latest: Mutex<Option<(wgpu::Texture, Stats)>>,
    pending: AtomicBool,
}
struct Sink(Arc<Bridge>);

impl Events for Sink {
    fn on_frame(&self, tex: wgpu::Texture, stats: Stats) {
        *self.0.latest.lock().unwrap() = Some((tex, stats));
        // UI bận thì chỉ giữ khung mới nhất, không xếp hàng.
        if !self.0.pending.swap(true, Relaxed) {
            let b = self.0.clone();
            on_ui(move |a| {
                b.pending.store(false, Relaxed);
                if let Some((t, s)) = b.latest.lock().unwrap().take() {
                    a.show_frame(t, s);
                }
            });
        }
    }
    fn on_shot(&self, ticket: u64, img: Result<(RgbaImage, Arc<Raw>)>) {
        let r = img.map(|(i, raw)| (thumbnail(&i, 320), Arc::new(i), raw));
        on_ui(move |a| if ticket & REDO != 0 { a.redo_done(ticket, r) } else { a.shot_done(ticket, r) });
    }
    fn on_turn(&self, turns: u8) {
        on_ui(move |a| a.auto_turn(turns));
    }
    fn on_gesture(&self) {
        on_ui(|a| if a.gesture_ready() { a.start_capture() });
    }
    fn on_error(&self, msg: String) {
        on_ui(move |a| a.toast(&msg, true));
    }
}

fn pixels(data: &[u8], w: u32, h: u32) -> Pixels {
    Pixels::clone_from_slice(data, w, h)
}
fn thumbnail(i: &RgbaImage, w: u32) -> Pixels {
    let t = image::imageops::thumbnail(i, w, (w * i.height() / i.width()).max(1));
    pixels(&t, t.width(), t.height())
}
fn categories(v: impl IntoIterator<Item = (String, String)>) -> ModelRc<CategoryInfo> {
    ModelRc::new(VecModel::from(v.into_iter().map(|(id, name)| CategoryInfo { id: id.into(), name: name.into() }).collect::<Vec<_>>()))
}
fn colors(v: &[[u8; 3]]) -> ModelRc<Color> {
    ModelRc::new(VecModel::from(v.iter().map(|c| Color::from_rgb_u8(c[0], c[1], c[2])).collect::<Vec<_>>()))
}
fn strings(v: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

const FRAME_CATS: &[(&str, &str)] = &[
    ("all", "Tất cả"), ("basic", "Cơ bản"), ("cute", "Dễ thương"), ("love", "Tình yêu"), ("tet", "Tết"), ("noel", "Giáng sinh"),
    ("halloween", "Halloween"), ("trungthu", "Trung thu"), ("birthday", "Sinh nhật"), ("party", "Tiệc"), ("wedding", "Cưới"),
    ("retro", "Hoài cổ"), ("season", "Bốn mùa"), ("text-bubble", "Bong bóng"), ("sparkle", "Lấp lánh"), ("food", "Món ngon"),
    ("graduation", "Tốt nghiệp"), ("festive", "Lễ hội"), ("y2k", "Y2K"), ("travel", "Du lịch"), ("nature", "Thiên nhiên"), ("school", "Học đường"),
];
/// Danh mục theo đúng thứ tự trên, chỉ gồm mục thật sự có mẫu.
fn used_categories<'a>(have: impl Iterator<Item = &'a str>) -> ModelRc<CategoryInfo> {
    let have: Vec<&str> = have.collect();
    let known = FRAME_CATS.iter().filter(|c| c.0 == "all" || have.contains(&c.0)).map(|c| (c.0.to_owned(), tr(c.1).to_owned()));
    let mut extra: Vec<&str> = have.iter().copied().filter(|h| !FRAME_CATS.iter().any(|c| c.0 == *h)).collect();
    extra.sort();
    extra.dedup();
    categories(known.chain(extra.into_iter().map(|e| (e.to_owned(), e.to_owned()))))
}

// ------------------------------------------------------------------ khởi tạo

/// Những thứ nặng, chuẩn bị ở luồng riêng trong lúc màn chờ đang hiện.
struct Parts {
    composer: Arc<Composer>,
    engine: Arc<Engine>,
    machine: settings::Machine,
    poses: Vec<Pose>,
    ar_defs: Vec<ArDef>,
    ar_thumbs: Vec<Pixels>,
    effects: Vec<pb_engine::effects::Item>,
    models: PathBuf,
}
static STARTUP_ERROR: Mutex<Option<anyhow::Error>> = Mutex::new(None);
/// Quá mức này thì vào app luôn, lỗi camera (nếu có) hiện ở màn chụp.
const LOADING_MAX: Duration = Duration::from_secs(8);

pub fn startup_error() -> Option<anyhow::Error> {
    STARTUP_ERROR.lock().unwrap().take()
}

/// Hiện màn chờ ngay, chuẩn bị ở luồng khác rồi mới dựng `App`.
pub fn start(ui: &AppWindow, gpu: Gpu, root: PathBuf) {
    let store = Store::load();
    lang::set_english(settings::language_code(&store) == "en");
    // Slint tự theo ngôn ngữ của Windows: chọn lại theo cài đặt của app.
    let _ = slint::select_bundled_translation(if lang::english() { "en" } else { "" });
    let b = ui.global::<Booth>();
    b.set_loading(true);
    b.set_loading_text(tr("Đang khởi động").into());
    ui.window().on_close_requested(|| {
        let mut ask = false;
        with_app(|a| ask = a.ask_exit());
        if ask { slint::CloseRequestResponse::KeepWindowShown } else { slint::CloseRequestResponse::HideWindow }
    });

    let began = Instant::now();
    let weak = ui.as_weak();
    spawn("startup", move || {
        let parts = prepare(&gpu, &root, &store, |text, progress| {
            let _ = weak.upgrade_in_event_loop(move |ui| show_loading(&ui.global::<Booth>(), text, progress));
        });
        let _ = weak.upgrade_in_event_loop(move |ui| match parts {
            Ok(p) => ready(&ui, store, p, began),
            Err(e) => {
                *STARTUP_ERROR.lock().unwrap() = Some(e);
                let _ = slint::quit_event_loop();
            }
        });
    });
}
fn show_loading(b: &Booth, text: &str, progress: f32) {
    #[cfg(feature = "selftest")]
    println!("{} ms: {text} {progress}", pb_engine::uptime_ms());
    b.set_loading_text(text.into());
    b.set_loading_progress(progress);
}
fn prepare(gpu: &Gpu, root: &Path, store: &Store, step: impl Fn(&'static str, f32)) -> Result<Parts> {
    let assets = root.join("assets");
    step(tr("Đang chuẩn bị bộ lọc và khung ảnh"), 0.15);
    let composer = Arc::new(Composer::load(&assets)?);
    let mut more = effects::load(&composer);
    let base = load_ar(&assets);
    more.ar_thumbs.extend(base.iter().map(|d| composer.raster(d.first_svg(), 256).map(|p| trimmed(p.data(), p.width() as usize, p.height() as usize)).unwrap_or_else(|| Pixels::new(1, 1))));
    more.ar.extend(base);
    more.poses.extend(pose::load(&assets));
    let machine = settings::Machine::read(gpu.adapter.get_info().name);
    step(tr("Đang chuẩn bị AI"), 0.4);
    let models = assets.join("models");
    let paths = EnginePaths { assets, onnxruntime: root.join("runtime/onnxruntime.dll") };
    let engine = Arc::new(Engine::start(gpu, paths, composer.clone(), store.settings(), Arc::new(Sink(Default::default())))?);
    engine.set_ar(more.ar.clone());
    step(tr("Đang mở máy ảnh"), 0.7);
    let (effects, poses, ar_defs, ar_thumbs) = more.split();
    Ok(Parts { composer, engine, machine, poses, ar_defs, ar_thumbs, effects, models })
}

fn ready(ui: &AppWindow, store: Store, parts: Parts, began: Instant) {
    let Parts { composer, engine, machine, poses, ar_defs, ar_thumbs, effects, models } = parts;
    let (studio, jobs) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
    spawn("studio", move || jobs.iter().for_each(|j| j()));

    let b = ui.global::<Booth>();
    let params = Rc::new(VecModel::from(DEFS.iter().map(|_| ParamInfo::default()).collect::<Vec<_>>()));
    b.set_params(params.clone().into());
    b.set_lip_colors(colors(LIP_COLORS));
    b.set_background_colors(colors(BG_COLORS));
    let shots_model = Rc::new(VecModel::default());
    b.set_shots(shots_model.clone().into());
    let placed_model = Rc::new(VecModel::default());
    b.set_placed(placed_model.clone().into());

    let pose_on = store.pose;
    let mut app = App {
        ui: ui.as_weak(),
        engine,
        composer,
        layout: compose::layout(&store.layout),
        store,
        dirty: false,
        devices: Vec::new(),
        modes: Vec::new(),
        camera: None,
        camera_link: String::new(),
        camera_gen: 0,
        turns: Default::default(),
        turned_by_hand: None,
        synthetic: false,
        last_frame: Instant::now(),
        minimized: false,
        stats: Stats::default(),
        stills: Vec::new(),
        still_gen: 0,
        shots: Vec::new(),
        raws: Vec::new(),
        redo_gen: 0,
        redo_left: 0,
        redo: Timer::default(),
        coach: Coach { on: pose_on, all: poses, ..Coach::default() },
        library: Default::default(),
        panel: Default::default(),
        backdrops: Default::default(),
        updates: Default::default(),
        effects: Default::default(),
        models,
        leaving: false,
        singles_saved: false,
        paused: false,
        loading: Some(began),
        machine,
        ar_defs,
        ar_images: ar_thumbs.into_iter().map(Image::from_rgba8_premultiplied).collect(),
        edits: 0,
        saved_edits: 0,
        shoot: None,
        shoot_gen: 0,
        ticker: Timer::default(),
        stickers: Vec::new(),
        next_uid: 1,
        caption: String::new(),
        date: String::new(),
        studio,
        preview_gen: Default::default(),
        thumbs_gen: Default::default(),
        frame_thumbs: HashMap::new(),
        filter_thumbs: HashMap::new(),
        sticker_thumbs: HashMap::new(),
        thumbs_at: None,
        thumbs_had_face: false,
        params,
        shots_model,
        placed_model,
        toast: Timer::default(),
        clock: Timer::default(),
    };
    app.reset_shots();
    app.make_filter_thumbs(true);
    app.show_ar_items();
    app.regroup(&[]);
    app.init_library();
    app.init_backdrops();
    app.init_settings();
    app.init_update();
    app.init_effects(effects);
    app.show_values();
    app.show_labels();
    app.clock.start(TimerMode::Repeated, Duration::from_millis(500), || with_app(|a| a.tick()));
    APP.with(|a| *a.borrow_mut() = Some(app));
    wire(&b);
    library::wire(&b);
    backdrops::wire(&b);
    settings::wire(ui);
    effects::wire(&ui.global::<Effects>());
    #[cfg(feature = "selftest")]
    selftest::start();

    // Theo dõi cắm/rút camera.
    spawn("devices", || {
        let mut last: Option<Vec<String>> = None;
        loop {
            let d = list_devices().unwrap_or_default();
            let now: Vec<String> = d.iter().map(|d| d.link.clone()).collect();
            if last.as_ref() != Some(&now) {
                last = Some(now);
                on_ui(move |a| a.devices_changed(d));
            }
            std::thread::sleep(Duration::from_millis(2500));
        }
    });
}

pub fn shutdown() {
    if let Some(mut a) = APP.with(|a| a.borrow_mut().take()) {
        a.persist();
        // Đang lưu ảnh mà đóng cửa sổ: đợi ghi xong tệp.
        let (tx, rx) = mpsc::channel();
        let _ = a.studio.send(Box::new(move || {
            let _ = tx.send(());
        }));
        let _ = rx.recv_timeout(Duration::from_secs(10));
    }
    update::launch_installer();
}

fn wire(b: &Booth) {
    b.on_select_camera(|i| with_app(|a| a.select_camera(i as usize)));
    b.on_select_camera_mode(|i| with_app(|a| a.select_mode(i as usize)));
    b.on_toggle_mirror(|| with_app(|a| {
        let m = !a.engine.settings().mirror;
        a.set(|s| s.mirror = m);
        a.booth(|b| b.set_mirror(m));
        a.thumbs_at = None;
    }));
    b.on_rotate_camera(|| with_app(|a| {
        a.turned_by_hand = Some(a.camera_link.clone());
        a.turn_camera(1);
    }));
    b.on_select_makeup_style(|i| with_app(|a| {
        a.set(|s| s.style = Style::from_index(i as usize));
        a.booth(|b| b.set_makeup_style(i));
    }));
    b.on_toggle_pose(|| with_app(|a| {
        a.coach.on = !a.coach.on;
        a.store.pose = a.coach.on;
        a.dirty = true;
        a.booth(|b| b.set_pose_on(a.coach.on));
        a.show_pose();
    }));
    b.on_toggle_flash(|| with_app(|a| {
        a.store.flash = !a.store.flash;
        a.dirty = true;
        a.booth(|b| b.set_flash_on(a.store.flash));
    }));
    b.on_toggle_gesture(|| with_app(|a| {
        a.store.gesture = !a.store.gesture;
        a.dirty = true;
        a.booth(|b| b.set_gesture_on(a.store.gesture));
        a.engine.watch_gesture(a.gesture_ready());
        if a.store.gesture {
            a.toast(tr("Giơ dấu OK trước camera để bắt đầu đếm ngược"), false);
        }
    }));
    b.on_next_pose(|| with_app(|a| a.step_pose(1)));
    b.on_previous_pose(|| with_app(|a| a.step_pose(-1)));
    b.on_select_pose(|id| with_app(|a| {
        if a.pick_pose(&id) {
            if !a.coach.on {
                a.coach.on = true;
                a.store.pose = true;
                a.booth(|b| b.set_pose_on(true));
            }
            a.show_pose();
        }
    }));
    b.on_open_image(|| with_app(|a| a.pick_images(None)));
    b.on_back_to_camera(|| with_app(|a| a.back_to_camera()));
    b.on_set_param(|k, v| with_app(|a| a.set_param(&k, v)));
    b.on_reset_group(|g| with_app(|a| {
        a.set(|s| s.params.reset_group(&g));
        if g == "background" {
            a.select_background(0);
        }
        a.sync_params();
    }));
    b.on_toggle_auto_tone(|| with_app(|a| {
        let on = a.engine.settings().params.get(P::AUTO) <= 0.0;
        let level = a.store.auto_level.clamp(AUTO_MIN, 100.0);
        a.set(|s| {
            s.params.set(AUTO, if on { level } else { 0.0 });
        });
        a.sync_params();
        a.booth(|b| {
            b.set_auto_tone(on);
            if !on {
                b.set_scene_note("".into());
            }
        });
    }));
    b.on_auto_beauty(|| with_app(|a| {
        a.set(|s| s.params.apply_auto());
        a.sync_params();
    }));
    b.on_set_compare(|c| with_app(|a| a.engine.update(|s| s.compare = c)));
    b.on_select_lip_color(|i| with_app(|a| a.set(|s| s.lip = i as usize)));
    b.on_select_filter_category(|c| with_app(|a| {
        a.booth(|b| b.set_filter_category(c));
        a.refresh_filters();
    }));
    b.on_select_filter(|id| with_app(|a| {
        a.set(|s| s.filter = id.to_string());
        a.booth(|b| b.set_filter_id(id));
    }));
    b.on_set_filter_strength(|v| with_app(|a| {
        a.set(|s| s.filter_strength = v);
        a.booth(|b| b.set_filter_strength(v));
    }));
    b.on_select_ar(|id| with_app(|a| {
        a.set(|s| s.ar = id.to_string());
        a.booth(|b| b.set_ar_id(id));
    }));
    b.on_select_background(|i| with_app(|a| a.select_background(i as usize)));
    b.on_select_layout(|id| with_app(|a| {
        a.layout = compose::layout(&id);
        a.store.layout = id.into();
        a.dirty = true;
        a.reset_shots();
    }));
    b.on_start_capture(|| with_app(|a| a.start_capture()));
    b.on_cancel_capture(|| with_app(|a| a.cancel_capture()));
    b.on_retake_shot(|i| with_app(|a| a.retake(i as usize)));
    b.on_select_frame_category(|c| with_app(|a| {
        a.booth(|b| b.set_frame_category(c));
        a.refresh_frames();
    }));
    b.on_select_frame(|id| with_app(|a| {
        a.store.frame = id.to_string();
        a.dirty = true;
        a.booth(|b| b.set_frame_id(id));
        a.compose_preview();
    }));
    b.on_set_show_date(|v| with_app(|a| {
        a.store.show_date = v;
        a.dirty = true;
        a.compose_preview();
    }));
    b.on_set_caption(|c| with_app(|a| {
        a.caption = c.to_string();
        a.compose_preview();
    }));
    b.on_select_sticker_category(|c| with_app(|a| {
        a.booth(|b| b.set_sticker_category(c));
        a.refresh_stickers();
    }));
    b.on_add_sticker(|id| with_app(|a| a.add_sticker(&id)));
    b.on_transform_sticker(|uid, x, y, size, rot| with_app(|a| a.move_sticker(uid, x, y, size, rot)));
    b.on_remove_sticker(|uid| with_app(|a| {
        if let Some(i) = a.stickers.iter().position(|s| s.uid == uid) {
            a.stickers.remove(i);
            a.placed_model.remove(i);
            a.edits += 1;
        }
    }));
    b.on_clear_stickers(|| with_app(|a| {
        a.edits += !a.stickers.is_empty() as u64;
        a.stickers.clear();
        a.placed_model.set_vec(Vec::new());
    }));
    b.on_save(|| with_app(|a| a.save()));
    b.on_copy_to_clipboard(|| with_app(|a| a.copy()));
    b.on_open_folder(|| with_app(|a| settings::show_folder(&a.out_dir())));
    b.on_new_session(|| with_app(|a| a.new_session()));
    b.on_confirm_exit(|| {
        let _ = slint::quit_event_loop();
    });
    b.on_cancel_exit(|| with_app(|a| if !a.leaving {
        a.booth(|b| b.set_exit_asking(false));
        a.postpone_update();
    }));
    b.on_save_and_exit(|| with_app(|a| if !a.leaving { a.save_and_exit() }));
}

// ------------------------------------------------------------------ chung

impl App {
    pub fn booth(&self, f: impl FnOnce(Booth)) {
        if let Some(ui) = self.ui.upgrade() {
            f(ui.global::<Booth>())
        }
    }
    #[cfg(feature = "selftest")]
    pub fn window(&self) -> AppWindow {
        self.ui.unwrap()
    }
    fn set(&mut self, f: impl FnOnce(&mut Settings)) {
        self.engine.update(f);
        self.dirty = true;
        self.redo_soon();
    }
    #[cfg(feature = "selftest")]
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn toast(&self, text: &str, error: bool) {
        let t = SharedString::from(text);
        self.booth(|b| {
            b.set_toast_error(error);
            b.set_toast(t);
        });
        self.toast.start(TimerMode::SingleShot, Duration::from_millis(if error { 6000 } else { 3000 }), || with_app(|a| a.booth(|b| b.set_toast("".into()))));
    }
    /// Máy ảnh đã có hình, hoặc biết chắc là không có: bỏ màn chờ sau `ms`.
    fn loaded(&mut self, ms: u64) {
        if self.loading.take().is_some() {
            self.booth(|b| show_loading(&b, tr("Sẵn sàng"), 1.0));
            later(ms, |a| a.booth(|b| b.set_loading(false)));
        }
    }
    /// Tấm ghép đang làm đã đủ ảnh mà chưa lưu.
    fn unsaved(&self) -> bool {
        self.edits != self.saved_edits && self.shots.iter().all(|s| s.is_some())
    }
    /// Người dùng bấm đóng cửa sổ. false: cứ đóng, không cần hỏi (đang ở màn chờ).
    fn ask_exit(&mut self) -> bool {
        if !self.leaving {
            self.postpone_update();
        }
        let unsaved = self.unsaved();
        let mut waiting = true;
        self.booth(|b| {
            waiting = b.get_loading();
            b.set_exit_unsaved(unsaved);
            b.set_exit_asking(!waiting);
        });
        if let Some(ui) = self.ui.upgrade().filter(|ui| !waiting && ui.window().is_minimized()) {
            ui.window().set_minimized(false); // đóng từ thanh tác vụ lúc đang thu nhỏ: phải thấy được câu hỏi
        }
        !waiting
    }
    fn save_and_exit(&mut self) {
        self.leaving = true;
        self.booth(|b| b.set_exit_saving(true));
        // Vừa kéo thanh chỉnh xong: đợi ảnh xử lý lại để bản lưu đúng như đang thấy.
        if self.redo_left > 0 || self.redo.running() {
            return later(80, |a| a.save_and_exit());
        }
        self.write_photo(false);
    }
    /// Đẩy mọi giá trị đang lưu ra giao diện (lúc mở app và sau khi khôi phục mặc định).
    fn show_values(&self) {
        let (s, t) = (self.engine.settings(), &self.store);
        self.booth(|b| {
            b.set_auto_tone(s.params.get(P::AUTO) > 0.0);
            b.set_mirror(s.mirror);
            b.set_makeup_style(Style::ALL.iter().position(|x| x.0 == s.style).unwrap_or(0) as i32);
            b.set_lip_color_index(s.lip as i32);
            b.set_background_index(if s.backdrop.is_some() { -1 } else { s.background as i32 });
            b.set_ar_id(s.ar.as_str().into());
            b.set_filter_id(filters::find(&s.filter).id.into());
            b.set_filter_strength(s.filter_strength);
            b.set_timer_seconds(t.timer);
            b.set_show_date(t.show_date);
            b.set_frame_id(self.composer.theme(&t.frame).id.as_str().into());
            b.set_pose_on(self.coach.on);
            b.set_flash_on(t.flash);
            b.set_gesture_on(t.gesture);
            b.set_photo_sort(t.photo_sort as i32);
            b.set_photo_descending(t.photo_descending);
        });
        self.sync_params();
    }
    /// Mọi danh sách có chữ, theo ngôn ngữ đang chọn.
    fn show_labels(&mut self) {
        let s = self.engine.settings();
        for (i, (d, v)) in DEFS.iter().zip(s.params.0).enumerate() {
            // Màu tự động có công tắc riêng: thanh trượt không kéo về 0 được, bấm đúp thì về mức mặc định.
            let (min, default_value) = if d.key == AUTO { (AUTO_MIN, d.auto) } else { (d.min, d.neutral) };
            self.params.set_row_data(i, ParamInfo { key: d.key.into(), label: tr(d.label).into(), group: d.group.into(), value: v, min, max: 100.0, default_value });
        }
        self.booth(|b| {
            b.set_makeup_styles(strings(Style::ALL.iter().map(|s| tr(s.1).to_owned())));
            b.set_filter_categories(categories(filters::CATEGORIES.iter().map(|c| (c.0.into(), tr(c.1).into()))));
            b.set_layouts(ModelRc::new(VecModel::from(
                compose::LAYOUTS
                    .iter()
                    .map(|l| LayoutInfo { id: l.id.into(), name: tr(l.name).into(), cols: l.cols as i32, rows: l.rows as i32, shots: l.shots() as i32, aspect: l.aspect() })
                    .collect::<Vec<_>>(),
            )));
            b.set_frame_categories(used_categories(self.composer.themes.iter().map(|t| t.category.as_str())));
            b.set_sticker_categories(used_categories(self.composer.stickers.iter().map(|t| t.category.as_str())));
            let ar = b.get_ar_items();
            for i in 0..ar.row_count() {
                let name = if i == 0 { tr("Không") } else { self.ar_defs[i - 1].label() };
                ar.set_row_data(i, ArInfo { name: name.into(), ..ar.row_data(i).unwrap() });
            }
            // Khung và sticker chỉ nạp ở màn ghép.
            if b.get_frames().row_count() > 0 {
                self.refresh_frames();
            }
        });
        self.refresh_filters();
        if !self.sticker_thumbs.is_empty() {
            self.refresh_stickers();
        }
        self.show_photo_sorts();
        self.show_poses();
    }
    fn persist(&mut self) {
        let before = self.store.clone();
        self.store.take(&self.engine.settings());
        if self.dirty || self.store != before {
            self.store.save();
        }
        self.dirty = false;
    }

    /// Nhịp 0,5 giây: số đo, trạng thái cửa sổ, lưu cài đặt.
    fn tick(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let b = ui.global::<Booth>();
        let min = ui.window().is_minimized();
        if min != self.minimized {
            self.minimized = min;
            self.apply_pause();
            // Thu nhỏ: tắt hẳn camera (đèn báo tắt, CPU về 0); mở lại thì bật.
            if min {
                self.close_camera();
            } else if self.stills.is_empty() {
                self.open_camera();
            }
        }
        if b.get_show_stats() || self.settings_live() {
            b.set_fps(self.stats.fps);
            b.set_latency_ms(self.stats.latency_ms);
            b.set_ai_ms(self.stats.ai_ms);
            b.set_face_count(self.stats.faces as i32);
            b.set_ram_mb(pb_engine::memory_mb().0 as f32);
        }
        if self.loading.is_some_and(|t| t.elapsed() > LOADING_MAX) {
            self.loaded(0);
        }
        self.watch_settings();
        let live = !self.paused;
        let auto = self.engine.settings().params.get(P::AUTO) > 0.0;
        let note = if auto && self.stats.fps > 0.0 { self.stats.tone.note() } else { String::new() };
        if b.get_scene_note() != note.as_str() {
            b.set_scene_note(note.into());
        }
        if self.camera.is_some() && live && b.get_camera_state() == CameraState::Live && self.last_frame.elapsed() > Duration::from_secs(5) {
            self.camera_failed(tr("Camera không gửi hình nữa. Hãy bấm Thử lại hoặc cắm lại camera.").into());
        }
        if live && self.shoot.is_none() && b.get_filter_id() != "" {
            let due = self.thumbs_at.is_none_or(|t| t.elapsed() > Duration::from_secs(if self.thumbs_had_face || self.stats.faces == 0 { 20 } else { 1 }));
            if due {
                self.make_filter_thumbs(false);
            }
        }
        self.watch_library();
        self.watch_update();
        self.watch_effects();
        self.engine.watch_gesture(self.gesture_ready());
        if self.dirty || self.store.timer != b.get_timer_seconds() {
            self.store.timer = b.get_timer_seconds();
            self.dirty = true; // giao diện tự đổi số giây, `persist` không tự thấy
            self.persist();
        }
    }
    fn apply_pause(&mut self) {
        let mut booth = false;
        self.booth(|b| booth = b.get_screen() == Screen::Booth);
        let paused = self.minimized || self.panel.check.measuring || !(booth || self.settings_live());
        if self.paused && !paused {
            self.last_frame = Instant::now(); // vừa nghỉ xử lý hình, đừng báo nhầm là camera đứng
        }
        self.paused = paused;
        self.engine.set_paused(paused);
    }

    fn set_param(&mut self, key: &str, mut v: f32) {
        if key == AUTO {
            v = v.clamp(AUTO_MIN, 100.0);
            self.store.auto_level = v;
            self.booth(|b| b.set_auto_tone(true));
        }
        self.set(|s| {
            s.params.set(key, v);
        });
        if let Some(i) = DEFS.iter().position(|d| d.key == key) {
            let p = self.engine.settings().params.0[i];
            if let Some(row) = self.params.row_data(i) {
                self.params.set_row_data(i, ParamInfo { value: p, ..row });
            }
        }
    }
    fn sync_params(&self) {
        for (i, v) in self.engine.settings().params.0.iter().enumerate() {
            if let Some(row) = self.params.row_data(i).filter(|r| r.value != *v) {
                self.params.set_row_data(i, ParamInfo { value: *v, ..row });
            }
        }
    }
    fn select_background(&mut self, i: usize) {
        self.set(|s| (s.background, s.backdrop) = (i.min(BG_COLORS.len() - 1), None));
        self.forget_backdrop();
        self.booth(|b| b.set_background_index(i as i32));
    }

    // -------------------------------------------------------------- camera

    fn devices_changed(&mut self, d: Vec<CameraDevice>) {
        self.devices = d;
        let still = self.devices.iter().any(|d| d.link == self.camera_link);
        self.sync_cameras();
        if !self.stills.is_empty() || self.minimized || self.synthetic {
            return;
        }
        if self.camera.is_none() || !still {
            self.open_camera();
        }
    }
    fn sync_cameras(&self) {
        let i = self.devices.iter().position(|d| d.link == self.camera_link).map_or(-1, |i| i as i32);
        self.booth(|b| {
            b.set_cameras(strings(self.devices.iter().map(|d| d.name.clone())));
            b.set_camera_index(i);
        });
    }
    pub fn close_camera(&mut self) {
        self.camera_gen += 1;
        if let Some(c) = self.camera.take() {
            spawn("camera-close", move || drop(c));
        }
    }
    fn open_camera(&mut self) {
        if self.synthetic {
            return;
        }
        self.camera_gen += 1;
        let g = self.camera_gen;
        let old = self.camera.take();
        let Some(dev) = self.devices.iter().find(|d| d.link == self.store.camera).or(self.devices.first()).cloned() else {
            self.camera_link.clear();
            self.booth(|b| {
                b.set_camera_state(CameraState::NoCamera);
                b.set_camera_message("".into());
                b.set_camera_modes(strings([]));
            });
            self.loaded(200);
            if let Some(c) = old {
                spawn("camera-close", move || drop(c));
            }
            return;
        };
        self.camera_link = dev.link.clone();
        self.sync_cameras();
        self.booth(|b| {
            b.set_camera_state(CameraState::Starting);
            b.set_camera_message("".into());
        });
        let want = self.store.modes.get(&dev.link).map(|m| CameraMode::wanted(m.0, m.1, m.2));
        self.turns.store(self.store.turns.get(&dev.link).copied().unwrap_or(0) % 4, Relaxed);
        self.show_turns();
        let turns = self.turns.clone();
        let mb = self.engine.mailbox.clone();
        spawn("camera-open", move || {
            drop(old); // phải nhả thiết bị cũ trước khi mở
            mb.clear();
            let c = Camera::open(dev.link, want, turns, mb, move |e| on_ui(move |a| a.camera_event(g, e)));
            on_ui(move |a| {
                if a.camera_gen == g {
                    a.last_frame = Instant::now();
                    a.camera = Some(c);
                } else {
                    spawn("camera-close", move || drop(c));
                }
            });
        });
    }
    fn camera_event(&mut self, g: u64, e: CameraEvent) {
        if g != self.camera_gen {
            return;
        }
        match e {
            CameraEvent::Opened { modes, active } => {
                self.booth(|b| {
                    b.set_camera_modes(strings(modes.iter().map(|m| m.label())));
                    b.set_camera_mode_index(active as i32);
                });
                self.modes = modes;
                self.show_check();
            }
            CameraEvent::Failed(m) => self.camera_failed(m),
        }
    }
    fn camera_failed(&mut self, msg: String) {
        self.close_camera();
        if self.shoot.is_some() {
            self.cancel_capture();
        }
        self.booth(|b| {
            b.set_camera_state(CameraState::Error);
            b.set_camera_message(msg.into());
        });
        self.loaded(200);
    }
    fn show_turns(&self) {
        self.booth(|b| b.set_camera_rotation(self.turns.load(Relaxed) as i32 * 90));
    }
    fn turn_camera(&mut self, by: u8) {
        let k = (self.turns.load(Relaxed) + by) % 4;
        self.turns.store(k, Relaxed);
        self.store.turns.insert(self.camera_link.clone(), k);
        self.dirty = true;
        self.show_turns();
        self.thumbs_at = None;
    }
    /// Engine thấy khuôn mặt bị ngược hoặc nằm ngang.
    fn auto_turn(&mut self, by: u8) {
        let live = self.camera.is_some() || self.synthetic;
        if by % 4 == 0 || !live || !self.stills.is_empty() || self.shoot.is_some() || self.turned_by_hand.as_deref() == Some(self.camera_link.as_str()) {
            return;
        }
        self.turn_camera(by);
        self.toast(tr("Đã tự xoay hình cho đúng chiều"), false);
    }
    #[cfg(feature = "selftest")]
    pub fn turns(&self) -> Arc<AtomicU8> {
        self.turns.clone()
    }
    fn select_camera(&mut self, i: usize) {
        if let Some(d) = self.devices.get(i) {
            self.store.camera = d.link.clone();
            self.dirty = true;
            self.open_camera();
        }
    }
    fn select_mode(&mut self, i: usize) {
        if let Some(m) = self.modes.get(i) {
            self.store.modes.insert(self.camera_link.clone(), (m.width, m.height, m.fps.round() as u32));
            self.dirty = true;
            self.open_camera();
        }
    }
    fn back_to_camera(&mut self) {
        self.stills.clear();
        self.still_gen += 1;
        self.engine.set_still(None);
        self.booth(|b| b.set_using_still(false));
        self.thumbs_at = None;
        self.open_camera();
    }

    fn show_frame(&mut self, tex: wgpu::Texture, stats: Stats) {
        self.stats = stats;
        self.last_frame = Instant::now();
        let aspect = tex.width() as f32 / tex.height() as f32;
        let Ok(img) = Image::try_from(tex) else { return };
        self.coach_tick(aspect);
        let live = self.camera.is_some() || self.synthetic;
        self.loaded(400); // vài khung đầu còn chờ máy ảnh chỉnh sáng và AI bắt được mặt
        self.booth(|b| {
            b.set_live_frame(img);
            if b.get_focus_count() != stats.focused as i32 {
                b.set_focus_count(stats.focused as i32);
            }
            if b.get_live_aspect() != aspect {
                b.set_live_aspect(aspect);
            }
            if live && b.get_camera_state() == CameraState::Starting {
                b.set_camera_state(CameraState::Live);
            }
        });
    }

    // -------------------------------------------------------------- ảnh có sẵn

    /// slot = Some(i): chọn ảnh thay cho tấm i.
    fn pick_images(&mut self, slot: Option<usize>) {
        spawn("pick", move || {
            let d = rfd::FileDialog::new().set_title(tr("Chọn ảnh")).add_filter(tr("Ảnh"), &["jpg", "jpeg", "png", "webp", "bmp"]);
            let files = if slot.is_some() { d.pick_file().into_iter().collect() } else { d.pick_files().unwrap_or_default() };
            if !files.is_empty() {
                on_ui(move |a| match slot {
                    None => a.open_stills(files),
                    Some(i) => {
                        a.stills = files;
                        a.shoot_slots([i].into(), true);
                    }
                });
            }
        });
    }
    pub fn open_stills(&mut self, files: Vec<PathBuf>) {
        self.stills = files;
        self.close_camera();
        if self.stills.len() > 1 {
            self.toast(&trf("Đã chọn {} ảnh, bấm chụp để ghép lần lượt.", &[&self.stills.len()]), false);
        }
        self.load_still(0, None);
    }
    fn load_still(&mut self, i: usize, then_capture: Option<u64>) {
        let Some(path) = self.stills.get(i % self.stills.len().max(1)).cloned() else { return };
        self.still_gen += 1;
        let g = self.still_gen;
        spawn("open-image", move || {
            let f = Frame::open(&path, 2560);
            on_ui(move |a| {
                if g != a.still_gen {
                    return;
                }
                match f {
                    Ok(f) => {
                        a.engine.set_still(Some(f));
                        a.booth(|b| b.set_using_still(true));
                        a.thumbs_at = None;
                        a.thumbs_had_face = false;
                        if let Some(t) = then_capture {
                            a.engine.capture(t, a.layout);
                        }
                    }
                    Err(e) => {
                        a.toast(&trf("Không mở được ảnh: {}", &[&lang::error(&e)]), true);
                        if a.shoot.is_some() {
                            a.cancel_capture();
                        } else {
                            a.back_to_camera();
                        }
                    }
                }
            });
        });
    }

    // -------------------------------------------------------------- chụp

    fn reset_shots(&mut self) {
        let n = self.layout.shots();
        self.shots = vec![None; n];
        self.raws = vec![None; n];
        self.redo_gen += 1;
        self.shots_model.set_vec(vec![ShotInfo { image: Image::default(), ready: false }; n]);
        let l = self.layout;
        self.booth(|b| {
            b.set_layout_id(l.id.into());
            b.set_slot_aspect(l.slot_aspect());
            b.set_composite_aspect(l.aspect());
            b.set_shot_total(n as i32);
            b.set_shot_index(0);
        });
    }
    /// Đang chờ người dùng giơ dấu OK: có hẹn giờ, đang xem camera và chưa chụp.
    fn gesture_ready(&self) -> bool {
        let mut ready = self.store.gesture && !self.minimized && !self.effects.is_open() && self.shoot.is_none() && self.stills.is_empty();
        self.booth(|b| ready &= b.get_screen() == Screen::Booth && b.get_timer_seconds() > 0 && b.get_camera_state() == CameraState::Live);
        ready
    }
    pub fn start_capture(&mut self) {
        if self.shoot.is_some() {
            return;
        }
        self.reset_shots();
        self.shoot_slots((0..self.layout.shots()).collect(), false);
    }
    fn retake(&mut self, i: usize) {
        if self.shoot.is_some() || i >= self.shots.len() {
            return;
        }
        if self.stills.is_empty() {
            self.go(Screen::Booth);
            self.shoot_slots([i].into(), true);
        } else {
            self.pick_images(Some(i));
        }
    }
    fn go(&mut self, s: Screen) {
        self.booth(|b| b.set_screen(s));
        self.apply_pause();
    }
    fn shoot_slots(&mut self, slots: VecDeque<usize>, retake: bool) {
        self.shoot_gen += 1;
        self.shoot = Some(Shoot { waiting: slots.len(), slots, retake });
        self.engine.update(|s| s.compare = false);
        self.engine.watch_gesture(false);
        self.booth(|b| b.set_capturing(true));
        if !self.stills.is_empty() {
            self.go(Screen::Booth);
            return self.next_still();
        }
        self.next_slot(true);
    }
    fn ticket(&self, slot: usize) -> u64 {
        self.shoot_gen << 8 | slot as u64
    }
    fn next_still(&mut self) {
        let Some(slot) = self.shoot.as_mut().and_then(|s| s.slots.pop_front()) else { return };
        self.booth(|b| b.set_shot_index(slot as i32));
        let t = self.ticket(slot);
        self.load_still(slot, Some(t));
    }
    fn next_slot(&mut self, first: bool) {
        let Some(s) = &self.shoot else { return };
        let Some(&slot) = s.slots.front() else { return };
        let g = self.shoot_gen;
        let mut secs = 0;
        self.booth(|b| {
            secs = b.get_timer_seconds();
            b.set_shot_index(slot as i32);
        });
        if s.retake {
            secs = secs.max(3); // vừa quay lại từ màn ghép, cần thời gian tạo dáng
        }
        if secs == 0 {
            return later(if first { 0 } else { 900 }, move |a| if a.shoot_gen == g { a.snap() });
        }
        self.booth(|b| b.set_countdown(secs));
        self.beep(secs);
        self.ticker.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            with_app(|a| {
                let mut left = 0;
                a.booth(|b| {
                    left = b.get_countdown() - 1;
                    b.set_countdown(left.max(0));
                });
                if left <= 0 {
                    a.ticker.stop();
                    a.snap();
                } else {
                    a.beep(left);
                }
            })
        });
    }
    fn beep(&self, left: i32) {
        if self.store.sound {
            sound::play(if left == 1 { Sound::Last } else { Sound::Tick });
        }
    }
    fn snap(&mut self) {
        let Some(slot) = self.shoot.as_mut().and_then(|s| s.slots.pop_front()) else { return };
        self.engine.capture(self.ticket(slot), self.layout);
        if self.store.sound {
            sound::play(Sound::Shutter);
        }
        if self.store.flash {
            self.booth(|b| b.set_flash_tick(b.get_flash_tick() + 1));
        }
        let g = self.shoot_gen;
        later(650, move |a| if a.shoot_gen == g { a.next_slot(false) });
        // Mỗi tấm một dáng khác nhau.
        if self.coach.on {
            later(700, move |a| if a.shoot_gen == g { a.step_pose(1) });
        }
    }
    // -------------------------------------------------------------- chỉnh lại ảnh đã chụp

    /// Ở màn ghép: gom các lần kéo thanh trượt rồi xử lý lại một lượt.
    fn redo_soon(&mut self) {
        let mut editing = false;
        self.booth(|b| editing = b.get_screen() == Screen::Editor);
        if !editing || self.raws.iter().all(|r| r.is_none()) {
            return;
        }
        self.booth(|b| b.set_reprocessing(true));
        if !self.redo.running() {
            self.redo.start(TimerMode::SingleShot, Duration::from_millis(90), || with_app(|a| a.redo_now()));
        }
    }
    fn redo_now(&mut self) {
        if self.redo_left > 0 {
            // Lượt trước chưa xong: chờ rồi lấy thông số mới nhất, không dồn việc.
            self.redo.start(TimerMode::SingleShot, Duration::from_millis(60), || with_app(|a| a.redo_now()));
            return;
        }
        self.redo_gen = (self.redo_gen + 1) & 0xffff_ffff;
        let g = self.redo_gen;
        let v: Vec<_> = self.raws.iter().enumerate().filter_map(|(i, r)| Some((REDO | g << 8 | i as u64, r.clone()?))).collect();
        self.redo_left = v.len();
        self.engine.reprocess(v, self.layout);
    }
    fn redo_done(&mut self, ticket: u64, r: Result<(Pixels, Arc<RgbaImage>, Arc<Raw>)>) {
        self.redo_left = self.redo_left.saturating_sub(1);
        let slot = (ticket & 255) as usize;
        if (ticket & !REDO) >> 8 == self.redo_gen && slot < self.shots.len() {
            match r {
                Ok((small, img, _)) => {
                    self.shots[slot] = Some(img);
                    self.singles_saved = false;
                    self.shots_model.set_row_data(slot, ShotInfo { image: Image::from_rgba8(small), ready: true });
                }
                Err(e) => self.toast(&trf("Không xử lý lại được ảnh: {}", &[&lang::error(&e)]), true),
            }
        }
        if self.redo_left == 0 {
            let mut editing = false;
            self.booth(|b| editing = b.get_screen() == Screen::Editor);
            if editing {
                self.compose_preview();
                if !self.redo.running() {
                    let g = self.redo_gen;
                    // Đợi người dùng ngừng kéo rồi mới vẽ lại ảnh nhỏ của các khung.
                    later(700, move |a| if a.redo_gen == g && a.redo_left == 0 && !a.redo.running() { a.make_frame_thumbs() });
                }
            }
            let busy = self.redo.running();
            self.booth(|b| b.set_reprocessing(busy && editing));
        }
    }

    // -------------------------------------------------------------- gợi ý tạo dáng

    /// Mặt đang thấy, đổi sang khung dáng.
    fn guide_heads(&self, aspect: f32) -> Vec<[f32; 4]> {
        pose::to_guide(&self.stats.heads[..self.stats.faces.min(self.stats.heads.len())], aspect, self.layout.slot_aspect())
    }
    fn coach_tick(&mut self, aspect: f32) {
        if self.coach.ticked.is_some_and(|t| t.elapsed() < Duration::from_millis(80)) {
            return;
        }
        let now = Instant::now();
        self.coach.ticked = Some(now);
        let heads = self.guide_heads(aspect);
        let c = &mut self.coach;
        if heads.len() != c.seen || c.seen_since.is_none() {
            c.seen = heads.len();
            c.seen_since = Some(now);
        }
        // Đổi nhóm dáng khi số người đã ổn định; đang đếm ngược thì giữ nguyên dáng.
        let wait = if c.seen < c.people { 1500 } else { 600 };
        let regroup = c.seen != c.people && c.seen_since.is_some_and(|t| t.elapsed() > Duration::from_millis(wait)) && self.shoot.is_none();
        if regroup {
            self.regroup(&heads);
        }
        if !self.coach.on {
            return;
        }
        let mirror = self.engine.settings().mirror;
        let c = &mut self.coach;
        let Some(p) = c.order.get(c.at).map(|i| &c.all[*i]) else { return };
        let (score, hint) = pose::judge(p, &heads, mirror);
        c.score += (score - c.score) * 0.3;
        // Lời nhắc phải giữ nguyên một lúc mới đổi, không nhấp nháy.
        if hint != c.hint_next {
            c.hint_next = hint;
            c.hint_since = Some(now);
        }
        if c.hint != c.hint_next && c.hint_since.is_none_or(|t| t.elapsed() > Duration::from_millis(350)) {
            c.hint = c.hint_next.clone();
            self.booth(|b| b.set_pose_hint(self.coach.hint.as_str().into()));
        }
        let m = (self.coach.score * 50.0).round() / 50.0;
        self.booth(|b| if b.get_pose_match() != m { b.set_pose_match(m) });
    }
    /// Lập lại danh sách dáng cho số người hiện tại.
    fn regroup(&mut self, heads: &[[f32; 4]]) {
        self.coach.people = heads.len();
        self.coach.order = pose::recommend(&self.coach.all, heads);
        self.coach.at = 0;
        self.load_pose_thumbs();
        self.booth(|b| b.set_pose_people(heads.len() as i32));
        self.show_poses();
    }
    /// Chọn dáng theo id trong danh sách hiện tại; false = không có.
    fn pick_pose(&mut self, id: &str) -> bool {
        let at = self.coach.order.iter().position(|i| self.coach.all[*i].id == id);
        if let Some(i) = at {
            self.coach.at = i;
            self.show_pose();
        }
        at.is_some()
    }
    fn load_pose_thumbs(&mut self) {
        let c = self.composer.clone();
        for i in self.coach.order.clone() {
            if !self.coach.thumbs.contains_key(&i) {
                if let Some(p) = c.raster(self.coach.all[i].thumb(), 200) {
                    self.coach.thumbs.insert(i, Image::from_rgba8_premultiplied(pixels(p.data(), p.width(), p.height())));
                }
            }
        }
    }
    fn show_poses(&mut self) {
        let rows: Vec<PoseInfo> = self.coach.order.iter().map(|i| self.pose_row(*i)).collect();
        self.booth(|b| b.set_poses(ModelRc::new(VecModel::from(rows))));
        self.show_pose();
    }
    fn pose_row(&self, i: usize) -> PoseInfo {
        let p = &self.coach.all[i];
        PoseInfo { id: p.id.as_str().into(), name: p.label().into(), people: p.people as i32, tip: p.advice().into(), thumb: self.coach.thumbs.get(&i).cloned().unwrap_or_default(), guide: Image::default() }
    }
    fn step_pose(&mut self, by: i32) {
        let n = self.coach.order.len() as i32;
        if n > 0 {
            self.coach.at = (self.coach.at as i32 + by).rem_euclid(n) as usize;
            self.show_pose();
        }
    }
    fn show_pose(&mut self) {
        let Some(&i) = self.coach.order.get(self.coach.at) else { return };
        let mut row = self.pose_row(i);
        self.coach.current = row.id.to_string();
        if self.coach.on {
            if let Some(p) = self.composer.raster(self.coach.all[i].guide(), 900) {
                row.guide = Image::from_rgba8_premultiplied(pixels(p.data(), p.width(), p.height()));
            }
        }
        self.coach.score = 0.0;
        self.booth(|b| {
            b.set_pose_match(0.0);
            b.set_pose(row);
        });
    }

    fn shot_done(&mut self, ticket: u64, r: Result<(Pixels, Arc<RgbaImage>, Arc<Raw>)>) {
        if ticket >> 8 != self.shoot_gen || self.shoot.is_none() {
            return;
        }
        let slot = (ticket & 255) as usize;
        let (small, img, raw) = match r {
            Ok(v) => v,
            Err(e) => {
                self.toast(&trf("Không xử lý được ảnh: {}", &[&lang::error(&e)]), true);
                return self.cancel_capture();
            }
        };
        self.shots[slot] = Some(img);
        self.singles_saved = false;
        self.raws[slot] = Some(raw);
        self.shots_model.set_row_data(slot, ShotInfo { image: Image::from_rgba8(small), ready: true });
        let s = self.shoot.as_mut().unwrap();
        s.waiting -= 1;
        if s.waiting > 0 {
            if !self.stills.is_empty() {
                self.next_still();
            }
            return;
        }
        let g = self.shoot_gen;
        // Để người dùng kịp thấy tấm cuối rồi mới chuyển màn.
        later(450, move |a| if a.shoot_gen == g { a.finish_shoot() });
    }
    fn finish_shoot(&mut self) {
        self.shoot = None;
        let t = pb_engine::local_time();
        self.date = format!("{:02}.{:02}.{}", t[2], t[1], t[0]);
        self.booth(|b| b.set_capturing(false));
        self.go(Screen::Editor);
        self.refresh_stickers();
        self.compose_preview();
        self.make_frame_thumbs();
        if self.store.auto_save {
            self.write_photo(true);
        }
    }
    fn cancel_capture(&mut self) {
        self.ticker.stop();
        self.shoot_gen += 1;
        self.engine.cancel_captures();
        self.redo_left = 0; // lệnh trên cũng bỏ các yêu cầu xử lý lại đang chờ
        let retake = self.shoot.take().is_some_and(|s| s.retake);
        self.booth(|b| {
            b.set_capturing(false);
            b.set_countdown(0);
        });
        if retake {
            self.go(Screen::Editor);
        } else {
            self.reset_shots();
        }
    }
    fn new_session(&mut self) {
        if self.shoot.is_some() {
            self.cancel_capture();
        }
        self.preview_gen.fetch_add(1, Relaxed);
        self.thumbs_gen.fetch_add(1, Relaxed);
        self.saved_edits = self.edits;
        self.stickers.clear();
        self.placed_model.set_vec(Vec::new());
        self.caption.clear();
        self.frame_thumbs.clear();
        self.sticker_thumbs.clear();
        self.composer.trim();
        self.booth(|b| {
            b.set_caption("".into());
            b.set_composite(Image::default());
            b.set_frames(ModelRc::default());
            b.set_stickers(ModelRc::default());
            b.set_selected_sticker(-1);
        });
        self.reset_shots();
        self.go(Screen::Booth);
    }

    // -------------------------------------------------------------- màn ghép

    fn compose_job(&self, scale: f32, with_stickers: bool) -> impl FnOnce(&Composer) -> Result<pb_engine::compose::Pixmap> + Send + 'static {
        let (layout, shots, theme, caption) = (self.layout, self.shots.clone(), self.store.frame.clone(), self.caption.clone());
        let date = self.store.show_date.then(|| self.date.clone());
        let stickers: Vec<Placed> = if with_stickers { self.stickers.iter().map(|s| s.at.clone()).collect() } else { Vec::new() };
        move |c| c.compose(&ComposeInput { layout, theme: c.theme(&theme), shots: &shots, caption: &caption, date: date.as_deref(), stickers: &stickers, scale })
    }
    fn compose_preview(&mut self) {
        self.edits += 1;
        let g = self.preview_gen.fetch_add(1, Relaxed) + 1;
        let (now, c, job) = (self.preview_gen.clone(), self.composer.clone(), self.compose_job(1.0, false));
        self.booth(|b| b.set_composing(true));
        let _ = self.studio.send(Box::new(move || {
            if now.load(Relaxed) != g {
                return; // đã có yêu cầu mới hơn
            }
            let r = job(&c).map(|p| pixels(p.data(), p.width(), p.height()));
            on_ui(move |a| {
                if a.preview_gen.load(Relaxed) != g {
                    return;
                }
                a.booth(|b| b.set_composing(false));
                match r {
                    Ok(p) => a.booth(|b| b.set_composite(Image::from_rgba8_premultiplied(p))),
                    Err(e) => a.toast(&trf("Không ghép được ảnh: {}", &[&lang::error(&e)]), true),
                }
            });
        }));
    }
    fn make_frame_thumbs(&mut self) {
        let g = self.thumbs_gen.fetch_add(1, Relaxed) + 1;
        let (now, c, layout) = (self.thumbs_gen.clone(), self.composer.clone(), self.layout);
        let shots = self.shots.clone();
        self.refresh_frames();
        spawn("frame-thumbs", move || {
            let scale = 210.0 / layout.h;
            let w = (layout.slot(0)[2] * scale * 1.5).max(8.0) as u32;
            let shots: Shots = shots.iter().map(|s| s.as_ref().map(|i| Arc::new(image::imageops::thumbnail(&**i, w, (w * i.height() / i.width()).max(1))))).collect();
            for t in &c.themes {
                if now.load(Relaxed) != g {
                    return;
                }
                if let Ok(p) = c.compose(&ComposeInput { layout, theme: t, shots: &shots, caption: "", date: None, stickers: &[], scale }) {
                    let (id, px) = (t.id.clone(), pixels(p.data(), p.width(), p.height()));
                    on_ui(move |a| {
                        if a.thumbs_gen.load(Relaxed) == g {
                            a.set_frame_thumb(id, Image::from_rgba8_premultiplied(px));
                        }
                    });
                }
            }
        });
    }
    fn set_frame_thumb(&mut self, id: String, img: Image) {
        self.booth(|b| {
            let m = b.get_frames();
            if let Some(i) = (0..m.row_count()).find(|i| m.row_data(*i).is_some_and(|r| r.id == id.as_str())) {
                m.set_row_data(i, FrameInfo { thumb: img.clone(), ..m.row_data(i).unwrap() });
            }
        });
        self.frame_thumbs.insert(id, img);
    }
    fn refresh_frames(&self) {
        self.booth(|b| {
            let cat = b.get_frame_category();
            let v: Vec<FrameInfo> = self
                .composer
                .themes
                .iter()
                .filter(|t| cat == "all" || cat == t.category.as_str())
                .map(|t| FrameInfo { id: t.id.as_str().into(), name: t.label().into(), category: t.category.as_str().into(), thumb: self.frame_thumbs.get(&t.id).cloned().unwrap_or_default() })
                .collect();
            b.set_frames(ModelRc::new(VecModel::from(v)));
        });
    }
    fn refresh_stickers(&mut self) {
        let c = self.composer.clone();
        for s in &c.stickers {
            if !self.sticker_thumbs.contains_key(&s.id) {
                if let Some(p) = c.sticker_pixmap(&s.id, 112) {
                    self.sticker_thumbs.insert(s.id.clone(), Image::from_rgba8_premultiplied(pixels(p.data(), p.width(), p.height())));
                }
            }
        }
        self.booth(|b| {
            let cat = b.get_sticker_category();
            let v: Vec<StickerInfo> = c
                .stickers
                .iter()
                .filter(|t| cat == "all" || cat == t.category.as_str())
                .map(|t| StickerInfo { id: t.id.as_str().into(), name: t.label().into(), category: t.category.as_str().into(), thumb: self.sticker_thumbs.get(&t.id).cloned().unwrap_or_default() })
                .collect();
            b.set_stickers(ModelRc::new(VecModel::from(v)));
        });
    }
    pub fn add_sticker(&mut self, id: &str) {
        let Some(p) = self.composer.sticker_pixmap(id, 420) else { return };
        let uid = self.next_uid;
        self.next_uid += 1;
        // Lệch nhẹ mỗi lần thêm để không chồng khít lên nhau.
        let k = (self.stickers.len() % 5) as f32 * 0.05;
        let size = if self.layout.aspect() < 0.5 { 0.34 } else { 0.22 };
        let s = Sticker {
            uid,
            at: Placed { sticker: id.to_owned(), x: 0.5 + k, y: 0.42 + k, size, rotation: 0.0 },
            ratio: p.height() as f32 / p.width() as f32,
            image: Image::from_rgba8_premultiplied(pixels(p.data(), p.width(), p.height())),
        };
        self.placed_model.push(s.row());
        self.stickers.push(s);
        self.edits += 1;
        self.booth(|b| b.set_selected_sticker(uid));
    }
    fn move_sticker(&mut self, uid: i32, x: f32, y: f32, size: f32, rotation: f32) {
        if let Some(i) = self.stickers.iter().position(|s| s.uid == uid) {
            let s = &mut self.stickers[i];
            s.at = Placed { sticker: std::mem::take(&mut s.at.sticker), x, y, size, rotation };
            self.placed_model.set_row_data(i, s.row());
            self.edits += 1;
        }
    }

    // -------------------------------------------------------------- xuất

    fn save(&mut self) {
        self.write_photo(false);
    }
    /// Ghi tấm ghép (và các tấm lẻ nếu có chọn) vào thư mục ảnh. auto: app tự lưu ngay khi ghép xong.
    fn write_photo(&mut self, auto: bool) {
        let (c, job, dir) = (self.composer.clone(), self.compose_job(EXPORT_SCALE, true), self.out_dir());
        let edits = self.edits;
        let jpg = self.store.photo_jpg.then_some(self.store.jpg_quality as u8);
        // Bấm lưu nhiều lần (đổi khung, thêm sticker) thì tấm lẻ chỉ ghi một lần.
        let singles: Vec<Arc<RgbaImage>> = if self.store.save_singles && !self.singles_saved { self.shots.iter().flatten().cloned().collect() } else { Vec::new() };
        self.singles_saved |= !singles.is_empty();
        self.booth(|b| b.set_saving(true));
        let _ = self.studio.send(Box::new(move || {
            let n = singles.len();
            let r = job(&c).and_then(|p| {
                std::fs::create_dir_all(&dir).context("không tạo được thư mục lưu")?;
                let t = pb_engine::local_time();
                let name = format!("Photobooth_{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}", t[0], t[1], t[2], t[3], t[4], t[5], t[6]);
                let ext = if jpg.is_some() { "jpg" } else { "png" };
                let path = dir.join(format!("{name}.{ext}"));
                compose::save_rgb(&compose::opaque_rgb(&p), &path, jpg)?;
                for (i, s) in singles.iter().enumerate() {
                    compose::save_rgb(&image::DynamicImage::ImageRgba8((**s).clone()).into_rgb8(), &dir.join(format!("{name}_{}.{ext}", i + 1)), jpg)?;
                }
                Ok(path)
            });
            on_ui(move |a| {
                a.booth(|b| b.set_saving(false));
                if std::mem::take(&mut a.leaving) {
                    if r.is_ok() {
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    a.booth(|b| {
                        b.set_exit_saving(false);
                        b.set_exit_asking(false);
                    });
                    a.postpone_update();
                }
                match r {
                    Ok(p) => {
                        a.saved_edits = a.saved_edits.max(edits);
                        let name = p.file_name().unwrap_or_default().to_string_lossy();
                        a.toast(&match (auto, n) {
                            (false, 0) => trf("Đã lưu {}", &[&name]),
                            (true, 0) => trf("Đã tự lưu {}", &[&name]),
                            (false, _) => trf("Đã lưu {} và {} tấm lẻ", &[&name, &n]),
                            (true, _) => trf("Đã tự lưu {} và {} tấm lẻ", &[&name, &n]),
                        }, false)
                    }
                    Err(e) => {
                        a.singles_saved &= n == 0; // lần sau ghi lại cả tấm lẻ
                        a.toast(&trf("Không lưu được ảnh: {}", &[&lang::error(&e)]), true)
                    }
                }
            });
        }));
    }
    fn copy(&mut self) {
        let (c, job) = (self.composer.clone(), self.compose_job(EXPORT_SCALE, true));
        let _ = self.studio.send(Box::new(move || {
            let r = job(&c).and_then(|p| {
                let (width, height) = (p.width() as usize, p.height() as usize);
                Ok(arboard::Clipboard::new()?.set_image(arboard::ImageData { width, height, bytes: p.take().into() })?)
            });
            on_ui(move |a| match r {
                Ok(()) => a.toast(tr("Đã sao chép ảnh"), false),
                Err(e) => a.toast(&trf("Không sao chép được: {}", &[&lang::error(&e)]), true),
            });
        }));
    }

    // -------------------------------------------------------------- ảnh xem trước bộ lọc, AR

    fn refresh_filters(&self) {
        self.booth(|b| {
            let cat = b.get_filter_category();
            let v: Vec<FilterInfo> = filters::all()
                .into_iter()
                .filter(|l| cat == "all" || cat == l.cat || l.id == "none")
                .map(|l| FilterInfo { id: l.id.into(), name: l.label().into(), category: l.cat.into(), thumb: self.filter_thumbs.get(l.id).cloned().unwrap_or_default() })
                .collect();
            b.set_filters(ModelRc::new(VecModel::from(v)));
        });
    }
    /// Bộ lọc xem trước ngay trên khuôn mặt đang đứng trước camera.
    fn make_filter_thumbs(&mut self, sample: bool) {
        const N: usize = 96;
        let (px, face) = match self.engine.sample_thumb(N) {
            Some(p) if !sample => p,
            _ if sample => (sample_scene(N), false),
            _ => return,
        };
        self.thumbs_at = (!sample).then(Instant::now);
        self.thumbs_had_face = face;
        spawn("filter-thumbs", move || {
            let v: Vec<(&'static str, Pixels)> = filters::all().into_iter().map(|l| (l.id, look_thumb(l, &px, N))).collect();
            on_ui(move |a| {
                a.filter_thumbs = v.into_iter().map(|(id, p)| (id, Image::from_rgba8(p))).collect();
                // Cập nhật tại chỗ để danh sách không nhảy vị trí cuộn.
                a.booth(|b| {
                    let m = b.get_filters();
                    for i in 0..m.row_count() {
                        let r = m.row_data(i).unwrap();
                        if let Some(t) = a.filter_thumbs.get(r.id.as_str()) {
                            m.set_row_data(i, FilterInfo { thumb: t.clone(), ..r });
                        }
                    }
                });
            });
        });
    }
    fn show_ar_items(&self) {
        let mut v = vec![ArInfo { id: "none".into(), name: tr("Không").into(), ..Default::default() }];
        v.extend(self.ar_defs.iter().zip(&self.ar_images).map(|(d, p)| ArInfo { id: d.id.as_str().into(), name: d.label().into(), thumb: p.clone() }));
        self.booth(|b| b.set_ar_items(ModelRc::new(VecModel::from(v))));
    }
}

/// Cắt viền trong suốt để biểu tượng nhỏ vẫn chiếm trọn ô xem trước.
fn trimmed(d: &[u8], w: usize, h: usize) -> Pixels {
    let solid = |x: usize, y: usize| d[(y * w + x) * 4 + 3] > 40;
    let cols: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| solid(x, y))).collect();
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| solid(x, y))).collect();
    let (Some(&x0), Some(&x1), Some(&y0), Some(&y1)) = (cols.first(), cols.last(), rows.first(), rows.last()) else { return Pixels::new(1, 1) };
    let v: Vec<u8> = (y0..=y1).flat_map(|y| d[(y * w + x0) * 4..(y * w + x1 + 1) * 4].iter().copied()).collect();
    pixels(&v, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32)
}

fn look_thumb(l: &filters::Look, px: &[[f32; 3]], n: usize) -> Pixels {
    let d: Vec<u8> = px.iter().flat_map(|p| { let c = l.apply(*p); [q(c[0]), q(c[1]), q(c[2]), 255] }).collect();
    pixels(&d, n as u32, n as u32)
}
fn q(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl Sticker {
    fn row(&self) -> PlacedSticker {
        PlacedSticker { uid: self.uid, image: self.image.clone(), x: self.at.x, y: self.at.y, size: self.at.size, rotation: self.at.rotation, ratio: self.ratio }
    }
}

/// Cảnh mẫu vẽ bằng công thức khi chưa có camera: trời, nắng, đồi, đủ dải màu để thấy khác biệt.
fn sample_scene(n: usize) -> Vec<[f32; 3]> {
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
            let mut c: [f32; 3] = mix([0.42, 0.66, 0.90], [0.98, 0.82, 0.72], y * 1.5);
            c = mix(c, [1.0, 0.95, 0.80], (0.17 - (x - 0.68).hypot(y - 0.32)) * 40.0);
            c = mix(c, [0.62, 0.68, 0.60], (y - 0.60 - 0.07 * (x * 7.0).sin()) * 60.0);
            c = mix(c, [0.86, 0.60, 0.50], (y - 0.74 + 0.08 * (x * 5.0 + 1.0).sin()) * 60.0);
            mix(c, [0.30, 0.34, 0.38], (y - 0.90 - 0.03 * (x * 9.0).cos()) * 60.0)
        })
        .collect()
}
