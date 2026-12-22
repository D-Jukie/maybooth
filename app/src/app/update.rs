//! Cập nhật phiên bản: tự kiểm tra mỗi ngày một lần, tải bộ cài, rồi giao cho `installer` cài sau khi app đóng.
use super::*;
use pb_engine::update::{self, Release};
use std::time::{SystemTime, UNIX_EPOCH};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Tự kiểm tra lại sau chừng này giây kể từ lần thành công gần nhất.
const EVERY: u64 = 20 * 3600;
/// Đợi app ổn định rồi mới dùng mạng; lỗi mạng thì thử lại sau `RETRY`.
const FIRST: Duration = Duration::from_secs(6);
const RETRY: Duration = Duration::from_secs(3 * 3600);

/// Bộ cài sẽ chạy ngay sau khi app đóng.
static NEXT: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Default)]
pub struct Updates {
    state: UpdateState,
    /// Bản mới hơn bản đang chạy.
    release: Option<Release>,
    file: Option<PathBuf>,
    error: Option<anyhow::Error>,
    stop: Option<Arc<AtomicBool>>,
    /// Lúc tự kiểm tra kế tiếp.
    due: Option<Instant>,
}

/// Địa chỉ, khoá, có nhận http nội bộ không. Bản kiểm thử thay được bằng biến môi trường.
fn source() -> (String, String, bool) {
    #[cfg(feature = "selftest")]
    if let (Ok(u), Ok(k)) = (std::env::var("PB_UPDATE_URL"), std::env::var("PB_UPDATE_KEY")) {
        return (u, k, true);
    }
    (update::URL.into(), update::KEY.into(), false)
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn info_file() -> PathBuf {
    crate::store::updates_dir().join("update.json")
}
/// Bản mới trong tệp phiên bản, nếu đúng chữ ký và mới hơn bản đang chạy.
fn read(bytes: &[u8]) -> Result<Option<Release>> {
    Ok(update::open(bytes, &source().1)?.filter(|r| update::newer(&r.version, CURRENT)))
}
fn mb(n: u64) -> u64 {
    (n + (1 << 19)) >> 20
}

pub fn wire(c: &Config) {
    c.on_toggle_update_auto(|| with_app(|a| {
        a.store.update_auto = !a.store.update_auto;
        a.dirty = true;
        a.updates.due = Some(Instant::now());
        a.show_update();
    }));
    c.on_check_update(|| with_app(|a| a.check_update(true)));
    c.on_download_update(|| with_app(|a| a.download_update()));
    c.on_cancel_download(|| with_app(|a| if let Some(s) = &a.updates.stop { s.store(true, Relaxed) }));
    c.on_install_update(|| with_app(|a| a.install_update()));
}
/// Gọi khi app đã đóng và lưu xong mọi thứ.
pub fn launch_installer() {
    let Some(msi) = NEXT.lock().unwrap().take() else { return };
    if let Err(e) = crate::installer::launch(&msi) {
        crate::installer::message(&trf("Không mở được bộ cài: {}", &[&lang::error(&e)]), false);
    }
}

impl App {
    /// Lần kiểm tra trước đã thấy bản mới thì báo lại ngay; đang dùng bản mới nhất thì dọn tệp cũ.
    pub fn init_update(&mut self) {
        self.updates.due = Some(Instant::now() + FIRST);
        #[cfg(feature = "selftest")]
        if std::env::var_os("PB_UPDATE_URL").is_none() {
            self.updates.due = None; // kiểm thử phần khác thì không dùng mạng
        }
        if self.store.update_at > 0 {
            self.updates.state = UpdateState::Latest;
        }
        self.show_update();
        // Đọc và dọn ngay tại đây, trước khi người dùng bấm được gì: dọn trễ có thể xoá nhầm tệp vừa tải.
        let dir = crate::store::updates_dir();
        match std::fs::read(info_file()).ok().and_then(|b| read(&b).ok().flatten()) {
            Some(r) => {
                self.found(r.clone(), None);
                let file = dir.join(format!("MayBooth-{}.msi", r.version));
                if file.is_file() {
                    spawn("update-start", move || {
                        let ok = update::intact(&file, &r);
                        on_ui(move |a| if ok && a.updates.state == UpdateState::Available { a.found(r, Some(file)) });
                    });
                }
            }
            None if dir.is_dir() => {
                let _ = std::fs::remove_dir_all(&dir);
                // Vừa cập nhật xong thì bộ giúp cài có thể còn đang tắt.
                spawn("update-clean", move || {
                    std::thread::sleep(Duration::from_secs(4));
                    let _ = std::fs::remove_file(dir.join(crate::installer::HELPER));
                    let _ = std::fs::remove_dir(dir);
                });
            }
            None => {}
        }
        if let Some(v) = crate::installer::finished() && v == CURRENT {
            later(1500, |a| a.toast(&trf("Đã cập nhật lên bản {}", &[&CURRENT]), false));
        }
    }
    fn found(&mut self, r: Release, file: Option<PathBuf>) {
        self.updates.state = if file.is_some() { UpdateState::Ready } else { UpdateState::Available };
        self.updates.file = file;
        self.updates.release = Some(r);
        self.show_update();
    }
    fn update_failed(&mut self, e: anyhow::Error) {
        self.updates.state = UpdateState::Failed;
        self.updates.error = Some(e);
        self.show_update();
    }

    /// Theo nhịp 0,5 giây.
    pub fn watch_update(&mut self) {
        if self.updates.due.is_some_and(|t| t <= Instant::now()) {
            self.updates.due = Some(Instant::now() + RETRY);
            // Đồng hồ máy bị chỉnh lùi thì coi như đã tới hạn.
            let past = now().checked_sub(self.store.update_at);
            if self.store.update_auto && past.is_none_or(|s| s >= EVERY) {
                self.check_update(false);
            }
        }
    }
    /// by_hand: người dùng bấm "Kiểm tra ngay" nên báo cả lỗi; tự kiểm tra thì im lặng khi không có mạng.
    fn check_update(&mut self, by_hand: bool) {
        let before = self.updates.state;
        if matches!(before, UpdateState::Checking | UpdateState::Downloading | UpdateState::Installing) {
            return;
        }
        if by_hand {
            self.updates.state = UpdateState::Checking;
            self.show_update();
        }
        spawn("update-check", move || {
            let r = (|| {
                let (url, _, local) = source();
                let bytes = update::info(&url, local)?;
                let r = read(&bytes)?;
                if r.is_some() {
                    // Để lần mở sau báo lại ngay cả khi không có mạng.
                    let _ = std::fs::create_dir_all(crate::store::updates_dir());
                    let _ = std::fs::write(info_file(), bytes);
                }
                Ok(r)
            })();
            on_ui(move |a| a.checked_update(r, by_hand));
        });
    }
    fn checked_update(&mut self, r: Result<Option<Release>>, by_hand: bool) {
        // Tự kiểm tra ngầm mà trong lúc đó người dùng đã bấm tải.
        if !by_hand && matches!(self.updates.state, UpdateState::Checking | UpdateState::Downloading | UpdateState::Installing) {
            return;
        }
        match r {
            Ok(r) => {
                self.store.update_at = now();
                self.dirty = true;
                self.updates.error = None;
                match r {
                    // Vẫn là bản đã tải xong.
                    Some(r) if self.updates.release.as_ref() == Some(&r) && self.updates.file.is_some() => {
                        self.updates.state = UpdateState::Ready;
                        self.show_update();
                    }
                    Some(r) => self.found(r, None),
                    None => {
                        self.updates = Updates { state: UpdateState::Latest, due: self.updates.due, ..Default::default() };
                        self.show_update();
                    }
                }
            }
            Err(e) if by_hand => self.update_failed(e),
            Err(_) => {}
        }
    }

    fn download_update(&mut self) {
        let Some(r) = self.updates.release.clone() else { return };
        if !matches!(self.updates.state, UpdateState::Available | UpdateState::Failed) {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.updates.stop = Some(stop.clone());
        self.updates.state = UpdateState::Downloading;
        self.show_update();
        self.show_download(0, r.size);
        spawn("update-download", move || {
            let mut shown = Instant::now();
            let done = update::download(&r, &crate::store::updates_dir(), source().2, |n| {
                if shown.elapsed() > Duration::from_millis(100) {
                    shown = Instant::now();
                    on_ui(move |a| a.show_download(n, r.size));
                }
                !stop.load(Relaxed)
            });
            on_ui(move |a| {
                a.updates.stop = None;
                match done {
                    Ok(Some(f)) => {
                        a.updates.file = Some(f);
                        a.updates.state = UpdateState::Ready;
                        a.show_update();
                    }
                    Ok(None) => {
                        a.updates.state = UpdateState::Available;
                        a.show_update();
                    }
                    Err(e) => a.update_failed(e),
                }
            });
        });
    }
    fn show_download(&self, n: u64, size: u64) {
        self.config(|c| {
            c.set_update_progress(n as f32 / size.max(1) as f32);
            c.set_update_progress_text(format!("{} / {} MB", mb(n), mb(size)).into());
        });
    }

    /// Kiểm tra tệp lần cuối rồi đóng app. Còn ảnh chưa lưu thì hỏi trước.
    fn install_update(&mut self) {
        let (Some(r), Some(f), UpdateState::Ready) = (self.updates.release.clone(), self.updates.file.clone(), self.updates.state) else { return };
        self.updates.state = UpdateState::Installing;
        self.show_update();
        spawn("update-install", move || {
            let ok = update::intact(&f, &r);
            on_ui(move |a| {
                if a.updates.state != UpdateState::Installing {
                    return; // vừa bấm đóng app: hộp hỏi thoát thường được ưu tiên
                }
                if !ok {
                    a.updates.file = None;
                    return a.update_failed(anyhow::anyhow!("Tệp tải về bị lỗi hoặc không đúng bản. Hãy thử lại."));
                }
                *NEXT.lock().unwrap() = Some(f);
                if a.unsaved() {
                    a.booth(|b| {
                        b.set_exit_unsaved(true);
                        b.set_exit_updating(true);
                        b.set_exit_asking(true);
                    });
                } else {
                    let _ = slint::quit_event_loop();
                }
            });
        });
    }
    /// Người dùng chọn "Để sau", lưu ảnh bị lỗi, hoặc bấm đóng app bình thường.
    pub fn postpone_update(&mut self) {
        *NEXT.lock().unwrap() = None;
        self.booth(|b| b.set_exit_updating(false));
        if self.updates.state == UpdateState::Installing {
            self.updates.state = UpdateState::Ready;
            self.show_update();
        }
    }

    pub fn show_update(&self) {
        let u = &self.updates;
        self.config(|c| {
            c.set_update_state(u.state);
            c.set_has_update(u.release.is_some());
            c.set_update_auto(self.store.update_auto);
            c.set_update_error(u.error.as_ref().filter(|_| u.state == UpdateState::Failed).map(lang::error).unwrap_or_default().into());
            c.set_update_when(if self.store.update_at == 0 { SharedString::default() } else {
                let t = pb_engine::local_time_of(UNIX_EPOCH + Duration::from_secs(self.store.update_at));
                trf("Kiểm tra lúc {}", &[&format!("{:02}:{:02}, {:02}.{:02}.{}", t[3], t[4], t[2], t[1], t[0])]).into()
            });
            let r = u.release.as_ref();
            c.set_update_version(r.map(|r| r.version.as_str()).unwrap_or_default().into());
            c.set_update_date(r.map(|r| r.date.as_str()).unwrap_or_default().into());
            c.set_update_size(r.map(|r| format!("{} MB", mb(r.size))).unwrap_or_default().into());
            c.set_update_notes(strings(r.map(|r| if lang::english() && !r.notes_en.is_empty() { &r.notes_en } else { &r.notes_vi }).into_iter().flatten().cloned()));
            c.set_update_hint(if r.is_none() || crate::installer::installed_here() { "" } else {
                tr("App đang chạy từ một thư mục chép tay. Bản mới sẽ được cài vào máy và có lối tắt riêng.")
            }.into());
        });
    }
}
