//! Thông tin máy cho trang Thông tin: chỉ đọc cấu hình, không đọc tên máy hay tài khoản.
use std::path::Path;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
use windows::core::HSTRING;

fn registry(key: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut n = std::mem::size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), &HSTRING::from(value), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut n)) };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..n as usize / 2]).trim_end_matches('\0').split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty())
}

/// "Windows 11 Pro 25H2 (26200)"
pub fn windows() -> Option<String> {
    const K: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = registry(K, "CurrentBuild")?;
    let mut name = registry(K, "ProductName")?;
    // Windows 11 vẫn ghi "Windows 10" ở đây.
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    Some(format!("{name} {} ({build})", registry(K, "DisplayVersion").unwrap_or_default()))
}
pub fn cpu() -> Option<String> {
    registry(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").map(|s| s.replace("(R)", "").replace("(TM)", ""))
}
/// Tên NPU của Intel, ví dụ "Intel AI Boost". `None` = máy không có hoặc chưa có driver.
pub fn npu() -> Option<String> {
    (0..4).find_map(|i| {
        let k = format!(r"SYSTEM\CurrentControlSet\Control\Class\{{f01a9d53-3ff6-48d2-9f97-c8a7004be10c}}\{i:04}");
        registry(&k, "MatchingDeviceId").filter(|id| id.to_lowercase().contains("ven_8086"))?;
        registry(&k, "DriverDesc").map(|s| s.replace("(R)", "").replace("(TM)", ""))
    })
}
/// RAM lắp trong máy, GB.
pub fn ram_gb() -> Option<u64> {
    let mut kb = 0;
    unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.ok()?;
    Some((kb + 524_288) / 1_048_576)
}
/// RAM còn trống lúc này, GB.
pub fn free_ram_gb() -> Option<f32> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some(m.ullAvailPhys as f32 / (1u64 << 30) as f32)
}
/// Laptop đang chạy bằng pin (Windows giảm tốc để tiết kiệm).
pub fn on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0
}
/// Bo mạch chủ, hoặc tên dòng máy nếu là laptop.
pub fn board() -> Option<String> {
    const K: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    let read = |v| registry(K, v).filter(|s| !s.contains("System") && !s.contains("O.E.M") && !s.starts_with("Default"));
    let name = read("BaseBoardProduct").or_else(|| read("SystemProductName"))?;
    Some(match read("BaseBoardManufacturer").or_else(|| read("SystemManufacturer")) {
        Some(m) if !name.to_lowercase().starts_with(&m.to_lowercase()) => format!("{m} {name}"),
        _ => name,
    })
}
/// Bộ nhớ riêng của card đồ hoạ có tên này, GB.
pub fn vram_gb(name: &str) -> Option<u64> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..)
            .map_while(|i| f.EnumAdapters1(i).ok())
            .filter_map(|a| a.GetDesc1().ok())
            .filter(|d| String::from_utf16_lossy(&d.Description).trim_end_matches('\0').trim() == name.trim())
            .map(|d| (d.DedicatedVideoMemory as u64 + (1 << 29)) >> 30)
            .find(|g| *g > 0)
    }
}
/// Màn hình chính: rộng, cao (điểm ảnh thật), tần số quét.
pub fn screen() -> Option<[u32; 3]> {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut m = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut m) }.as_bool().then_some([m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency])
}
/// Tần số điện lưới (50 hoặc 60) theo vùng đặt trong Windows. None = không rõ, hoặc nước dùng cả hai (Nhật).
pub fn mains_hz() -> Option<u8> {
    let mut b = [0u16; 8];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut b) };
    mains_of(&String::from_utf16_lossy(&b[..usize::try_from(n - 1).ok()?.min(8)]))
}
fn mains_of(country: &str) -> Option<u8> {
    const SIXTY: &[&str] = &["US", "CA", "MX", "GT", "BZ", "HN", "SV", "NI", "CR", "PA", "CO", "VE", "EC", "PE", "BR", "GY", "SR", "CU", "DO", "HT", "PR", "VI", "BS", "KY", "TT", "GU", "KR", "TW", "PH", "SA"];
    let known = country.len() == 2 && country.bytes().all(|c| c.is_ascii_uppercase()) && country != "JP";
    known.then(|| if SIXTY.contains(&country) { 60 } else { 50 })
}
/// Số byte còn trống và tổng số byte của ổ chứa thư mục này (thư mục chưa có thì hỏi thư mục cha).
pub fn space(dir: &Path) -> Option<[u64; 2]> {
    let d = dir.ancestors().find(|d| d.is_dir())?;
    let (mut free, mut total) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(d), Some(&mut free), Some(&mut total), None) }.ok()?;
    Some([free, total])
}

#[cfg(test)]
mod tests {
    #[test]
    fn mains_frequency() {
        assert_eq!(["VN", "US", "KR", "FR", "JP", "419", ""].map(super::mains_of), [Some(50), Some(60), Some(60), Some(50), None, None, None]);
        println!("vùng của máy này: {:?} Hz", super::mains_hz());
    }
    #[test]
    fn đọc_được_cấu_hình() {
        println!("{:?} | {:?} | {:?} GB", super::windows(), super::cpu(), super::ram_gb());
        assert!(super::windows().is_some_and(|w| w.starts_with("Windows")));
        assert!(super::cpu().is_some() && super::ram_gb().is_some_and(|g| g > 0));
        println!("trống {:?} GB, pin: {}", super::free_ram_gb(), super::on_battery());
        assert!(super::free_ram_gb().is_some_and(|g| g > 0.0));
        println!("{:?} | {:?}", super::board(), super::screen());
        assert_eq!(super::vram_gb("không có card này"), None);
        assert!(super::space(std::path::Path::new("C:/Windows/chưa có/gì")).is_some_and(|f| f[0] > 0 && f[1] >= f[0]));
        assert_eq!(super::space(std::path::Path::new("")), None);
    }
}
