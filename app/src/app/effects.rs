//! Thư viện hiệu ứng: xem, tải, dùng và xoá bộ lọc, AR, dáng lấy từ GitHub (phần mạng và tệp ở `pb_engine::effects`).
use super::*;
use pb_engine::effects::{self, Catalog, Effect, Item, Kind, Source};
use std::collections::HashSet;
use std::time::SystemTime;

const FIRST: Duration = Duration::from_secs(9);
const RETRY: Duration = Duration::from_secs(3 * 3600);
/// Tự hỏi danh sách mới mỗi ngày một lần; mở thư viện thì hỏi lại nếu đã quá `STALE`.
const EVERY: Duration = Duration::from_secs(20 * 3600);
const STALE: Duration = Duration::from_secs(300);
/// Cạnh hình xem trước bộ lọc trong thư viện.
const N: usize = 200;

/// Mọi thứ đã tải, dựng sẵn ở luồng khác.
#[derive(Default)]
pub struct Loaded {
    items: Vec<Item>,
    looks: Vec<&'static filters::Look>,
    pub ar: Vec<ArDef>,
    pub ar_thumbs: Vec<Pixels>,
    pub poses: Vec<Pose>,
}

impl Loaded {
    pub fn split(self) -> (Vec<Item>, Vec<Pose>, Vec<ArDef>, Vec<Pixels>) {
        (self.items, self.poses, self.ar, self.ar_thumbs)
    }
}

#[derive(Default)]
pub struct Effects {
    catalog: Catalog,
    have: Vec<Item>,
    open: Option<Kind>,
    /// Các mục đang hiện, cùng thứ tự với `rows`.
    shown: Vec<Item>,
    rows: Rc<VecModel<EffectInfo>>,
    thumbs: HashMap<String, Image>,
    busy: HashSet<String>,
    /// Mới thấy lần đầu trong lượt mở này.
    fresh: HashSet<String>,
    fetching: bool,
    fetched: Option<Instant>,
    error: Option<anyhow::Error>,
    due: Option<Instant>,
}

pub fn root() -> PathBuf {
    crate::store::updates_dir().with_file_name("library")
}
fn source() -> Source {
    #[cfg(feature = "selftest")]
    if let (Ok(url), Ok(key)) = (std::env::var("PB_LIBRARY_URL"), std::env::var("PB_UPDATE_KEY")) {
        return Source { url, key, local: true };
    }
    Source { url: effects::URL.into(), key: pb_engine::update::KEY.into(), local: false }
}

/// Hình SVG hoặc WebP -> điểm ảnh nhân sẵn alpha, cắt viền trống.
fn decode(bytes: &[u8], name: &str, c: &Composer) -> Option<Pixels> {
    if name.ends_with(".svg") {
        return c.raster_svg(bytes, 256).map(|p| trimmed(p.data(), p.width() as usize, p.height() as usize));
    }
    let mut i = image::load_from_memory(bytes).ok()?.into_rgba8();
    i.pixels_mut().for_each(|p| { let a = p.0[3] as u32; (0..3).for_each(|k| p.0[k] = (p.0[k] as u32 * a / 255) as u8) });
    Some(trimmed(&i, i.width() as usize, i.height() as usize))
}
pub fn load(c: &Composer) -> Loaded {
    let root = root();
    let mut l = Loaded::default();
    for (i, e) in effects::installed(&root) {
        match e {
            Effect::Filter(f) => l.looks.push(f),
            Effect::Pose(p) => l.poses.push(*p),
            Effect::Ar(d) => {
                let t = i.thumb().and_then(|f| decode(&std::fs::read(i.home(&root).join(&f.name)).ok()?, &f.name, c));
                l.ar_thumbs.push(t.unwrap_or_else(|| Pixels::new(1, 1)));
                l.ar.push(*d);
            }
        }
        l.items.push(i);
    }
    filters::set_extra(l.looks.clone());
    l
}
/// Chạy một việc đổi thư mục hiệu ứng rồi nạp lại. Từng việc một, để kết quả nạp sau luôn là đầy đủ nhất.
fn change(name: &str, work: impl FnOnce() -> Result<()> + Send + 'static, c: Arc<Composer>, then: impl FnOnce(&mut App, Result<()>) + Send + 'static) {
    static TURN: Mutex<()> = Mutex::new(());
    spawn(name, move || {
        let r = work();
        let _turn = TURN.lock().unwrap();
        let l = r.is_ok().then(|| load(&c));
        on_ui(move |a| {
            if let Some(l) = l {
                a.apply_effects(l);
            }
            then(a, r);
        });
    });
}

