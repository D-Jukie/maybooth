//! Điều phối thời gian thực.
//!
//!   camera ──(khung mới nhất)──► luồng "live": điểm mốc đồng bộ ► GPU ► on_frame(texture)
//!                                     │ gửi khung khi rảnh ▲ mặt nạ, mặt mới
//!                                     ▼                    │
//!                               luồng "slow": tìm mặt, tách da/tóc/nền, xử lý ảnh chụp
//!
//! Điểm mốc chạy đồng bộ nên son/dáng mặt luôn khớp đúng khung đang hiện; phần nặng chạy nền.
use crate::ai::*;
use crate::ar3d::{Ar3d, Fit, Head, Model3d};
use crate::compose::{Composer, Layout, fit_shot};
use crate::filters;
use crate::frame::{Frame, Mailbox};
use crate::geom::{ArAnchor, ArPart, ArVertex, FaceGeom, ar_quad, forward_warp, warps};
use crate::gpu::*;
use crate::hand::{Hand, HandFinder, Trigger};
use crate::params::{P, Params};
use crate::preview;
use crate::tone::Tone;
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq)]
pub struct Settings {
    pub params: Params,
    pub filter: String,
    pub filter_strength: f32,
    pub lip: usize,
    pub background: usize,
    /// Ảnh nền người dùng tải lên; có thì thay cho màu `background`.
    pub backdrop: Option<Arc<Backdrop>>,
    pub mirror: bool,
    pub compare: bool,
    pub ar: String,
    pub style: Style,
}

/// Phong cách làm đẹp.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Style {
    /// AI chọn riêng cho từng người.
    #[default]
    Auto,
    Female,
    Male,
    /// Vẫn làm đẹp da nhưng không son, má hồng, mày, tạo khối.
    NoMakeup,
}
impl Style {
    pub const ALL: [(Style, &'static str); 4] = [(Style::Auto, "Tự động"), (Style::Female, "Nữ"), (Style::Male, "Nam"), (Style::NoMakeup, "Không son phấn")];
    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).map_or(Self::Auto, |s| s.0)
    }
    fn uses_ai(self) -> bool {
        matches!(self, Self::Auto | Self::NoMakeup)
    }
    fn pick(self, ai: f32) -> f32 {
        match self {
            Self::Female => 0.0,
            Self::Male => 1.0,
            _ => ai,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { params: Params::auto(), filter: "none".into(), filter_strength: 0.85, lip: 0, background: 0, backdrop: None, mirror: true, compare: false, ar: "none".into(), style: Style::Auto }
    }
}

#[derive(serde::Deserialize, Clone)]
struct ArFilePart {
    svg: String,
    anchor: ArAnchor,
    width: f32,
    #[serde(default)]
    dx: f32,
    #[serde(default)]
    dy: f32,
}
#[derive(serde::Deserialize, Clone)]
pub struct ArDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    name_en: String,
    #[serde(default)]
    parts: Vec<ArFilePart>,
    /// Mô hình 3D (chỉ có ở phụ kiện tải từ thư viện hiệu ứng).
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    fit: Fit,
    /// Thư mục riêng nếu tải từ thư viện hiệu ứng; None = có sẵn trong assets/ar.
    #[serde(skip)]
    dir: Option<PathBuf>,
}

impl ArDef {
    pub fn label(&self) -> &str {
        crate::lang::pick(&self.name, &self.name_en)
    }
    /// Đường dẫn cho `Composer::raster`.
    fn path(&self, file: &str) -> PathBuf {
        self.dir.as_ref().map_or_else(|| Path::new("ar").join(file), |d| d.join(file))
    }
    pub fn first_svg(&self) -> PathBuf {
        self.path(self.parts.first().map_or("", |p| p.svg.as_str()))
    }
    fn first_file(&self) -> PathBuf {
        self.path(self.model.as_deref().unwrap_or(""))
    }
    /// Có sẵn trong app (không phải tải từ thư viện hiệu ứng).
    pub fn built_in(&self) -> bool {
        self.dir.is_none()
    }
    pub fn solid(&self) -> bool {
        self.model.is_some()
    }
    /// Phụ kiện tải từ thư viện: thông số lấy từ `spec`, tệp nằm trong `dir`.
    pub fn from_spec(id: &str, spec: &serde_json::Value, dir: &Path) -> Result<Self> {
        #[derive(serde::Deserialize)]
        struct Body {
            name: String,
            #[serde(default)]
            name_en: String,
            #[serde(default)]
            parts: Vec<ArFilePart>,
            #[serde(default)]
            model: Option<String>,
            #[serde(default)]
            fit: Fit,
        }
        let b: Body = serde_json::from_value(spec.clone())?;
        anyhow::ensure!(b.model.is_some() == b.parts.is_empty(), "cần đúng một trong hai: parts hoặc model");
        anyhow::ensure!(b.parts.iter().all(|p| (0.02..=4.0).contains(&p.width) && p.dx.abs() <= 3.0 && p.dy.abs() <= 3.0), "vị trí phụ kiện vượt giới hạn");
        Ok(Self { id: id.to_owned(), name: b.name, name_en: b.name_en, parts: b.parts, model: b.model, fit: b.fit, dir: Some(dir.to_owned()) })
    }
    /// Đọc và dựng mô hình 3D; None = phụ kiện hình phẳng.
    pub fn load_model(&self) -> Result<Option<Model3d>> {
        let Some(m) = &self.model else { return Ok(None) };
        let p = self.path(m);
        Model3d::load(&std::fs::read(&p).with_context(|| p.display().to_string())?, self.fit).map(Some)
    }
    /// Mọi tệp hình mà phụ kiện này cần.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(|p| p.svg.as_str()).chain(self.model.as_deref())
    }
}

pub fn load_ar(assets: &Path) -> Vec<ArDef> {
    std::fs::read_to_string(assets.join("ar/index.json")).ok().and_then(|s| serde_json::from_str(&s).map_err(|e| eprintln!("ar/index.json: {e}")).ok()).unwrap_or_default()
}

#[derive(Default)]
struct ArSet {
    id: String,
    /// Lần đăng ký phụ kiện mà bộ này được nạp (xem `Shared::ar_gen`).
    lot: u64,
    /// Vẽ bằng `ar3d`: phụ kiện 3D có sẵn, hoặc `model`.
    solid: bool,
    model: Option<Arc<Model3d>>,
    parts: Vec<ArPart>,
    sprites: Vec<ArSprite>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub fps: f32,
    pub latency_ms: f32,
    pub ai_ms: f32,
    pub seg_ms: f32,
    pub faces: usize,
    /// Số người đang được lấy nét (0 = tắt hoặc không có ai).
    pub focused: usize,
    /// Hình xem trước đang được vẽ nhỏ hơn hình camera cho kịp.
    pub reduced: bool,
    /// Từng mặt trên hình hiển thị: tâm x, y và bề rộng (chia cho CHIỀU CAO khung), độ nghiêng (độ).
    pub heads: [[f32; 4]; MAX_FACES],
    pub tone: Tone,
}

pub trait Events: Send + Sync + 'static {
    /// Khung đã xử lý xong lệnh GPU. Gọi từ luồng live.
    fn on_frame(&self, tex: wgpu::Texture, stats: Stats);
    /// Ảnh chụp đã xử lý và cắt theo ô. Gọi từ luồng slow.
    fn on_shot(&self, ticket: u64, img: Result<(image::RgbaImage, Arc<Raw>)>);
    /// Khuôn mặt đang ngược/nằm ngang: nên xoay hình thêm `turns` × 90° theo chiều kim đồng hồ.
    fn on_turn(&self, turns: u8);
    /// Có người vừa giơ dấu OK (chỉ khi đã bật bằng `watch_gesture`).
    fn on_gesture(&self);
    /// Không bật được NPU, việc nền đã quay về CPU.
    fn on_npu_failed(&self, why: String);
    fn on_error(&self, msg: String);
}

/// Mọi thứ cần để xử lý lại một tấm đã chụp với thông số khác, không phải chạy lại AI.
pub struct Raw {
    frame: Arc<Frame>,
    faces: Vec<Face>,
    focus: Vec<f32>,
    /// Kiểu làm đẹp từng mặt theo AI: 0 nữ .. 1 nam.
    masc: Vec<f32>,
    tone: Tone,
    seg: SegMask,
    matte: Matte,
    mirror: bool,
}

enum ShotSource {
    /// Loạt khung vừa bấm máy, khung đẹp nhất đứng đầu.
    New { scenes: Vec<Arc<Scene>>, focus: Vec<(u32, f32)>, masc: Vec<(u32, f32)>, tone: Tone },
    Again(Arc<Raw>),
}
struct ShotJob {
    ticket: u64,
    source: ShotSource,
    settings: Settings,
    layout: &'static Layout,
}

