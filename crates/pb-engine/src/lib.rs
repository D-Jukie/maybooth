pub mod ai;
pub mod ar3d;
pub mod bench;
pub mod camera;
pub mod compose;
pub mod effects;
pub mod engine;
pub mod filters;
pub mod frame;
pub mod geom;
pub mod gpu;
pub mod hand;
pub mod lang;
pub mod library;
pub mod params;
pub mod pose;
pub mod preview;
pub mod sound;
pub mod sysinfo;
pub mod tone;
pub mod tuning;
pub mod update;

/// (working set, private bytes) của tiến trình, MB.
pub fn memory_mb() -> (f32, f32) {
    use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    let n = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, n);
    }
    (c.WorkingSetSize as f32 / 1048576.0, c.PrivateUsage as f32 / 1048576.0)
}

/// Ngày giờ địa phương: (năm, tháng, ngày, giờ, phút, giây, mili giây).
pub fn local_time() -> [u16; 7] {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds]
}

/// Như `local_time` cho một thời điểm bất kỳ (ngày sửa tệp), đúng cả giờ mùa hè của ngày đó.
pub fn local_time_of(t: std::time::SystemTime) -> [u16; 7] {
    use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    // FILETIME đếm từ 1601, mỗi đơn vị 100 ns.
    let n = t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100) + 116_444_736_000_000_000;
    let (mut utc, mut l) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut l);
    }
    [l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute, l.wSecond, l.wMilliseconds]
}

/// Thư mục Ảnh thật của người dùng (đúng cả khi đã chuyển sang OneDrive/ổ khác).
pub fn pictures_dir() -> std::path::PathBuf {
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) {
            let s = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
            if let Some(s) = s {
                return s.into();
            }
        }
    }
    std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default().join("Pictures")
}

/// Tổng thời gian CPU tiến trình đã dùng (giây).
pub fn cpu_seconds() -> f64 {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut t = [windows::Win32::Foundation::FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), a, b, k, u);
    }
    let s = |f: &windows::Win32::Foundation::FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    s(&t[2]) + s(&t[3])
}

/// Thời gian từ lúc tiến trình được tạo.
pub fn uptime_ms() -> u64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::{SystemInformation::GetSystemTimeAsFileTime, Threading::{GetCurrentProcess, GetProcessTimes}};
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let (mut start, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    let now = unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut start, &mut a, &mut b, &mut c);
        GetSystemTimeAsFileTime()
    };
    (n(now) - n(start)) / 10_000
}
/// Kết thúc tiến trình ngay sau khi đã lưu mọi thứ. Bỏ qua bước gỡ DLL của driver đồ hoạ/ONNX Runtime,
/// vốn có thể truy cập bộ nhớ đã giải phóng lúc thoát (thấy ở bản dựng gnullvm).
pub fn terminate() -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}