fn kind_of(k: EffectKind) -> Kind {
    match k {
        EffectKind::Filters => Kind::Filters,
        EffectKind::Ar => Kind::Ar,
        EffectKind::Poses => Kind::Poses,
    }
}
fn weight(n: u64) -> String {
    if n >= 1 << 20 {
        let s = format!("{:.1} MB", n as f64 / 1048576.0);
        if lang::english() { s } else { s.replace('.', ",") }
    } else {
        format!("{} KB", n.div_ceil(1024))
    }
}
/// Có tác giả thì ghi tên thay cho dung lượng, để tên dài vẫn đủ chỗ.
fn detail(i: &Item) -> String {
    let what = match i.kind {
        Kind::Filters => i.spec.get("cat").and_then(|c| filters::CATEGORIES.iter().find(|k| Some(k.0) == c.as_str())).map(|k| tr(k.1).to_owned()).unwrap_or_default(),
        Kind::Ar => if i.solid() { "3D" } else { tr("Hình phẳng") }.to_owned(),
        Kind::Poses => if i.people() == 1 { tr("1 người").to_owned() } else { trf("{} người", &[&i.people()]) },
    };
    match i.by() {
        "" if i.kind == Kind::Filters => what,
        "" => format!("{what} · {}", weight(i.size())),
        by => format!("{what} · {}", trf("bởi {}", &[&by])),
    }
}

pub fn wire(e: &crate::Effects) {
    e.on_open(|k| with_app(|a| a.open_effects(kind_of(k))));
    e.on_close(|| with_app(|a| a.close_effects()));
    e.on_retry(|| with_app(|a| a.fetch_effects(true)));
    e.on_download(|id| with_app(|a| a.download_effect(&id)));
    e.on_remove(|id| with_app(|a| a.remove_effect(&id)));
    e.on_use(|id| with_app(|a| a.use_effect(&id)));
}

impl Effects {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

impl App {
    fn effects_ui(&self, f: impl FnOnce(crate::Effects)) {
        if let Some(ui) = self.ui.upgrade() {
            f(ui.global::<crate::Effects>())
        }
    }
    pub fn init_effects(&mut self, items: Vec<Item>) {
        self.effects.have = items;
        self.effects.catalog = effects::saved(&root(), &source().key).unwrap_or_default();
        self.effects.due = Some(Instant::now() + FIRST);
        #[cfg(feature = "selftest")]
        if std::env::var_os("PB_LIBRARY_URL").is_none() {
            self.effects.due = None;
        }
        self.effects_ui(|e| e.set_items(self.effects.rows.clone().into()));
        self.show_effect_dots();
    }
    /// Đổi danh sách hiệu ứng đang dùng được: vừa tải thêm, cập nhật hoặc xoá.
    fn apply_effects(&mut self, l: Loaded) {
        let base = |i: usize| self.ar_defs[i].built_in();
        let old: Vec<Image> = self.ar_images.drain(..).collect();
        let (mut defs, mut images) = (l.ar, l.ar_thumbs.into_iter().map(Image::from_rgba8_premultiplied).collect::<Vec<_>>());
        images.extend(old.into_iter().enumerate().filter(|(i, _)| base(*i)).map(|(_, p)| p));
        defs.extend(self.ar_defs.iter().filter(|d| d.built_in()).cloned());
        (self.ar_defs, self.ar_images) = (defs, images);
        self.engine.set_ar(self.ar_defs.clone());
        self.show_ar_items();

        let poses: Vec<Pose> = l.poses.into_iter().chain(self.coach.all.drain(..).filter(|p| p.dir.is_none())).collect();
        let now = self.coach.current.clone();
        self.coach.all = poses;
        self.coach.thumbs.clear();
        self.regroup(&self.stats.heads[..self.stats.faces.min(self.stats.heads.len())].to_vec());
        self.pick_pose(&now);

        self.effects.have = l.items;
        self.refresh_filters();
        self.make_filter_thumbs(self.thumbs_at.is_none());
        // Món đang dùng vừa bị xoá thì về "Không"; vừa được sửa thì vẽ lại.
        let s = self.engine.settings();
        let (no_filter, no_ar) = (filters::find(&s.filter).id != s.filter, s.ar != "none" && !self.ar_defs.iter().any(|d| d.id == s.ar));
        self.set(|s| {
            if no_filter { s.filter = "none".into() }
            if no_ar { s.ar = "none".into() }
        });
        let s = self.engine.settings();
        self.booth(|b| {
            b.set_filter_id(s.filter.as_str().into());
            b.set_ar_id(s.ar.as_str().into());
        });
        self.show_effect_states();
    }