/// Chọn người để lấy nét: 1 người thì 1, 2 người thì cả 2. Ai có mặt nhỏ hơn khoảng nửa mặt lớn nhất
/// là người đứng xa phía sau. Ngưỡng vào/ra lệch nhau để không nhấp nháy khi đứng sát ngưỡng.
pub fn pick_focus(widths: &[(u32, f32)], prev: &[(u32, f32)]) -> Vec<bool> {
    let max = widths.iter().map(|w| w.1).fold(0.0, f32::max);
    widths
        .iter()
        .map(|(id, w)| {
            let was = prev.iter().find(|p| p.0 == *id).map(|p| p.1 > 0.5);
            *w >= max * match was { Some(true) => 0.42, Some(false) => 0.55, None => 0.48 }
        })
        .collect()
}
/// Chuyển nét mượt như ống kính thật (khoảng 0,4 giây) thay vì nhảy.
fn ease_focus(faces: &[Face], prev: &[(u32, f32)], dt: f32) -> Vec<(u32, f32)> {
    let widths: Vec<_> = faces.iter().map(|f| (f.id, face_width(&f.pts))).collect();
    let k = 1.0 - (-dt / 0.14).exp();
    pick_focus(&widths, prev)
        .iter()
        .zip(faces)
        .map(|(on, f)| {
            let from = prev.iter().find(|p| p.0 == f.id).map_or(0.0, |p| p.1);
            (f.id, from + (*on as u8 as f32 - from) * k)
        })
        .collect()
}

struct Scene {
    frame: Arc<Frame>,
    faces: Vec<Face>,
}

#[derive(Default)]
struct SlowQueue {
    shots: VecDeque<ShotJob>,
    live: Option<LiveJob>,
    stop: bool,
}

#[derive(Clone)]
struct LiveJob {
    frame: Arc<Frame>,
    still: bool,
    mask: bool,
    matte: bool,
    detect: bool,
    /// (id mặt, vùng mặt, số lần đã hỏi) cần chọn kiểu làm đẹp.
    style: Vec<(u32, Roi, u32)>,
    /// Thử tìm mặt sau khi xoay hình từng này × 90°.
    probe: bool,
}

struct SlowResult {
    frame: Arc<Frame>,
    still: bool,
    rois: Option<Vec<Roi>>,
    mask: Option<SegMask>,
    matte: Option<Matte>,
    /// (id mặt, tổng điểm, số phiếu)
    style: Vec<(u32, f32, u32)>,
    /// Đã kiểm chiều ảnh: cần xoay thêm mấy lần 90° (None = chưa rõ).
    probe: Option<Option<u8>>,
}

struct Shared {
    settings: Mutex<Settings>,
    version: AtomicU64,
    stop: AtomicBool,
    paused: AtomicBool,
    still: Mutex<Option<Arc<Frame>>>,
    still_gen: AtomicU64,
    capture: Mutex<Option<(u64, &'static Layout)>>,
    slow: Mutex<SlowQueue>,
    slow_cv: Condvar,
    slow_busy: AtomicBool,
    results: Mutex<Vec<SlowResult>>,
    seg_us: AtomicU64,
    scene: Mutex<Option<Arc<Scene>>>,
    gesture: AtomicBool,
    npu: AtomicBool,
    preview_auto: AtomicBool,
    /// Mọi phụ kiện AR; `ar_gen` tăng mỗi lần danh sách đổi để các luồng nạp lại.
    ar: Mutex<Vec<ArDef>>,
    ar_gen: AtomicU64,
    /// Mô hình 3D đang dùng, để hai luồng không giữ hai bản.
    ar_model: Mutex<Option<(PathBuf, Weak<Model3d>)>>,
}

pub struct Engine {
    sh: Arc<Shared>,
    pub mailbox: Arc<Mailbox>,
    pub gpu: Gpu,
    threads: Vec<std::thread::JoinHandle<()>>,
}

pub struct EnginePaths {
    pub assets: PathBuf,
    pub onnxruntime: PathBuf,
    /// Chạy việc nền trên NPU ngay từ đầu.
    pub npu: bool,
    /// Xem `Engine::set_preview_auto`.
    pub preview_auto: bool,
}

impl Engine {
    pub fn start(gpu: &Gpu, paths: EnginePaths, composer: Arc<Composer>, settings: Settings, ev: Arc<dyn Events>) -> Result<Self> {
        init_runtime(&paths.onnxruntime)?;
        let sh = Arc::new(Shared {
            settings: Mutex::new(settings),
            version: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            still: Mutex::new(None),
            still_gen: AtomicU64::new(0),
            capture: Mutex::new(None),
            slow: Default::default(),
            slow_cv: Condvar::new(),
            slow_busy: AtomicBool::new(false),
            results: Default::default(),
            seg_us: AtomicU64::new(0),
            scene: Mutex::new(None),
            gesture: AtomicBool::new(false),
            npu: AtomicBool::new(paths.npu),
            preview_auto: AtomicBool::new(paths.preview_auto),
            ar: Mutex::new(load_ar(&paths.assets)),
            ar_gen: AtomicU64::new(1),
            ar_model: Mutex::new(None),
        });
        let mailbox = Arc::new(Mailbox::default());
        let models = paths.assets.join("models");
        let npu_library = npu_library(paths.onnxruntime.parent().unwrap_or(Path::new("")));
        let pl = Pipeline::new(&gpu.device, &gpu.queue, 3);
        let still_pl = pl.sibling(1);
        let software = gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        let mut threads = Vec::new();
        {
            let (sh, ev, models) = (sh.clone(), ev.clone(), models.clone());
            let comp = composer.clone();
            threads.push(std::thread::Builder::new().name("slow".into()).spawn(move || guard(&ev.clone(), "phân tích ảnh", || slow_loop(&sh, &models, &npu_library, still_pl, &comp, &ev)))?);
        }
        {
            let (sh, ev, models) = (sh.clone(), ev.clone(), models.clone());
            threads.push(std::thread::Builder::new().name("gesture".into()).spawn(move || guard(&ev.clone(), "nhận dấu tay", || gesture_loop(&sh, &models, &*ev)))?);
        }
        {
            let (sh, mb, ev) = (sh.clone(), mailbox.clone(), ev);
            threads.push(std::thread::Builder::new().name("live".into()).spawn(move || {
                boost_thread();
                guard(&ev.clone(), "xử lý trực tiếp", || live_loop(&sh, &mb, &models, pl, software, &composer, &*ev))
            })?);
        }
        Ok(Self { sh, mailbox, gpu: gpu.clone(), threads })
    }

