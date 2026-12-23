//! Màn Cài đặt: ngôn ngữ, âm thanh, nơi lưu ảnh, thông tin phiên bản và máy.
use super::*;
use pb_engine::sound::{self, Sound};
use pb_engine::{library::size_text, sysinfo};

/// Dưới mức này thì cảnh báo sắp hết chỗ.
const LOW_SPACE: u64 = 2 << 30;
pub const LANGUAGES: [(&str, &str); 2] = [("vi", "Tiếng Việt"), ("en", "English")];

/// Thành phần bên thứ ba: tên, vai trò, giấy phép.
const CREDITS: &[(&str, &str, &str)] = &[
    ("Slint", "Giao diện", "Slint Royalty-free 2.0"),
    ("ONNX Runtime", "Chạy model AI", "MIT"),
    ("wgpu", "Xử lý ảnh trên card đồ hoạ", "MIT / Apache-2.0"),
    ("YuNet", "Tìm khuôn mặt", "MIT"),
    ("MediaPipe Face", "Điểm mốc khuôn mặt, tách tóc và da", "Apache-2.0"),
    ("MediaPipe Hands", "Nhận dấu tay OK", "Apache-2.0"),
    ("Longpipe", "Tách nền", "MIT"),
    ("GenderNet (ONNX Model Zoo)", "Kiểu làm đẹp tự động", "Apache-2.0"),
    ("Be Vietnam Pro, Yeseva One, Pacifico", "Phông chữ", "SIL OFL 1.1"),
];

#[derive(Default)]
pub struct Panel {
    /// Màn trước khi mở Cài đặt; None = đang không ở Cài đặt.
    from: Option<Screen>,
    /// Bộ chỉnh ảnh lúc mở: đổi mà đang ghép dở thì xử lý lại ảnh khi quay về.
    before: Option<Settings>,
    /// Ổ lưu ảnh: số byte trống, tổng số byte.
    pub space: Option<[u64; 2]>,
    checked: Option<Instant>,
    pub check: check::Checking,
}

/// Cấu hình máy, đọc một lần ở luồng khởi động.
pub struct Machine {
    windows: Option<String>,
    pub cpu: Option<String>,
    threads: usize,
    board: Option<String>,
    pub gpu: String,
    vram: Option<u64>,
    pub ram: Option<u64>,
    /// NPU app dùng được: có chip và có thư viện đi kèm.
    pub npu: Option<String>,
}
impl Machine {
    pub fn read(gpu: String, runtime: &Path) -> Self {
        let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
        Self { windows: sysinfo::windows(), cpu: sysinfo::cpu(), threads, board: sysinfo::board(), vram: sysinfo::vram_gb(&gpu), gpu, ram: sysinfo::ram_gb(), npu: sysinfo::npu().filter(|_| pb_engine::ai::npu_library(runtime).is_file()) }
    }
}

pub fn language_code(s: &Store) -> &'static str {
    LANGUAGES.iter().find(|l| l.0 == s.language).unwrap_or(&LANGUAGES[0]).0
}

pub fn wire(ui: &AppWindow) {
    let c = ui.global::<Config>();
    shortcuts::wire(&c);
    check::wire(&c);
    tuning::wire(&c);
    update::wire(&c);
    c.on_open_settings(|| with_app(|a| a.open_settings()));
    c.on_close_settings(|| with_app(|a| a.close_settings()));
    c.on_select_language(|i| with_app(|a| a.select_language(i.max(0) as usize)));
    c.on_reset_all(|| with_app(|a| a.reset_all()));
    c.on_toggle_sound(|| with_app(|a| {
        a.edit(|s| s.sound = !s.sound);
        if a.store.sound {
            sound::play(Sound::Tick);
        }
    }));
    c.on_pick_photo_dir(|| with_app(|a| a.pick_photo_dir()));
    c.on_reset_photo_dir(|| with_app(|a| a.set_photo_dir(PathBuf::new())));
    c.on_select_photo_format(|i| with_app(|a| a.edit(|s| s.photo_jpg = i == 1)));
    c.on_set_jpg_quality(|q| with_app(|a| a.edit(|s| s.jpg_quality = q.round().clamp(60.0, 100.0))));
    c.on_toggle_save_singles(|| with_app(|a| a.edit(|s| s.save_singles = !s.save_singles)));
    c.on_toggle_auto_save(|| with_app(|a| a.edit(|s| s.auto_save = !s.auto_save)));
    c.on_toggle_npu(|| with_app(|a| {
        a.edit(|s| s.npu = !s.npu);
        a.engine.set_npu(a.npu_on());
    }));
    c.on_toggle_preview_auto(|| with_app(|a| {
        a.edit(|s| s.preview_auto = !s.preview_auto);
        a.engine.set_preview_auto(a.store.preview_auto);
    }));
    c.on_copy_info(|| with_app(|a| {
        let text = a.facts().iter().fold(format!("Mây Booth {} ({})", env!("CARGO_PKG_VERSION"), build_date()), |t, f| t + &format!("\r\n{}: {}", f.0, f.1));
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
            Ok(()) => a.toast(tr("Đã sao chép thông tin"), false),
            Err(e) => a.toast(&trf("Không sao chép được: {}", &[&e]), true),
        }
    }));
    c.on_open_log_folder(|| with_app(|_| show_folder(&crate::store::data_dir())));
}