    // -------------------------------------------------------------- danh sách

    /// Theo nhịp 0,5 giây.
    pub fn watch_effects(&mut self) {
        if self.effects.due.is_some_and(|t| t <= Instant::now()) {
            self.effects.due = Some(Instant::now() + RETRY);
            let age = std::fs::metadata(root().join("library.json")).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
            if self.store.update_auto && age.is_none_or(|a| a >= EVERY) {
                self.fetch_effects(false);
            }
        }
    }
    fn fetch_effects(&mut self, by_hand: bool) {
        if std::mem::replace(&mut self.effects.fetching, true) {
            return;
        }
        if by_hand {
            self.effects.error = None;
        }
        self.show_effect_status();
        spawn("effects-list", move || {
            let r = source().catalog();
            on_ui(move |a| {
                a.effects.fetching = false;
                match r {
                    Ok((bytes, c)) => {
                        a.effects.fetched = Some(Instant::now());
                        a.effects.error = None;
                        // Máy chủ trung gian có thể còn trả bản cũ: giữ danh sách mới hơn.
                        if c.rev >= a.effects.catalog.rev {
                            if let Err(e) = effects::save(&root(), &bytes, &c) {
                                eprintln!("library.json: {e:#}");
                            }
                            a.effects.catalog = c;
                        }
                        match a.effects.open {
                            Some(k) => a.open_effects(k),
                            None => a.show_effect_dots(),
                        }
                    }
                    Err(e) => a.effects.error = Some(e),
                }
                a.show_effect_status();
            });
        });
    }
    /// Mục đang có trong app: có sẵn từ đầu thì không hiện trong thư viện.
    fn effect_built_in(&self, i: &Item) -> bool {
        match i.kind {
            Kind::Filters => filters::LOOKS.iter().any(|l| l.id == i.id),
            Kind::Ar => self.ar_defs.iter().any(|d| d.built_in() && d.id == i.id),
            Kind::Poses => self.coach.all.iter().any(|p| p.dir.is_none() && p.id == i.id),
        }
    }
    fn had(&self, i: &Item) -> Option<&Item> {
        self.effects.have.iter().find(|h| h.kind == i.kind && h.id == i.id)
    }
    /// Mục chưa từng hiện ra trước mắt người dùng.
    fn unseen(&self, i: &Item) -> bool {
        i.supported() && !self.store.effects_seen.contains(&i.key()) && self.had(i).is_none() && !self.effect_built_in(i)
    }
    fn show_effect_dots(&self) {
        let any = |k: Kind| self.effects.catalog.items.iter().any(|i| i.kind == k && self.unseen(i));
        self.effects_ui(|e| {
            e.set_new_filters(any(Kind::Filters));
            e.set_new_ar(any(Kind::Ar));
            e.set_new_poses(any(Kind::Poses));
        });
    }
    fn show_effect_status(&self) {
        let x = &self.effects;
        self.effects_ui(|e| {
            e.set_loading(x.fetching && x.shown.is_empty() && x.catalog.items.is_empty());
            e.set_error(x.error.as_ref().map(lang::error).unwrap_or_default().into());
        });
    }

