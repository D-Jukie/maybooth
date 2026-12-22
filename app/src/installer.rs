//! Cài bản mới sau khi app đóng. Tệp exe đang chạy thì không thay được, nên app tự chép mình ra thư mục tạm
//! và chạy bản chép đó với `--install`: đợi app cũ tắt hẳn, chạy msiexec, rồi mở lại app.
use crate::store::updates_dir;
use anyhow::{Context, Result};
use pb_engine::lang::{tr, trf};
use pb_engine::update::installed_dir;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const HELPER: &str = "MayBooth-helper.exe";
const FLAG: &str = "--install";
const DONE: &str = "--updated";
/// msiexec: thành công, thành công nhưng cần khởi động lại; người dùng bấm huỷ; đang có bộ cài khác chạy.
const OK: [i32; 2] = [0, 3010];
const CANCELLED: i32 = 1602;
const BUSY: i32 = 1618;

/// App này là bản do bộ cài MSI đặt vào máy.
pub fn installed_here() -> bool {
    let here = std::env::current_exe().ok().and_then(|p| p.parent()?.canonicalize().ok());
    here.is_some() && here == installed_dir().and_then(|d| d.canonicalize().ok())
}
/// Phiên bản vừa cài xong, khi app được mở lại sau cập nhật.
pub fn finished() -> Option<String> {
    let mut a = std::env::args().skip(1);
    (a.next()? == DONE).then(|| a.next())?
}

pub fn launch(msi: &Path) -> Result<()> {
    let (dir, me) = (updates_dir(), std::env::current_exe()?);
    let helper = dir.join(HELPER);
    std::fs::copy(&me, &helper).context("Không ghi được tệp tải về")?;
    // Thư mục làm việc phải nằm ngoài nơi cài, nếu không Windows giữ thư mục đó lại.
    // msiexec không nhận đường dẫn có dấu /, ghép lại từng phần để chỉ còn dấu \.
    let msi: PathBuf = msi.components().collect();
    Command::new(helper).arg(FLAG).arg(msi).arg(me).current_dir(dir).spawn()?;
    Ok(())
}

/// true: tiến trình này chỉ để cài, không mở app.
pub fn run_if_asked() -> bool {
    let a: Vec<_> = std::env::args_os().collect();
    if a.len() != 4 || a[1] != FLAG {
        return false;
    }
    let (msi, old) = (PathBuf::from(&a[2]), PathBuf::from(&a[3]));
    let code = install(&msi, &old);
    let version = msi.file_stem().and_then(|s| s.to_str()).and_then(|s| s.strip_prefix("MayBooth-")).unwrap_or_default().to_owned();
    let new = installed_dir().map(|d| d.join("MayBooth.exe")).filter(|p| p.is_file());
    match code {
        Some(c) if OK.contains(&c) => {
            open(&new.unwrap_or(old), &[DONE, &version]);
        }
        c => {
            if let Some(c) = c.filter(|c| *c != CANCELLED) {
                message(&trf("Chưa cài được bản mới (mã {}). Bản đang dùng vẫn được giữ nguyên.", &[&c]), false);
            }
            open(&old, &[]);
        }
    }
    true
}
fn open(exe: &Path, args: &[&str]) {
    let _ = Command::new(exe).args(args).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn();
}
/// Mã trả về của msiexec; None = người dùng không muốn đóng cửa sổ app còn lại.
fn install(msi: &Path, old: &Path) -> Option<i32> {
    // Bản đã cài có thể khác bản đang chạy (chạy từ thư mục chép tay).
    let installed = installed_dir().map(|d| d.join("MayBooth.exe"));
    for exe in [Some(old.to_owned()), installed].into_iter().flatten() {
        while !free(&exe, Duration::from_secs(12)) {
            if !message(tr("Mây Booth còn đang mở ở cửa sổ khác. Hãy lưu ảnh và đóng cửa sổ đó, rồi bấm OK để cài bản mới."), true) {
                return None;
            }
        }
    }
    let t = Instant::now();
    loop {
        let code = Command::new("msiexec.exe").arg("/i").arg(msi).args(["/passive", "/norestart"]).status().ok().and_then(|s| s.code()).unwrap_or(-1);
        if code != BUSY || t.elapsed() > Duration::from_secs(120) {
            return Some(code);
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}
/// Đợi tới khi không còn tiến trình nào chạy từ tệp này: Windows không cho mở để ghi khi nó đang chạy.
/// Phải xin quyền ghi đầy đủ: chỉ ghi nối (append) thì Windows vẫn cho mở.
fn free(exe: &Path, max: Duration) -> bool {
    let t = Instant::now();
    while exe.exists() && std::fs::OpenOptions::new().write(true).open(exe).is_err_and(|e| e.raw_os_error() == Some(32)) {
        if t.elapsed() > max {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}
/// true = bấm OK.
pub fn message(text: &str, cancel: bool) -> bool {
    let b = if cancel { rfd::MessageButtons::OkCancel } else { rfd::MessageButtons::Ok };
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title("Mây Booth").set_description(text).set_buttons(b).show() == rfd::MessageDialogResult::Ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biết_tệp_đang_chạy() {
        let me = std::env::current_exe().unwrap();
        assert!(!free(&me, Duration::ZERO));
        let copy = std::env::temp_dir().join(format!("maybooth-test-{}.exe", std::process::id()));
        std::fs::copy(&me, &copy).unwrap();
        let ok = free(&copy, Duration::ZERO);
        std::fs::remove_file(&copy).unwrap();
        assert!(ok);
    }
}