    pub fn update(&self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.sh.settings.lock().unwrap());
        self.sh.version.fetch_add(1, Relaxed);
        self.mailbox.wake();
    }
    /// Đổi danh sách phụ kiện AR (vừa tải thêm hoặc xoá bớt). Món đang dùng được nạp lại ngay ở khung kế tiếp.
    pub fn set_ar(&self, defs: Vec<ArDef>) {
        *self.sh.ar.lock().unwrap() = defs;
        self.sh.ar_gen.fetch_add(1, Relaxed);
        self.sh.version.fetch_add(1, Relaxed);
        self.mailbox.wake();
    }
    pub fn settings(&self) -> Settings {
        self.sh.settings.lock().unwrap().clone()
    }
    /// Chụp khung kế tiếp; kết quả về qua `on_shot` với cùng ticket.
    pub fn capture(&self, ticket: u64, layout: &'static Layout) {
        *self.sh.capture.lock().unwrap() = Some((ticket, layout));
        self.sh.version.fetch_add(1, Relaxed);
        self.mailbox.wake();
    }
    /// Xử lý lại ảnh đã chụp với thông số hiện tại. Thay cho mọi yêu cầu xử lý lại còn đang chờ.
    pub fn reprocess(&self, shots: Vec<(u64, Arc<Raw>)>, layout: &'static Layout) {
        let settings = Settings { compare: false, ..self.settings() };
        let mut q = self.sh.slow.lock().unwrap();
        q.shots.retain(|j| matches!(j.source, ShotSource::New { .. }));
        q.shots.extend(shots.into_iter().map(|(ticket, raw)| ShotJob { ticket, source: ShotSource::Again(raw), settings: settings.clone(), layout }));
        self.sh.slow_cv.notify_one();
    }
    /// Bỏ các ảnh chụp chưa xử lý (khi huỷ).
    pub fn cancel_captures(&self) {
        *self.sh.capture.lock().unwrap() = None;
        self.sh.slow.lock().unwrap().shots.clear();
    }
    pub fn set_still(&self, f: Option<Frame>) {
        *self.sh.still.lock().unwrap() = f.map(Arc::new);
        self.sh.still_gen.fetch_add(1, Relaxed);
        self.mailbox.wake();
    }
    /// Tạm dừng khi ở màn ghép ảnh / thu nhỏ cửa sổ: CPU, GPU về gần 0.
    pub fn set_paused(&self, p: bool) {
        self.sh.paused.store(p, Relaxed);
        self.mailbox.wake();
    }
    /// Bật/tắt việc tìm dấu tay OK trên hình camera. Tắt thì luồng này ngủ hẳn.
    pub fn watch_gesture(&self, on: bool) {
        if self.sh.gesture.swap(on, Relaxed) != on {
            self.wake_gesture();
        }
    }
    /// Chuyển việc nền (tìm mặt, tách nền, tách da và tóc) sang NPU hoặc về CPU, áp dụng từ việc kế tiếp.
    pub fn set_npu(&self, on: bool) {
        self.sh.npu.store(on, Relaxed);
    }
    /// Cho phép hạ cỡ hình xem trước khi card đồ hoạ vẽ không kịp. Ảnh chụp không bị ảnh hưởng.
    pub fn set_preview_auto(&self, on: bool) {
        self.sh.preview_auto.store(on, Relaxed);
    }
    fn wake_gesture(&self) {
        self.threads.iter().filter(|t| t.thread().name() == Some("gesture")).for_each(|t| t.thread().unpark());
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.sh.stop.store(true, Relaxed);
        self.sh.slow.lock().unwrap().stop = true;
        self.sh.slow_cv.notify_all();
        self.mailbox.wake();
        self.wake_gesture();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn guard(ev: &Arc<dyn Events>, what: &str, f: impl FnOnce() -> Result<()>) {
    if let Err(e) = f() {
        ev.on_error(crate::lang::trf("Lỗi {}: {}", &[&crate::lang::tr(what), &crate::lang::error(&e)]));
    }
}

fn boost_thread() {
    use windows::Win32::System::Threading::*;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

// -------------------------------------------------------------------- dấu tay

/// Nhìn khung mới nhất khoảng 8 lần/giây. Nghỉ quá 20 giây thì nhả model khỏi RAM.
fn gesture_loop(sh: &Shared, models: &Path, ev: &dyn Events) -> Result<()> {
    const EVERY: Duration = Duration::from_millis(120);
    let mut finder: Option<HandFinder> = None;
    let mut trigger = Trigger::default();
    let mut last = None;
    while !sh.stop.load(Relaxed) {
        if !sh.gesture.load(Relaxed) || sh.paused.load(Relaxed) {
            last = None;
            trigger = Trigger::rest();
            match &mut finder {
                Some(f) => {
                    f.clear();
                    std::thread::park_timeout(Duration::from_secs(20));
                    if !sh.gesture.load(Relaxed) {
                        finder = None;
                    }
                }
                // Hết tạm dừng không gọi luồng này dậy nên vẫn phải tự ngó lại.
                None if sh.gesture.load(Relaxed) => std::thread::park_timeout(EVERY),
                None => std::thread::park(),
            }
            continue;
        }
        let t = Instant::now();
        if let Some(sc) = sh.scene.lock().unwrap().clone().filter(|s| last != Some(s.frame.arrived)) {
            last = Some(sc.frame.arrived);
            let faces: Vec<[f32; 3]> = positions(&sc.faces).iter().map(|p| [p.1[0], p.1[1], p.2]).collect();
            if finder.is_none() {
                finder = Some(HandFinder::new(models)?);
            }
            let ok = finder.as_mut().unwrap().look(&sc.frame, &faces)?.iter().any(Hand::is_ok);
            drop(sc);
            if trigger.update(ok, Instant::now()) && sh.gesture.load(Relaxed) {
                ev.on_gesture();
            }
        }
        std::thread::park_timeout(EVERY.saturating_sub(t.elapsed()));
    }
    Ok(())
}

// -------------------------------------------------------------------- luồng chậm

/// Model chỉ nạp khi cần và bỏ sau một lúc không dùng, để RAM lúc rảnh ở mức thấp nhất.
struct Lazy<T> {
    path: PathBuf,
    make: fn(&Path) -> Result<T>,
    v: Option<(T, Instant)>,
}
impl<T> Lazy<T> {
    fn new(path: PathBuf, make: fn(&Path) -> Result<T>) -> Self {
        Self { path, make, v: None }
    }
    fn get(&mut self) -> Result<&mut T> {
        if self.v.is_none() {
            self.v = Some(((self.make)(&self.path)?, Instant::now()));
        }
        let v = self.v.as_mut().unwrap();
        v.1 = Instant::now();
        Ok(&mut v.0)
    }
    fn expire(&mut self, secs: u64) {
        if self.v.as_ref().is_some_and(|v| v.1.elapsed() > Duration::from_secs(secs)) {
            self.v = None;
        }
    }
}

struct SlowAi {
    det: Detector,
    seg: Lazy<Segmenter>,
    /// Bản nhanh cho xem trực tiếp, bản kỹ cho ảnh chụp và ảnh tĩnh.
    matte: Lazy<Matting>,
    matte_hq: Lazy<Matting>,
    styler: Lazy<Styler>,
}

impl SlowAi {
    fn new(models: &Path) -> Result<Self> {
        Ok(Self {
            det: Detector::new(&models.join("face_yunet.onnx"))?,
            seg: Lazy::new(models.join("selfie_multiclass.onnx"), |p| Segmenter::new(p)),
            matte: Lazy::new(models.join("matting_medium.onnx"), |p| Matting::new(p, 2)),
            matte_hq: Lazy::new(models.join("matting_large.onnx"), |p| Matting::new(p, 4)),
            styler: Lazy::new(models.join("makeup_style.onnx"), |p| Styler::new(p)),
        })
    }
}

fn slow_loop(sh: &Shared, models: &Path, npu_library: &Path, mut pl: Pipeline, comp: &Composer, ev: &Arc<dyn Events>) -> Result<()> {
    let mut npu = false;
    let mut ai = SlowAi::new(models)?;
    let mut ar = ArSet::default();
    enum Work {
        Shot(ShotJob),
        Live(LiveJob),
        Idle,
    }
    let started = Instant::now();
    loop {
        let work = {
            let mut q = sh.slow.lock().unwrap();
            loop {
                if q.stop {
                    return Ok(());
                }
                if let Some(s) = q.shots.pop_front() {
                    break Work::Shot(s);
                }
                if let Some(j) = q.live.take() {
                    break Work::Live(j);
                }
                let (g, t) = sh.slow_cv.wait_timeout(q, Duration::from_secs(3)).unwrap();
                q = g;
                if t.timed_out() {
                    break Work::Idle;
                }
            }
        };
        let want = sh.npu.load(Relaxed);
        if want != npu {
            npu = want;
            if let Err(e) = use_npu(npu_library, npu) {
                npu = false;
                sh.npu.store(false, Relaxed);
                ev.on_npu_failed(format!("{e:#}"));
            }
            ai = SlowAi::new(models)?;
        }
        match work {
            Work::Idle => pl.release(),
            Work::Shot(j) => {
                if ar.stale(sh, &j.settings.ar) {
                    ar = ArSet::load(sh, &j.settings.ar, comp, &pl);
                }
                let r = match j.source {
                    ShotSource::New { scenes, focus, masc, tone } => develop(&mut ai, scenes, &focus, &masc, tone, j.settings.mirror).map(Arc::new),
                    ShotSource::Again(r) => Ok(r),
                };
                let r = r.and_then(|raw| Ok((render_shot(&mut pl, &raw, &j.settings, &ar, j.layout, started)?, raw)));
                ev.on_shot(j.ticket, r);
            }
            Work::Live(j) => {
                let f = &j.frame;
                let rois = j.detect.then(|| ai.det.detect(f)).transpose()?;
                let t = Instant::now();
                let matte = match (j.matte, j.still) {
                    (true, true) => Some(ai.matte_hq.get()?.run(f, false)?),
                    (true, false) => Some(ai.matte.get()?.run(f, true)?),
                    _ => None,
                };
                let mask = if j.mask { Some(ai.seg.get()?.run(f, !j.still)?) } else { None };
                if mask.is_some() || matte.is_some() {
                    sh.seg_us.store(t.elapsed().as_micros() as u64, Relaxed);
                }
                let mut style = Vec::new();
                for (id, r, n) in &j.style {
                    let zooms: &[f32] = if j.still { &[0.75, 0.87, 1.0] } else { &[[0.75, 1.0, 0.87][*n as usize % 3]] };
                    let mut sum = 0.0;
                    for z in zooms {
                        sum += ai.styler.get()?.run(f, r, *z)?;
                    }
                    style.push((*id, sum, zooms.len() as u32));
                }
                let probe = if j.probe { Some(ai.det.upright(f)?) } else { None };
                sh.results.lock().unwrap().push(SlowResult { still: j.still, rois, mask, matte, style, probe, frame: j.frame });
                sh.slow_busy.store(false, Relaxed);
                if j.still {
                    sh.version.fetch_add(1, Relaxed);
                }
            }
        }
        if ai.styler.v.is_some() || ai.matte_hq.v.is_some() || !matches!(ai.seg.v, None) {
            ai.styler.expire(8);
            ai.matte_hq.expire(15);
            ai.matte.expire(30);
            ai.seg.expire(30);
        }
    }
}

/// "Tráng" ảnh chụp: gộp loạt khung cho sạch nhiễu, tách lớp ở chất lượng cao nhất đúng trên khung này.
fn develop(ai: &mut SlowAi, scenes: Vec<Arc<Scene>>, focus: &[(u32, f32)], masc: &[(u32, f32)], tone: Tone, mirror: bool) -> Result<Raw> {
    let best = &scenes[0];
    let others: Vec<Arc<Frame>> = scenes[1..].iter().map(|s| s.frame.clone()).collect();
    let frame = if others.is_empty() { best.frame.clone() } else { Arc::new(best.frame.stack(&others)) };
    let seg = ai.seg.get()?;
    seg.reset();
    let mask = seg.run(&frame, false)?;
    seg.reset();
    let matte = ai.matte_hq.get()?.run(&frame, false)?;
    let look = |v: &[(u32, f32)], id: u32, d: f32| v.iter().find(|x| x.0 == id).map_or(d, |x| x.1);
    Ok(Raw {
        faces: best.faces.iter().map(|x| Face { fade: 1.0, ..x.clone() }).collect(),
        focus: best.faces.iter().map(|f| (look(focus, f.id, 1.0) > 0.5) as u8 as f32).collect(),
        masc: best.faces.iter().map(|f| look(masc, f.id, 0.5)).collect(),
        frame,
        tone,
        seg: mask,
        matte,
        mirror,
    })
}

fn render_shot(pl: &mut Pipeline, raw: &Raw, s: &Settings, ar: &ArSet, layout: &'static Layout, started: Instant) -> Result<image::RgbaImage> {
    pl.set_seg(&raw.seg);
    pl.set_matte(Some(&raw.matte));
    let s = Settings { mirror: raw.mirror, ..s.clone() };
    let f = &raw.frame;
    let t = draw(pl, &View { f, size: [f.width, f.height], faces: &raw.faces, focus: &raw.focus, masc: &raw.masc, tone: &raw.tone, s: &s, ar, seg: true, motion: &[], matte_motion: &[], temporal: false, seed: (f.seq % 997) as f32 / 997.0, time: started.elapsed().as_secs_f32() });
    Ok(fit_shot(pl.read_back(&t)?, layout))
}

/// Chất lượng một khung để chọn từ loạt chụp: khuôn mặt nét và không nhắm mắt.
fn shot_score(s: &Scene) -> f32 {
    let f = &s.frame;
    if s.faces.is_empty() {
        return f.sharpness(f.width as f32 * 0.25, f.height as f32 * 0.2, f.width as f32 * 0.5, f.height as f32 * 0.6);
    }
    let mut sharp = 0.0;
    let mut eyes = f32::MAX;
    for x in &s.faces {
        let w = face_width(&x.pts);
        let c = x.pts[6];
        sharp += f.sharpness(c[0] - w * 0.4, c[1] - w * 0.35, w * 0.8, w * 0.8);
        // Chỉ xét mắt khi mặt đủ to và không quay nghiêng (mắt khuất đo không đúng).
        if w > 60.0 && yaw_amount(&x.pts) < 0.45 {
            eyes = eyes.min(eye_open(&x.pts));
        }
    }
    let open = if eyes == f32::MAX { 1.0 } else { ((eyes - 0.08) / 0.16).clamp(0.0, 1.0) };
    sharp / s.faces.len() as f32 * (0.15 + 0.85 * open)
}

// -------------------------------------------------------------------- luồng trực tiếp

struct View<'a> {
    f: &'a Frame,
    /// Cỡ vẽ, thường bằng cỡ khung.
    size: [u32; 2],
    faces: &'a [Face],
    focus: &'a [f32],
    masc: &'a [f32],
    tone: &'a Tone,
    s: &'a Settings,
    ar: &'a ArSet,
    seg: bool,
    motion: &'a [SegMotion],
    matte_motion: &'a [SegMotion],
    temporal: bool,
    seed: f32,
    time: f32,
}

fn draw(pl: &mut Pipeline, v: &View) -> wgpu::Texture {
    let (f, s) = (v.f, v.s);
    let size = v.size.map(|n| n as f32);
    let k = size[0] / f.width as f32;
    let small: Vec<Face>;
    let faces = if k == 1.0 {
        v.faces
    } else {
        small = v.faces.iter().map(|x| x.scaled(k)).collect();
        &small[..]
    };
    let geoms: Vec<FaceGeom> = faces
        .iter()
        .enumerate()
        .map(|(i, x)| FaceGeom { masc: s.style.pick(v.masc.get(i).copied().unwrap_or(0.5)), ..FaceGeom::new(x, size[0], s.mirror) })
        .collect();
    let mut params = if s.compare { Params::neutral() } else { s.params.clone() };
    let wb = v.tone.apply(&mut params);
    let mut verts: Vec<ArVertex> = Vec::new();
    let mut calls = Vec::new();
    let mut warped: Vec<Pts> = Vec::new();
    let solid = !s.compare && v.ar.solid;
    if !s.compare && (solid || !v.ar.parts.is_empty()) {
        let mut ops = Vec::new();
        warps(&geoms, &params, &mut ops);
        for g in &geoms {
            if solid {
                let mut p = g.pts.clone();
                p.iter_mut().for_each(|q| *q = forward_warp(&ops, *q));
                warped.push(p);
                continue;
            }
            for (i, p) in v.ar.parts.iter().enumerate() {
                let a = verts.len() as u32;
                ar_quad(g, p, &ops, size, &mut verts);
                calls.push((a..verts.len() as u32, i));
            }
        }
    }
    let heads: Vec<Head> = warped.iter().zip(faces).map(|(p, x)| Head { id: x.id, pts: p, z: &x.z, fade: x.fade, mirrored: s.mirror }).collect();
    pl.render(&Job {
        size: v.size,
        focus: v.focus,
        look: filters::find(if s.compare { "none" } else { &s.filter }),
        look_strength: s.filter_strength,
        lip_index: s.lip,
        bg_index: if s.compare { 0 } else { s.background },
        backdrop: s.backdrop.as_deref().filter(|_| !s.compare),
        mirror: s.mirror,
        seg: v.seg,
        motion: v.motion,
        matte_motion: v.matte_motion,
        ar: &calls,
        ar_vertices: &verts,
        sprites: &v.ar.sprites,
        temporal: v.temporal,
        seed: v.seed,
        wb,
        makeup: s.style != Style::NoMakeup,
        ar3d: solid.then_some(Ar3dJob { item: &s.ar, model: v.ar.model.as_ref(), heads: &heads, time: v.time }),
        ..Job::new(f, &geoms, &params)
    })
}

impl ArSet {
    fn stale(&self, sh: &Shared, id: &str) -> bool {
        self.id != id || self.lot != sh.ar_gen.load(Relaxed)
    }
    fn load(sh: &Shared, id: &str, c: &Composer, pl: &Pipeline) -> Self {
        let lot = sh.ar_gen.load(Relaxed);
        let def = sh.ar.lock().unwrap().iter().find(|d| d.id == id).cloned();
        let mut set = load_ar_set(id, def.as_ref(), c, pl);
        set.lot = lot;
        let Some(d) = def.filter(|d| d.solid() && !set.solid) else { return set };
        let path = d.first_file();
        let mut kept = sh.ar_model.lock().unwrap();
        set.model = kept.as_ref().filter(|k| k.0 == path).and_then(|k| k.1.upgrade()).or_else(|| {
            let m = Arc::new(d.load_model().map_err(|e| eprintln!("{id}: {e:#}")).ok()??);
            *kept = Some((path, Arc::downgrade(&m)));
            Some(m)
        });
        set.solid = set.model.is_some();
        set
    }
}
fn load_ar_set(id: &str, def: Option<&ArDef>, c: &Composer, pl: &Pipeline) -> ArSet {
    let mut set = ArSet { id: id.to_owned(), solid: Ar3d::has(id), ..Default::default() };
    let Some(d) = def.filter(|_| !set.solid) else { return set };
    for p in &d.parts {
        if let Some(pm) = c.raster(d.path(&p.svg), 512) {
            set.parts.push(ArPart { anchor: p.anchor, width: p.width, dx: p.dx, dy: p.dy, ratio: pm.height() as f32 / pm.width() as f32 });
            set.sprites.push(pl.sprite(pm.width(), pm.height(), pm.data()));
        }
    }
    set
}

/// Tâm + bề rộng từng mặt (điểm ảnh, chưa lật gương) để bù chuyển động cho mặt nạ.
type FacePos = Vec<(u32, [f32; 2], f32)>;
fn positions(faces: &[Face]) -> FacePos {
    faces
        .iter()
        .map(|f| {
            let p = &f.pts;
            let c = |k: usize| (p[234][k] + p[454][k] + p[10][k] + p[152][k]) * 0.25;
            (f.id, [c(0), c(1)], face_width(p))
        })
        .collect()
}

/// (cần tách da/tóc, cần tách nền kỹ, đang thay/xoá nền rõ rệt)
fn needs_mask(s: &Settings, solid_ar: bool) -> (bool, bool, bool) {
    let g = |p| s.params.get(p) != 0.0;
    let bg = s.background > 0 || s.backdrop.is_some() || g(P::BGBLUR) || g(P::BGDIM) || g(P::BGSAT);
    let skin = [P::SMOOTH, P::BLEMISH, P::EVEN, P::WHITEN, P::ROSY, P::UNDEREYE, P::BLUSH, P::CONTOUR, P::SHARPEN].into_iter().any(g);
    let person = bg || g(P::FOCUS);
    (person || skin || solid_ar, person, bg)
}

/// Theo dõi chiều ảnh: hỏi bộ dò mặt hướng nào mới là đứng thẳng, đủ phiếu liên tiếp thì đề nghị xoay.
#[derive(Default)]
struct Upright {
    guess: u8,
    hits: u32,
    asked: Option<Instant>,
    /// Đã chắc là đúng chiều: chỉ thỉnh thoảng kiểm lại (điện thoại có thể bị xoay giữa chừng).
    sure: bool,
    /// Đã tự xoay mấy lần; quá nhiều thì thôi, tránh hình quay qua quay lại.
    turned: u32,
}
impl Upright {
    fn due(&mut self, faces: bool, now: Instant) -> bool {
        let gap = match (self.sure, faces || self.hits > 0) {
            (true, _) => 5000,
            (false, true) => 300,
            (false, false) => 900,
        };
        let due = self.turned < 4 && self.asked.is_none_or(|t| now - t >= Duration::from_millis(gap));
        if due {
            self.asked = Some(now);
        }
        due
    }
    fn answer(&mut self, k: Option<u8>) -> Option<u8> {
        let Some(k) = k else {
            self.hits = 0;
            return None;
        };
        if self.guess != k {
            (self.guess, self.hits) = (k, 0);
        }
        self.hits += 1;
        self.sure = k == 0 && (self.sure || self.hits >= 3);
        // Nằm ngang cần chắc hơn lộn ngược vì có người nằm chụp.
        let need = if k == 2 { 3 } else { 7 };
        (k != 0 && self.hits >= need).then(|| {
            (self.hits, self.turned) = (0, self.turned + 1);
            k
        })
    }
    fn restart(&mut self) {
        *self = Self { turned: self.turned, ..Self::default() };
    }
}

/// Phiếu chọn kiểu làm đẹp của một người và giá trị đang áp dụng (chuyển dần).
struct Ballot {
    id: u32,
    sum: f32,
    n: u32,
    asked: Instant,
    now: f32,
}
impl Ballot {
    fn target(&self) -> f32 {
        if self.n == 0 {
            return 0.5;
        }
        // Chưa chắc chắn thì ở giữa: son phấn nhẹ, chỉnh dáng nhẹ.
        let t = ((self.sum / self.n as f32 - 0.25) / 0.5).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

struct Burst {
    ticket: u64,
    layout: &'static Layout,
    settings: Settings,
    focus: Vec<(u32, f32)>,
    masc: Vec<(u32, f32)>,
    tone: Tone,
    scenes: Vec<(f32, Arc<Scene>)>,
    since: Instant,
}
/// Số khung của một lần bấm máy: chọn khung nét, mở mắt nhất rồi gộp với các khung lân cận.
const BURST: usize = 6;
const STACK: usize = 4;

impl Burst {
    fn finish(mut self) -> ShotJob {
        self.scenes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = self.scenes[0].1.frame.seq;
        // Gộp các khung gần khung đẹp nhất về thời gian.
        self.scenes[1..].sort_by_key(|s| s.1.frame.seq.abs_diff(best));
        self.scenes.truncate(STACK);
        ShotJob {
            ticket: self.ticket,
            source: ShotSource::New { scenes: self.scenes.into_iter().map(|s| s.1).collect(), focus: self.focus, masc: self.masc, tone: self.tone },
            settings: self.settings,
            layout: self.layout,
        }
    }
}

/// Hai khung: card vẽ khung này trong lúc CPU chuẩn bị khung sau.
const MAX_PENDING: usize = 2;

fn live_loop(sh: &Shared, mb: &Mailbox, models: &Path, mut pl: Pipeline, software: bool, comp: &Composer, ev: &dyn Events) -> Result<()> {
    let mut tracker = Tracker::new(&models.join("face_landmarks.onnx"))?;
    let mut ar = Arc::new(ArSet { id: "none".into(), ..Default::default() });
    let mut history: VecDeque<(u64, FacePos)> = VecDeque::new();
    // Vị trí mặt lúc tính từng loại mặt nạ đang dùng.
    let (mut seg_at, mut matte_at): (Option<FacePos>, Option<FacePos>) = (None, None);
    let mut have_seg = false;
    let mut still: Option<Arc<Scene>> = None;
    let mut still_ready = false;
    let (mut still_gen, mut drawn) = (0u64, 0u64);
    let started = Instant::now();
    let long_ago = started - Duration::from_secs(9);
    let (mut last_det, mut last_seg, mut last_matte, mut last_tone) = (long_ago, long_ago, long_ago, long_ago);
    let (mut gap_avg, mut gaps) = (0.0f32, 0u32);
    // Khung kế tiếp đến sau một quãng nghỉ (tạm dừng, camera chưa gửi hình), không phải do máy chậm.
    let mut rested = true;
    let mut last_frame = Instant::now();
    let mut stats = Stats::default();
    let mut mirror = None;
    let mut focus: Vec<(u32, f32)> = Vec::new();
    let mut ballots: Vec<Ballot> = Vec::new();
    let (mut tone, mut tone_to): (Tone, Option<Tone>) = (Tone::default(), None);
    let mut upright = Upright::default();
    let mut shape = (0u32, 0u32, 0u8);
    let mut burst: Option<Burst> = None;
    let mut fit = preview::Fit::new(software);
    let mut fit_at = Instant::now();
    // Khung camera gần nhất (số thứ tự, lúc nhận) và khoảng cách trung bình giữa hai khung nó gửi, mili giây.
    let (mut beat, mut every) = ((0u64, started), 33.0f32);

    while !sh.stop.load(Relaxed) {
        if sh.paused.load(Relaxed) {
            mb.clear();
            tracker.clear();
            pl.reset_history();
            burst = None;
            rested = true;
            std::thread::sleep(Duration::from_millis(40));
            continue;
        }
        // Card vẽ không kịp thì bỏ bớt khung (hộp thư chỉ giữ khung mới nhất) thay vì nộp tiếp:
        // mỗi khung chờ giữ vài MB, dồn lại thì RAM và độ trễ tăng mãi.
        let waiting = Instant::now();
        while pl.pending() >= MAX_PENDING && waiting.elapsed() < Duration::from_secs(5) && !sh.stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }

        if let Some((ms, size)) = pl.draw_ms().filter(|_| still.is_none() && shape.0 > 0) {
            let frame = [shape.0, shape.1];
            // Lần đo của cỡ cũ về muộn thì bỏ. Vừa nghỉ xong thì quãng nghỉ không tính là thời gian chạy.
            if size == fit.size(frame) {
                fit.measured(ms, every, if rested { 0.0 } else { fit_at.elapsed().as_secs_f32().min(2.0) }, frame);
            }
            fit_at = Instant::now();
        }

        // Đổi nguồn: ảnh tĩnh <-> camera.
        let g = sh.still_gen.load(Relaxed);
        if g != still_gen {
            still_gen = g;
            still_ready = false;
            tracker.clear();
            history.clear();
            (seg_at, matte_at, have_seg, tone_to, burst) = (None, None, false, None, None);
            ballots.clear();
            pl.reset_history();
            pl.set_matte(None);
            still = sh.still.lock().unwrap().clone().map(|f| Arc::new(Scene { frame: f, faces: Vec::new() }));
            sh.results.lock().unwrap().clear();
            if let Some(s) = &still {
                sh.slow.lock().unwrap().live = Some(LiveJob { frame: s.frame.clone(), still: true, mask: true, matte: true, detect: true, style: Vec::new(), probe: false });
                sh.slow_cv.notify_one();
            }
            drawn = 0;
        }

        // Kết quả từ luồng chậm.
        let mut turn = None;
        for r in std::mem::take(&mut *sh.results.lock().unwrap()) {
            let current = match &still {
                Some(s) => r.still && Arc::ptr_eq(&s.frame, &r.frame),
                None => !r.still && (r.frame.width, r.frame.height, r.frame.turns) == shape,
            };
            if !current {
                continue; // kết quả của nguồn hình trước đó
            }
            let at = history.iter().find(|h| h.0 == r.frame.seq).map(|h| &h.1);
            if let Some(m) = &r.mask {
                pl.set_seg(m);
                have_seg = true;
                seg_at = at.cloned();
            }
            if let Some(m) = &r.matte {
                pl.set_matte(Some(m));
                matte_at = at.cloned();
            }
            for (id, sum, n) in &r.style {
                if let Some(b) = ballots.iter_mut().find(|b| b.id == *id) {
                    b.sum += sum;
                    b.n += n;
                }
            }
            if let Some(k) = r.probe.filter(|_| r.frame.turns == shape.2) {
                turn = turn.or(upright.answer(k));
            }
            if let Some(rois) = &r.rois {
                match &mut still {
                    Some(s) => {
                        *s = Arc::new(Scene { frame: r.frame.clone(), faces: tracker.still(&r.frame, rois)? });
                        ballots = s.faces.iter().map(|f| Ballot { id: f.id, sum: 0.0, n: 0, asked: started, now: 0.5 }).collect();
                        let style: Vec<_> = s.faces.iter().map(|f| (f.id, roi_from_pts(&f.pts), 0)).collect();
                        still_ready = style.is_empty();
                        if !still_ready {
                            sh.slow.lock().unwrap().live = Some(LiveJob { frame: s.frame.clone(), still: true, mask: false, matte: false, detect: false, style, probe: false });
                            sh.slow_cv.notify_one();
                        }
                        let t = Tone::analyze(&s.frame, &s.faces);
                        (tone, tone_to) = (t, Some(t));
                    }
                    None => tracker.add_detections(&r.frame, rois)?,
                }
            } else if still.is_some() && !r.style.is_empty() {
                still_ready = true;
            }
        }

        let version = sh.version.load(Relaxed);
        let (scene, arrived) = match &still {
            Some(s) => {
                if version == drawn {
                    rested = true;
                    mb.take(Duration::from_millis(15));
                    continue;
                }
                (s.clone(), Instant::now())
            }
            None => {
                let Some(f) = mb.take(Duration::from_millis(50)) else {
                    rested |= last_frame.elapsed() > Duration::from_millis(500);
                    // Camera dừng giữa loạt chụp: dùng những khung đã có.
                    if let Some(b) = burst.take_if(|b| b.since.elapsed() > Duration::from_millis(400)) {
                        sh.slow.lock().unwrap().shots.push_back(b.finish());
                        sh.slow_cv.notify_one();
                    }
                    continue;
                };
                let now = (f.width, f.height, f.turns);
                if shape != now {
                    // Đổi độ phân giải hoặc vừa xoay hình: toạ độ cũ không còn đúng.
                    shape = now;
                    tracker.clear();
                    history.clear();
                    (seg_at, matte_at, have_seg, burst) = (None, None, false, None);
                    pl.set_matte(None);
                    pl.reset_history();
                    upright.restart();
                    last_det = long_ago;
                }
                // Tính cả những khung đã bỏ qua: đây là nhịp của camera, không phải nhịp vẽ được.
                let (n, gap) = (f.seq.saturating_sub(beat.0), f.arrived.saturating_duration_since(beat.1).as_secs_f32() * 1e3);
                if (1..=120).contains(&n) && gap / (n as f32) < 250.0 {
                    every = lerp(every, gap / n as f32, 0.05);
                }
                beat = (f.seq, f.arrived);
                let t = Instant::now();
                let faces = tracker.update(&f)?;
                stats.ai_ms = lerp(stats.ai_ms, t.elapsed().as_secs_f32() * 1e3, 0.1);
                let a = f.arrived;
                (Arc::new(Scene { frame: f, faces }), a)
            }
        };
        let now = Instant::now();
        let s = sh.settings.lock().unwrap().clone();
        let f = &scene.frame;
        if ar.stale(sh, &s.ar) {
            ar = Arc::new(ArSet::load(sh, &s.ar, comp, &pl));
        }
        if mirror.replace(s.mirror) != Some(s.mirror) {
            pl.reset_history();
        }
        let dt = if still.is_some() { 9.0 } else { last_frame.elapsed().as_secs_f32() };

        // Kiểu làm đẹp từng người.
        ballots.retain(|b| scene.faces.iter().any(|f| f.id == b.id));
        for x in &scene.faces {
            if !ballots.iter().any(|b| b.id == x.id) {
                ballots.push(Ballot { id: x.id, sum: 0.0, n: 0, asked: long_ago, now: 0.5 });
            }
        }
        let k = 1.0 - (-dt / 0.35).exp();
        ballots.iter_mut().for_each(|b| b.now += (b.target() - b.now) * k);

        // Ánh sáng môi trường: đo 5 lần/giây, áp dụng từ từ trong khoảng 1 giây.
        if still.is_none() {
            if last_tone.elapsed() >= Duration::from_millis(200) {
                last_tone = now;
                let t = Tone::analyze(f, &scene.faces);
                if tone_to.is_none() {
                    tone = t;
                }
                tone_to = Some(t);
            }
            if let Some(t) = &tone_to {
                tone.ease(t, 1.0 - (-dt / 0.7).exp());
            }
        }

        // Giao việc cho luồng chậm khi nó rảnh.
        let (want_mask, want_matte, want_bg) = needs_mask(&s, ar.solid);
        if still.is_none() {
            let pos = positions(&scene.faces);
            // Đang cử động hoặc đang tách nền thì cập nhật mặt nạ dày hơn; đứng yên thì tiết kiệm CPU.
            let moved = |at: &Option<FacePos>| match (at, pos.first()) {
                (Some(old), Some(p)) => old.iter().find(|o| o.0 == p.0).is_none_or(|o| (o.1[0] - p.1[0]).hypot(o.1[1] - p.1[1]) > 0.04 * p.2),
                _ => true,
            };
            let every = |t: Instant, ms: u64| t.elapsed() >= Duration::from_millis(ms);
            let mask_due = want_mask && every(last_seg, if !want_matte && moved(&seg_at) { 60 } else if moved(&seg_at) { 120 } else { 260 });
            let matte_due = want_matte && every(last_matte, if want_bg { 30 } else if moved(&matte_at) { 60 } else { 150 });
            let det_due = every(last_det, if tracker.count() == 0 { 120 } else if upright.sure { 700 } else { 300 });
            let style: Vec<_> = if s.style.uses_ai() {
                scene
                    .faces
                    .iter()
                    .filter_map(|x| {
                        let b = ballots.iter().find(|b| b.id == x.id)?;
                        let due = every(b.asked, if b.n < 4 { 250 } else if b.n < 10 { 4000 } else { return None });
                        // Mặt nghiêng dễ nhận sai: đợi nhìn thẳng (trừ lần đầu).
                        (due && x.fade > 0.5 && (b.n == 0 || yaw_amount(&x.pts) < 0.4)).then(|| (x.id, roi_from_pts(&x.pts), b.n))
                    })
                    .take(1)
                    .collect()
            } else {
                Vec::new()
            };
            if (mask_due || matte_due || det_due || !style.is_empty()) && !sh.slow_busy.swap(true, Relaxed) {
                for (due, t) in [(mask_due, &mut last_seg), (matte_due, &mut last_matte), (det_due, &mut last_det)] {
                    if due {
                        *t = now;
                    }
                }
                for (id, ..) in &style {
                    ballots.iter_mut().filter(|b| b.id == *id).for_each(|b| b.asked = now);
                }
                let probe = det_due && upright.due(tracker.count() > 0, now);
                sh.slow.lock().unwrap().live = Some(LiveJob { frame: f.clone(), still: false, mask: mask_due, matte: matte_due, detect: det_due, style, probe });
                sh.slow_cv.notify_one();
            }
            if history.back().is_some_and(|b| b.0 >= f.seq) {
                history.clear(); // camera vừa mở lại, số thứ tự đếm từ đầu
            }
            history.push_back((f.seq, pos));
            if history.len() > 40 {
                history.pop_front();
            }
        }
        if let Some(k) = turn {
            ev.on_turn(k);
        }

        let (w, h) = (f.width as f32, f.height as f32);
        let mx = |x: f32| if s.mirror { 1.0 - x / w } else { x / w };
        let motion = |at: &Option<FacePos>| -> Vec<SegMotion> {
            let (Some(then), Some((_, now))) = (at, history.back()) else { return Vec::new() };
            now.iter()
                .filter_map(|n| {
                    let o = then.iter().find(|o| o.0 == n.0)?;
                    Some(SegMotion { now: [mx(n.1[0]), n.1[1] / h], then: [mx(o.1[0]), o.1[1] / h], scale: (o.2 / n.2).clamp(0.7, 1.4), radius: n.2 / h * 0.9, fade: 1.0 })
                })
                .collect()
        };
        let seed = (f.seq.wrapping_add(drawn) % 997) as f32 / 997.0;
        // Ảnh tĩnh lấy nét ngay; camera thì chuyển dần.
        if still.is_some() {
            focus.clear();
        }
        focus = ease_focus(&scene.faces, &focus, dt);
        let weights: Vec<f32> = focus.iter().map(|x| x.1).collect();
        let masc: Vec<(u32, f32)> = scene.faces.iter().map(|x| (x.id, ballots.iter().find(|b| b.id == x.id).map_or(0.5, |b| b.now))).collect();
        let masc_now: Vec<f32> = masc.iter().map(|m| m.1).collect();
        let native = [f.width, f.height];
        let size = if still.is_none() && sh.preview_auto.load(Relaxed) { fit.size(native) } else { native };
        let tex = draw(
            &mut pl,
            &View {
                f,
                size,
                faces: &scene.faces,
                focus: &weights,
                masc: &masc_now,
                tone: &tone,
                s: &s,
                ar: &ar,
                seg: have_seg && want_mask,
                motion: &motion(&seg_at),
                matte_motion: &motion(&matte_at),
                temporal: still.is_none(),
                seed,
                time: started.elapsed().as_secs_f32(),
            },
        );
        drawn = version;
        *sh.scene.lock().unwrap() = Some(scene.clone());

        // Ảnh tĩnh: đợi phân tích khuôn mặt xong rồi mới chụp.
        let ready = still.is_none() || still_ready;
        if let Some((ticket, layout)) = ready.then(|| sh.capture.lock().unwrap().take()).flatten() {
            if let Some(b) = burst.take() {
                sh.slow.lock().unwrap().shots.push_back(b.finish());
            }
            burst = Some(Burst { ticket, layout, settings: Settings { compare: false, ..s.clone() }, focus: focus.clone(), masc, tone, scenes: Vec::new(), since: now });
        }
        if let Some(b) = &mut burst {
            b.scenes.push((if still.is_some() { 1.0 } else { shot_score(&scene) }, scene.clone()));
            // Có người vừa vào khung giữa loạt chụp: dùng thông tin mới nhất.
            b.focus = focus.clone();
            if still.is_some() || b.scenes.len() >= BURST || b.since.elapsed() > Duration::from_millis(260) {
                sh.slow.lock().unwrap().shots.push_back(burst.take().unwrap().finish());
                sh.slow_cv.notify_one();
            }
        }

        let dt = last_frame.elapsed().as_secs_f32().max(1e-4);
        last_frame = Instant::now();
        // Trung bình trên khoảng cách khung, không phải trên 1/dt: camera gửi dồn cục vẫn ra số đúng.
        // Vừa nghỉ xong thì đo lại từ đầu, lấy trung bình cộng cho tới khi đủ mẫu.
        if std::mem::take(&mut rested) {
            gaps = 0;
        } else {
            gaps += 1;
            gap_avg = lerp(gap_avg, dt, (1.0 / gaps as f32).max(0.04));
        }
        let mut heads = [[0.0; 4]; MAX_FACES];
        for (o, x) in heads.iter_mut().zip(&scene.faces) {
            let p = &x.pts;
            let c = |k: usize| (p[234][k] + p[454][k] + p[10][k] + p[152][k]) * 0.25;
            let a = roi_from_pts(p).angle.to_degrees();
            *o = [if s.mirror { w - c(0) } else { c(0) } / h, c(1) / h, face_width(p) / h, if s.mirror { -a } else { a }];
        }
        stats = Stats {
            fps: if gap_avg > 0.0 { 1.0 / gap_avg } else { 0.0 },
            latency_ms: lerp(stats.latency_ms, arrived.elapsed().as_secs_f32() * 1e3, 0.1),
            seg_ms: sh.seg_us.load(Relaxed) as f32 / 1e3,
            faces: scene.faces.len(),
            reduced: size != native,
            focused: if s.params.get(P::FOCUS) > 0.0 { focus.iter().filter(|x| x.1 > 0.5).count() } else { 0 },
            heads,
            tone,
            ..stats
        };
        ev.on_frame(tex, stats);
    }
    Ok(())
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::DEFS;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn upside_down_camera_is_noticed() {
        let t0 = Instant::now();
        // Hỏi theo nhịp thật trong `ms`, luôn trả lời `k`: (đề nghị xoay đầu tiên, số lần hỏi).
        let run = |k: Option<u8>, ms: u64| {
            let (mut u, mut asked) = (Upright::default(), 0);
            for i in 0..ms / 33 {
                if u.due(true, t0 + Duration::from_millis(i * 33)) {
                    asked += 1;
                    if let Some(t) = u.answer(k) {
                        return (Some(t), asked);
                    }
                }
            }
            (None, asked)
        };
        assert_eq!(run(Some(2), 1500), (Some(2), 3));
        assert_eq!(run(Some(1), 1500).0, None); // nằm ngang thoáng qua
        assert_eq!(run(Some(1), 3000).0, Some(1));
        assert_eq!(run(None, 5000).0, None);
        let (turn, asked) = run(Some(0), 20_000);
        assert!(turn.is_none() && asked <= 7, "đã đúng chiều thì hiếm khi hỏi lại: {asked}");
        // Không quay qua quay lại mãi.
        let mut u = Upright::default();
        let turns = (0..200).filter(|i| u.due(true, t0 + Duration::from_secs(*i)) && u.answer(Some(2)).is_some()).count();
        assert_eq!(turns, 4);
    }

    #[test]
    fn makeup_style_needs_evidence() {
        let b = |sum, n| Ballot { id: 1, sum, n, asked: Instant::now(), now: 0.5 }.target();
        assert_eq!(b(0.0, 0), 0.5);
        assert!(b(3.9, 4) > 0.95 && b(0.1, 4) < 0.05);
        assert!((b(2.0, 4) - 0.5).abs() < 0.01);
        assert_eq!((Style::Male.pick(0.0), Style::Female.pick(1.0), Style::NoMakeup.pick(0.8)), (1.0, 0.0, 0.8));
    }

    #[test]
    fn burst_picks_sharp_frame_with_open_eyes() {
        let mk = |seq: u64, blur: bool, open: f32| {
            let mut f = Frame { width: 320, height: 240, format: crate::frame::PixelFormat::Rgba, data: vec![128; 320 * 240 * 4], arrived: Instant::now(), seq, turns: 0 };
            if !blur {
                (0..320 * 240).for_each(|i| f.data[i * 4 + 1] = if (i % 320 / 3 + i / 320 / 3) % 2 == 0 { 90 } else { 170 });
            }
            let mut pts = Box::new([[160.0f32, 120.0]; N_PTS]);
            (pts[234], pts[454], pts[10], pts[152]) = ([110.0, 120.0], [210.0, 120.0], [160.0, 60.0], [160.0, 180.0]);
            for (o, i, up, lo) in [(33, 133, 159, 145), (263, 362, 386, 374)] {
                let x = if o == 33 { 130.0 } else { 190.0 };
                (pts[o], pts[i], pts[up], pts[lo]) = ([x - 10.0, 110.0], [x + 10.0, 110.0], [x, 110.0 - open * 10.0], [x, 110.0 + open * 10.0]);
            }
            Arc::new(Scene { frame: Arc::new(f), faces: vec![Face { id: 1, pts, z: Box::new([0.0; N_PTS]), fade: 1.0 }] })
        };
        let v = [mk(1, false, 0.02), mk(2, true, 0.3), mk(3, false, 0.3), mk(4, true, 0.02)];
        let b = Burst { ticket: 1, layout: &crate::compose::LAYOUTS[0], settings: Settings::default(), focus: vec![], masc: vec![], tone: Tone::default(), scenes: v.iter().map(|s| (shot_score(s), s.clone())).collect(), since: Instant::now() };
        let ShotSource::New { scenes, .. } = b.finish().source else { panic!() };
        assert_eq!(scenes[0].frame.seq, 3);
    }

    #[test]
    fn focus_follows_people() {
        assert_eq!(pick_focus(&[(1, 200.0)], &[]), [true]); // 1 người
        assert_eq!(pick_focus(&[(1, 200.0), (2, 160.0)], &[]), [true, true]); // 2 người đứng cạnh
        assert_eq!(pick_focus(&[(1, 200.0), (2, 60.0)], &[]), [true, false]); // người qua đường phía xa
        // Sát ngưỡng thì giữ trạng thái cũ.
        assert_eq!(pick_focus(&[(1, 200.0), (2, 96.0)], &[(1, 1.0), (2, 1.0)]), [true, true]);
        assert_eq!(pick_focus(&[(1, 200.0), (2, 96.0)], &[(1, 1.0), (2, 0.0)]), [true, false]);
        assert!(pick_focus(&[], &[]).is_empty());
    }

    #[test]
    fn ar_assets_render() {
        let c = Composer::load(&root().join("assets")).unwrap();
        let defs = load_ar(&root().join("assets"));
        assert!(!defs.is_empty());
        for p in defs.iter().flat_map(|d| d.parts.iter().map(move |p| (&d.id, p))) {
            let pm = c.raster(&format!("ar/{}", p.1.svg), 128).unwrap_or_else(|| panic!("{}: thiếu {}", p.0, p.1.svg));
            assert!(pm.data().iter().skip(3).step_by(4).any(|a| *a > 100), "{} trống", p.1.svg);
            assert!(p.1.width > 0.0);
        }
    }

    /// Quét mọi thanh trượt ở hai đầu, mọi bộ lọc, mọi nền, mọi đồ AR qua GPU thật:
    /// wgpu báo lỗi hợp lệ bằng panic nên test này bắt được sai sót ở mọi nhánh shader.
    #[test]
    fn every_gpu_branch() {
        let Ok(gpu) = Gpu::new() else { return eprintln!("bỏ qua: máy không có GPU") };
        let c = Composer::load(&root().join("assets")).unwrap();
        let mut pl = Pipeline::new(&gpu.device, &gpu.queue, 2);
        let (w, h) = (320u32, 180u32);
        let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, ((x * 7 + y * 13) % 256) as u8, 255]));
        let f = Frame::from_image(image::DynamicImage::ImageRgba8(img), 4000);
        let mut pts = Box::new([[0.0f32; 2]; N_PTS]);
        for (i, p) in pts.iter_mut().enumerate() {
            let (a, r) = (i as f32 * 2.4, 45.0 * (i as f32 / N_PTS as f32).sqrt());
            *p = [160.0 + r * a.cos(), 90.0 + r * a.sin()];
        }
        let faces = [Face { id: 1, pts, z: Box::new([0.0; N_PTS]), fade: 1.0 }];
        pl.set_seg(&(0..SEG * SEG * 4).map(|i| (i / 7 % 256) as u8).collect::<Vec<u8>>());
        let none = ArSet::default();
        let mut check = |s: &Settings, ar: &ArSet, faces: &[Face], what: &str| {
            let mv = [SegMotion { now: [0.5, 0.5], then: [0.45, 0.5], scale: 1.05, radius: 0.4, fade: 1.0 }];
            let tone = Tone { ev: 0.8, wb: [0.8, 1.0, 1.4], contrast: 0.2, denoise: 0.4, ..Tone::default() };
            let t = draw(&mut pl, &View { f: &f, size: [f.width, f.height], faces, focus: &[], masc: &[0.7], tone: &tone, s, ar, seg: true, motion: &mv, matte_motion: &mv, temporal: true, seed: 0.3, time: 1.0 });
            let o = pl.read_back(&t).unwrap();
            assert_eq!(o.dimensions(), (w, h));
            assert!(o.pixels().all(|p| p.0[3] == 255), "{what}: ảnh ra bị trong suốt");
            let mean = o.pixels().map(|p| p.0[0] as u64 + p.0[1] as u64 + p.0[2] as u64).sum::<u64>() / (w * h * 3) as u64;
            assert!((4..252).contains(&mean), "{what}: độ sáng trung bình {mean}");
        };
        for d in DEFS {
            for v in [d.min, 100.0] {
                let mut s = Settings { params: Params::neutral(), ..Default::default() };
                s.params.set(d.key, v);
                check(&s, &none, &faces, d.key);
            }
        }
        let mut all = Params::neutral();
        DEFS.iter().for_each(|d| assert!(all.set(d.key, 100.0)));
        for l in filters::LOOKS {
            check(&Settings { filter: l.id.into(), filter_strength: 1.0, ..Default::default() }, &none, &faces, l.id);
        }
        for b in 0..crate::params::BG_COLORS.len() {
            check(&Settings { params: all.clone(), background: b, mirror: b % 2 == 0, lip: b, ..Default::default() }, &none, &faces, "nền");
        }
        for (bw, bh) in [(500, 200), (90, 300), (1, 1)] {
            let img = image::RgbaImage::from_fn(bw, bh, |x, y| image::Rgba([(x % 256) as u8, 120, (y % 256) as u8, 255]));
            let b = Some(Arc::new(gpu.backdrop(format!("{bw}"), img)));
            check(&Settings { backdrop: b.clone(), ..Default::default() }, &none, &faces, "ảnh nền");
            check(&Settings { params: all.clone(), backdrop: b, ..Default::default() }, &none, &faces, "ảnh nền mờ");
        }
        for (style, name) in Style::ALL {
            check(&Settings { params: all.clone(), style, ..Default::default() }, &none, &faces, name);
        }
        check(&Settings::default(), &none, &[], "không có mặt");
        check(&Settings { compare: true, ..Default::default() }, &none, &faces, "so sánh");
        let mut p2 = Pipeline::new(&gpu.device, &gpu.queue, 1);
        for d in load_ar(&root().join("assets")) {
            let set = load_ar_set(&d.id, Some(&d), &c, &p2);
            assert!(Ar3d::has(&d.id) != !set.parts.is_empty(), "{}: phải có đúng một bản 2D hoặc 3D", d.id);
            let s = Settings { ar: d.id.clone(), ..Default::default() };
            draw(&mut p2, &View { f: &f, size: [f.width, f.height], faces: &faces, focus: &[1.0], masc: &[0.0], tone: &Tone::default(), s: &s, ar: &set, seg: false, motion: &[], matte_motion: &[], temporal: false, seed: 0.1, time: 0.5 });
        }
        // Phụ kiện trong thư viện hiệu ứng đi qua đúng đường vẽ như khi tải về.
        for e in std::fs::read_dir(root().join("library/ar")).into_iter().flatten().flatten() {
            let dir = e.path();
            let i = crate::effects::author(&dir, crate::effects::Kind::Ar).unwrap();
            let crate::effects::Effect::Ar(d) = i.build(&dir).unwrap() else { unreachable!() };
            let mut set = load_ar_set(&d.id, Some(&d), &c, &p2);
            set.model = d.load_model().unwrap_or_else(|e| panic!("{}: {e:#}", d.id)).map(Arc::new);
            set.solid = set.model.is_some();
            assert!(set.solid != !set.parts.is_empty(), "{}", d.id);
            let s = Settings { ar: d.id.clone(), ..Default::default() };
            draw(&mut p2, &View { f: &f, size: [f.width, f.height], faces: &faces, focus: &[1.0], masc: &[0.0], tone: &Tone::default(), s: &s, ar: &set, seg: false, motion: &[], matte_motion: &[], temporal: false, seed: 0.1, time: 0.5 });
        }
    }