    fn open_effects(&mut self, kind: Kind) {
        let new: Vec<String> = self.effects.catalog.items.iter().filter(|i| i.kind == kind && self.unseen(i)).map(Item::key).collect();
        if !new.is_empty() {
            self.effects.fresh.extend(new.iter().cloned());
            self.store.effects_seen.extend(new);
            self.dirty = true;
        }
        // Trong thư viện, cộng với những món đã tải mà thư viện không còn.
        let mut v: Vec<Item> = self.effects.catalog.items.iter().filter(|i| i.kind == kind && !self.effect_built_in(i)).cloned().collect();
        v.extend(self.effects.have.iter().filter(|h| h.kind == kind && !v.iter().any(|i| i.id == h.id)).cloned().collect::<Vec<_>>());
        let same = self.effects.open == Some(kind) && v == self.effects.shown;
        self.effects.open = Some(kind);
        self.effects.shown = v;
        if same {
            self.show_effect_states();
        } else {
            self.effects.rows.set_vec(self.effects.shown.iter().map(|i| self.effect_row(i)).collect::<Vec<_>>());
        }
        self.effects_ui(|e| {
            e.set_kind([EffectKind::Filters, EffectKind::Ar, EffectKind::Poses][kind as usize]);
            e.set_is_open(true);
        });
        self.show_effect_dots();
        self.load_effect_thumbs(kind);
        if !self.effects.fetching && self.effects.fetched.is_none_or(|t| t.elapsed() > STALE) && self.effects.error.is_none() {
            self.fetch_effects(false);
        }
        self.show_effect_status();
    }
    pub fn close_effects(&mut self) {
        let x = &mut self.effects;
        (x.open, x.error) = (None, None);
        x.fresh.clear();
        x.shown.clear();
        x.thumbs.clear(); // đã cất trên đĩa
        x.rows.set_vec(Vec::new());
        self.effects_ui(|e| e.set_is_open(false));
        self.show_effect_status();
    }
    fn effect_row(&self, i: &Item) -> EffectInfo {
        let state = if self.effects.busy.contains(&i.key()) {
            EffectState::Downloading
        } else {
            match self.had(i) {
                // Bản sửa cần app mới hơn thì cứ dùng bản đang có.
                Some(h) if h.hash != i.hash && i.supported() => EffectState::Outdated,
                Some(_) => EffectState::Installed,
                None if i.supported() => EffectState::Available,
                None => EffectState::Unsupported,
            }
        };
        EffectInfo { id: i.id.as_str().into(), name: i.label().into(), detail: detail(i).into(), thumb: self.effects.thumbs.get(&i.hash).cloned().unwrap_or_default(), state, fresh: state == EffectState::Available && self.effects.fresh.contains(&i.key()) }
    }
    /// Cập nhật từng dòng tại chỗ để danh sách không nhảy vị trí cuộn.
    fn show_effect_states(&self) {
        for (n, i) in self.effects.shown.iter().enumerate() {
            let r = self.effect_row(i);
            if self.effects.rows.row_data(n).is_some_and(|o| o != r) {
                self.effects.rows.set_row_data(n, r);
            }
        }
    }
    fn effect_thumbs(&mut self, v: Vec<(String, Pixels)>) {
        if self.effects.open.is_some() {
            self.effects.thumbs.extend(v.into_iter().map(|(h, p)| (h, Image::from_rgba8_premultiplied(p))));
            self.show_effect_states();
        }
    }
    fn load_effect_thumbs(&mut self, kind: Kind) {
        let todo: Vec<Item> = self.effects.shown.iter().filter(|i| !self.effects.thumbs.contains_key(&i.hash)).cloned().collect();
        if todo.is_empty() {
            return;
        }
        if kind == Kind::Filters {
            // Thử ngay trên mặt người đang đứng trước camera.
            let px = self.engine.sample_thumb(N).filter(|_| self.thumbs_at.is_some()).map_or_else(|| sample_scene(N), |p| p.0);
            return spawn("effects-looks", move || {
                let v = todo.iter().filter_map(|i| match i.build(Path::new("")) {
                    Ok(Effect::Filter(l)) => Some((i.hash.clone(), look_thumb(l, &px, N))),
                    _ => None,
                }).collect();
                on_ui(move |a| a.effect_thumbs(v));
            });
        }
        let queue = Arc::new(Mutex::new(todo.into_iter()));
        for _ in 0..4 {
            let (queue, c) = (queue.clone(), self.composer.clone());
            spawn("effects-thumb", move || {
                loop {
                    let Some(i) = queue.lock().unwrap().next() else { return };
                    let Some(f) = i.thumb() else { continue };
                    match source().thumb(&i, &root()) {
                        Ok(b) => if let Some(p) = decode(&b, &f.name, &c) { on_ui(move |a| a.effect_thumbs(vec![(i.hash, p)])) },
                        Err(e) => eprintln!("{}: {e:#}", i.key()),
                    }
                }
            });
        }
    }