pub fn show_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
}

/// Thử tạo một tệp: quyền ghi trên Windows không đoán được qua thuộc tính.
fn writable(dir: &Path) -> bool {
    let p = dir.join(format!("maybooth-{}.tmp", std::process::id()));
    let ok = std::fs::OpenOptions::new().write(true).create_new(true).open(&p).is_ok();
    if ok {
        let _ = std::fs::remove_file(p);
    }
    ok
}

/// Ngày đóng gói do scripts/package.ps1 đặt; bản dựng khi phát triển thì lấy ngày của tệp exe.
fn build_date() -> String {
    option_env!("PB_BUILD_DATE").map(str::to_owned).unwrap_or_else(|| {
        let t = std::env::current_exe().and_then(|p| p.metadata()).and_then(|m| m.modified()).map(pb_engine::local_time_of).unwrap_or_default();
        format!("{:02}.{:02}.{}", t[2], t[1], t[0])
    })
}

impl App {
    pub fn config(&self, f: impl FnOnce(Config)) {
        if let Some(ui) = self.ui.upgrade() {
            f(ui.global::<Config>())
        }
    }
    /// Đổi một mục cài đặt rồi hiện lại ngay; tệp được ghi ở nhịp kế tiếp.
    fn edit(&mut self, f: impl FnOnce(&mut Store)) {
        f(&mut self.store);
        self.dirty = true;
        self.show_config();
    }
    pub fn out_dir(&self) -> PathBuf {
        #[cfg(feature = "selftest")]
        if let Some(d) = std::env::var_os("PB_OUT").filter(|_| self.store.photo_dir.is_empty()) {
            return d.into();
        }
        if self.store.photo_dir.is_empty() { pb_engine::pictures_dir().join("Photobooth") } else { PathBuf::from(&self.store.photo_dir) }
    }
    pub fn pick_photo_dir(&self) {
        let now = self.out_dir();
        spawn("pick-dir", move || {
            let mut d = rfd::FileDialog::new().set_title(tr("Chọn thư mục lưu ảnh"));
            if now.is_dir() {
                d = d.set_directory(&now);
            }
            let Some(dir) = d.pick_folder() else { return };
            let ok = writable(&dir);
            on_ui(move |a| if ok { a.set_photo_dir(dir) } else { a.toast(tr("Không ghi được vào thư mục này, hãy chọn thư mục khác"), true) });
        });
    }
    fn set_photo_dir(&mut self, dir: PathBuf) {
        let custom = !dir.as_os_str().is_empty();
        // Chọn đúng thư mục mặc định thì coi như chưa đổi.
        self.store.photo_dir.clear();
        if custom && dir != self.out_dir() {
            self.store.photo_dir = dir.to_string_lossy().into_owned();
        }
        self.panel.checked = None;
        self.edit(|_| ());
        self.toast(tr("Ảnh mới sẽ lưu vào thư mục này"), false);
    }