    /// Hình xem trước vẽ ở nửa cỡ phải giống hình đủ cỡ thu nhỏ lại, với từng thanh trượt và từng món AR.
    #[test]
    fn smaller_preview_looks_the_same() {
        let Ok(gpu) = Gpu::new() else { return eprintln!("bỏ qua: máy không có GPU") };
        let c = Composer::load(&root().join("assets")).unwrap();
        let (w, h) = (1280u32, 720u32);
        let wave = |v: f32| (127.0 + 70.0 * v.sin()) as u8;
        let img = image::RgbaImage::from_fn(w, h, |x, y| {
            let (x, y) = (x as f32, y as f32);
            image::Rgba([wave(x / 37.0 + y / 90.0).max(110), wave(y / 29.0), wave((x + y) / 53.0), 255])
        });
        let f = Frame::from_image(image::DynamicImage::ImageRgba8(img), 4000);
        let mut pts = Box::new([[0.0f32; 2]; N_PTS]);
        for (i, p) in pts.iter_mut().enumerate() {
            let (a, r) = (i as f32 * 2.4, 180.0 * (i as f32 / N_PTS as f32).sqrt());
            *p = [640.0 + r * a.cos(), 360.0 + r * a.sin()];
        }
        let faces = [Face { id: 1, pts, z: Box::new([0.0; N_PTS]), fade: 1.0 }];
        let seg: Vec<u8> = (0..SEG * SEG).flat_map(|i| { let (x, y) = ((i % SEG) as i32 - SEG as i32 / 2, (i / SEG) as i32 - SEG as i32 / 2); [if x * x + y * y < (SEG * SEG / 9) as i32 { 255u8 } else { 0 }; 4] }).collect();
        // Mỗi cỡ một ống vẽ riêng, như lúc chạy thật sau khi đổi cỡ.
        let shoot = |s: &Settings, ar: &ArSet, size: [u32; 2]| {
            let mut pl = Pipeline::new(&gpu.device, &gpu.queue, 1);
            pl.set_seg(&seg);
            let t = draw(&mut pl, &View { f: &f, size, faces: &faces, focus: &[1.0], masc: &[0.5], tone: &Tone::default(), s, ar, seg: true, motion: &[], matte_motion: &[], temporal: false, seed: 0.3, time: 1.0 });
            let o = pl.read_back(&t).unwrap();
            assert_eq!(o.dimensions(), (size[0], size[1]));
            image::imageops::resize(&o, 320, 180, image::imageops::FilterType::Triangle)
        };
        let gap = |a: &image::RgbaImage, b: &image::RgbaImage| a.as_raw().iter().zip(b.as_raw()).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / a.as_raw().len() as f32;
        let mut bad = Vec::new();
        let mut check = |s: &Settings, ar: &ArSet, what: &str| {
            let d = gap(&shoot(s, ar, [w, h]), &shoot(s, ar, [w / 2, h / 2]));
            println!("{what}: {d:.2}");
            if d > 2.0 {
                bad.push(format!("{what} {d:.2}"));
            }
        };
        let none = ArSet::default();
        for d in DEFS {
            let mut s = Settings { params: Params::neutral(), ..Default::default() };
            s.params.set(d.key, 100.0);
            check(&s, &none, d.key);
        }
        let p = Pipeline::new(&gpu.device, &gpu.queue, 1);
        for d in load_ar(&root().join("assets")) {
            let set = load_ar_set(&d.id, Some(&d), &c, &p);
            check(&Settings { params: Params::neutral(), ar: d.id.clone(), ..Default::default() }, &set, &d.id);
        }
        assert!(bad.is_empty(), "khác hình đủ cỡ: {bad:?}");
    }
}