    // -------------------------------------------------------------- tải, xoá, dùng

    fn effect(&self, id: &str) -> Option<Item> {
        self.effects.shown.iter().find(|i| i.id == id).cloned()
    }
    fn download_effect(&mut self, id: &str) {
        let Some(i) = self.effect(id).filter(|i| i.supported() && self.had(i).is_none_or(|h| h.hash != i.hash)) else { return };
        if !self.effects.busy.insert(i.key()) {
            return;
        }
        self.show_effect_states();
        let key = i.key();
        change("effects-get", move || source().install(&i, &root()), self.composer.clone(), move |a, r| {
            a.effects.busy.remove(&key);
            if let Err(e) = r {
                a.toast(&trf("Không tải được: {}", &[&lang::error(&e)]), true);
            }
            a.show_effect_states();
            a.show_effect_dots();
        });
    }
    fn remove_effect(&mut self, id: &str) {
        let Some(i) = self.effect(id).filter(|i| self.had(i).is_some()) else { return };
        if !self.effects.busy.insert(i.key()) {
            return;
        }
        let (key, kind, id) = (i.key(), i.kind, i.id);
        change("effects-remove", move || { effects::remove(&root(), kind, &id); Ok(()) }, self.composer.clone(), move |a, _| {
            a.effects.busy.remove(&key);
            // Món mà thư viện không còn thì xoá xong là biến khỏi danh sách.
            if a.effects.open == Some(kind) {
                a.open_effects(kind);
            }
        });
    }
    fn use_effect(&mut self, id: &str) {
        let Some(i) = self.effect(id).filter(|i| self.had(i).is_some()) else { return };
        self.close_effects();
        match i.kind {
            Kind::Filters => {
                self.set(|s| s.filter = i.id.clone());
                let cat = filters::find(&i.id).cat;
                self.booth(|b| {
                    b.set_filter_id(i.id.as_str().into());
                    if b.get_filter_category() != cat {
                        b.set_filter_category("all".into());
                    }
                });
                self.refresh_filters();
            }
            Kind::Ar => {
                self.set(|s| s.ar = i.id.clone());
                self.booth(|b| b.set_ar_id(i.id.as_str().into()));
            }
            Kind::Poses => {
                if !self.pick_pose(&i.id) {
                    // Dáng cho số người khác: vẫn cho xem ngay, lời nhắc sẽ gọi thêm người vào hình.
                    let Some(n) = self.coach.all.iter().position(|p| p.id == i.id) else { return };
                    self.coach.order.insert(0, n);
                    self.coach.at = 0;
                    self.load_pose_thumbs();
                    self.show_poses();
                }
                self.coach.on = true;
                self.store.pose = true;
                self.booth(|b| b.set_pose_on(true));
                self.show_pose();
            }
        }
        self.dirty = true;
    }
    #[cfg(feature = "selftest")]
    pub fn effects_text(&self) -> String {
        let x = &self.effects;
        let mut s = String::new();
        self.effects_ui(|e| {
            s = format!("mở {} {:?} tải {} lỗi '{}' chấm {}{}{} | có {:?}", e.get_is_open(), e.get_kind(), e.get_loading(), e.get_error(), e.get_new_filters() as u8, e.get_new_ar() as u8, e.get_new_poses() as u8, x.have.iter().map(|h| format!("{}.{}", h.key(), &h.hash[..4])).collect::<Vec<_>>());
            for r in e.get_items().iter() {
                s += &format!("\n    {} '{}' '{}' {:?} mới {} hình {}×{}", r.id, r.name, r.detail, r.state, r.fresh, r.thumb.size().width, r.thumb.size().height);
            }
        });
        s
    }
}