    fn open_settings(&mut self) {
        let mut now = Screen::Settings;
        self.booth(|b| now = b.get_screen());
        if self.shoot.is_some() || !matches!(now, Screen::Booth | Screen::Editor) {
            return;
        }
        self.panel = Panel { from: Some(now), before: Some(self.engine.settings()), ..Panel::default() };
        self.go(Screen::Settings);
        self.show_config();
        self.show_facts();
        self.show_check();
    }
    fn close_settings(&mut self) {
        self.cancel_check();
        let Some(back) = self.panel.from.take() else { return };
        let before = self.panel.before.take();
        self.go(back);
        if back == Screen::Editor && before.is_some_and(|b| b != self.engine.settings()) {
            self.redo_soon();
        }
    }
    /// Trang Camera và Hiệu năng cần hình trực tiếp; các trang khác thì cho máy nghỉ.
    pub fn settings_live(&self) -> bool {
        let mut live = false;
        self.config(|c| live = matches!(c.get_page(), SettingsPage::Camera | SettingsPage::Performance));
        self.panel.from.is_some() && live
    }
    /// Gọi theo nhịp 0,5 giây.
    pub fn watch_settings(&mut self) {
        if self.panel.from.is_none() || self.minimized {
            return;
        }
        self.apply_pause();
        if self.panel.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.panel.checked = Some(Instant::now());
            // Ổ mạng có thể trả lời chậm: hỏi ở luồng khác.
            let dir = self.out_dir();
            spawn("free-space", move || {
                let n = sysinfo::space(&dir);
                on_ui(move |a| {
                    a.panel.space = n;
                    a.show_config();
                    a.show_facts();
                    a.show_check();
                });
            });
        }
    }

    pub fn show_config(&self) {
        let s = &self.store;
        self.config(|c| {
            c.set_language(LANGUAGES.iter().position(|l| l.0 == language_code(s)).unwrap_or(0) as i32);
            c.set_sound_on(s.sound);
            c.set_photo_dir(self.out_dir().to_string_lossy().as_ref().into());
            c.set_photo_dir_custom(!s.photo_dir.is_empty());
            c.set_free_space(self.panel.space.map(|n| trf("Còn trống {}", &[&size_text(n[0])])).unwrap_or_default().into());
            c.set_free_space_low(self.panel.space.is_some_and(|n| n[0] < LOW_SPACE));
            c.set_photo_format(s.photo_jpg as i32);
            c.set_jpg_quality(s.jpg_quality);
            c.set_save_singles(s.save_singles);
            c.set_auto_save(s.auto_save);
            c.set_npu_available(self.machine.npu.is_some());
            c.set_npu_name(self.machine.npu.as_deref().unwrap_or_default().into());
            c.set_npu_on(self.npu_on());
            c.set_preview_auto(s.preview_auto);
        });
        self.show_tuning();
    }
    fn npu_on(&self) -> bool {
        self.store.npu && self.machine.npu.is_some()
    }
    pub fn npu_failed(&mut self, why: &str) {
        eprintln!("NPU: {why}");
        self.edit(|s| s.npu = false);
        self.toast(tr("Không dùng được NPU trên máy này. Ứng dụng tiếp tục chạy bằng CPU."), true);
    }
    pub fn init_settings(&mut self) {
        self.config(|c| {
            c.set_languages(strings(LANGUAGES.iter().map(|l| l.1.to_owned())));
            c.set_version(env!("CARGO_PKG_VERSION").into());
            c.set_build_date(build_date().into());
        });
        self.show_config();
        self.show_credits();
        self.show_shortcuts();
    }
    fn show_credits(&self) {
        let v: Vec<CreditInfo> = CREDITS.iter().map(|c| CreditInfo { name: c.0.into(), role: tr(c.1).into(), license: c.2.into() }).collect();
        self.config(|c| c.set_credits(ModelRc::new(VecModel::from(v))));
    }
    fn facts(&self) -> Vec<(&'static str, String)> {
        let unknown = || tr("Không rõ").to_owned();
        let mut camera = self.devices.iter().find(|d| d.link == self.camera_link).map(|d| d.name.clone()).unwrap_or_else(|| tr("Chưa có camera").into());
        self.booth(|b| {
            if let Some(m) = b.get_camera_modes().row_data(b.get_camera_mode_index().max(0) as usize).filter(|_| self.camera.is_some()) {
                camera += &format!(" ({m})");
            }
        });
        let m = &self.machine;
        let scale = self.ui.upgrade().map_or(1.0, |ui| ui.window().scale_factor());
        let screen = |[w, h, hz]: [u32; 3]| format!("{w}×{h}, {hz} Hz, {}", trf("phóng {}%", &[&(scale * 100.0).round()]));
        let dir = self.out_dir();
        let drive = dir.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        vec![
            (tr("Hệ điều hành"), m.windows.clone().unwrap_or_else(unknown)),
            (tr("Bộ xử lý"), m.cpu.as_ref().map(|c| format!("{c}, {}", trf("{} luồng", &[&m.threads]))).unwrap_or_else(unknown)),
            (tr("Card đồ hoạ"), m.vram.map_or(m.gpu.clone(), |g| format!("{}, {}", m.gpu, trf("{} GB bộ nhớ riêng", &[&g])))),
            (tr("Bộ nhớ (RAM)"), m.ram.map(|g| format!("{g} GB")).unwrap_or_else(unknown)),
            (tr("Bo mạch chủ"), m.board.clone().unwrap_or_else(unknown)),
            (tr("Màn hình"), sysinfo::screen().map(screen).unwrap_or_else(unknown)),
            (tr("Ổ lưu ảnh"), self.panel.space.map_or(drive.clone(), |n| format!("{drive} {}", trf("còn trống {} trên {}", &[&size_text(n[0]), &size_text(n[1])])))),
            (tr("Máy ảnh đang dùng"), camera),
        ]
    }
    fn show_facts(&self) {
        let v: Vec<FactInfo> = self.facts().into_iter().map(|f| FactInfo { label: f.0.into(), value: f.1.into() }).collect();
        self.config(|c| {
            if !c.get_facts().iter().eq(v.iter().cloned()) {
                c.set_facts(ModelRc::new(VecModel::from(v)));
            }
        });
    }

    fn select_language(&mut self, i: usize) {
        let Some(l) = LANGUAGES.get(i) else { return };
        self.edit(|s| s.language = l.0.into());
        self.apply_language();
    }
    /// Đổi chữ ngay trên giao diện đang mở, giữ nguyên mọi lựa chọn.
    fn apply_language(&mut self) {
        let code = language_code(&self.store);
        pb_engine::lang::set_english(code == "en");
        let _ = slint::select_bundled_translation(if code == "vi" { "" } else { code });
        self.show_labels();
        self.show_config();
        self.show_credits();
        self.show_shortcuts();
        self.show_facts();
        self.show_check();
        self.show_update();
        // Lời nhắc và lỗi đang hiện viết bằng tiếng cũ.
        self.coach.hint.clear();
        self.coach.hint_next.clear();
        let mut failed = false;
        self.booth(|b| {
            b.set_toast("".into());
            failed = b.get_camera_state() == CameraState::Error;
        });
        if failed && self.stills.is_empty() {
            self.open_camera();
        }
    }

    /// Mọi thứ về như lúc mới cài, trừ ngôn ngữ và chiều gắn camera. Không đụng tới ảnh đã lưu.
    fn reset_all(&mut self) {
        let editing = self.panel.from == Some(Screen::Editor);
        let old = std::mem::take(&mut self.store);
        self.store.language = old.language;
        self.store.turns = old.turns;
        self.store.check = old.check;
        self.store.update_at = old.update_at;
        self.store.effects_seen = old.effects_seen;
        if editing {
            self.store.layout = old.layout; // tấm đang ghép dở giữ nguyên bố cục
        }
        let fresh = self.store.settings();
        self.engine.update(|s| *s = fresh);
        self.engine.set_npu(self.npu_on());
        self.engine.set_preview_auto(self.store.preview_auto);
        self.tune();
        self.forget_backdrop();
        self.coach.on = self.store.pose;
        self.dirty = true;
        self.panel.checked = None;
        self.show_values();
        self.show_config();
        self.show_shortcuts();
        self.show_update();
        self.show_pose();
        if editing {
            self.compose_preview();
        } else {
            self.layout = compose::layout(&self.store.layout);
            self.reset_shots();
        }
        if self.stills.is_empty() && (old.camera != self.store.camera || old.modes != self.store.modes) {
            self.open_camera();
        }
        self.toast(tr("Đã khôi phục cài đặt mặc định"), false);
    }
}
