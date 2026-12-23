//! Cập nhật phiên bản: đọc tệp phiên bản đã ký, so với bản đang chạy, tải bộ cài và xác minh.
//! Chỉ dùng thứ có sẵn của Windows (WinHTTP, CNG) nên không tốn thêm RAM khi không kiểm tra.
//!
//! Tệp phiên bản: `{"data": "<chuỗi JSON>", "sig": "<hex>"}`. `sig` = ECDSA P-256 trên SHA-256 của `data`.
//! `scripts\release.ps1` tạo và ký; khoá công khai nằm ở `update.pub`. Bộ cài được kiểm bằng SHA-256 ghi trong `data`.
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io::Read;
use std::path::{Path, PathBuf};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, PCWSTR, w};

pub const URL: &str = "https://github.com/D-Jukie/maybooth/releases/latest/download/update.json";
pub const KEY: &str = include_str!("update.pub");
/// Tệp phiên bản chỉ vài KB; bộ cài khoảng 80 MB.
const MAX_INFO: u64 = 64 << 10;
const MAX_FILE: u64 = 1 << 30;
const NONE: &str = "Chưa có thông tin bản phát hành";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub notes_vi: Vec<String>,
    pub notes_en: Vec<String>,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Deserialize)]
pub(crate) struct Signed {
    pub data: String,
    pub sig: String,
}
#[derive(Deserialize)]
struct Info {
    version: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    notes: Notes,
    /// Loại máy ("x86_64", "aarch64") -> bộ cài.
    files: BTreeMap<String, Package>,
}
#[derive(Deserialize, Default)]
struct Notes {
    #[serde(default)]
    vi: Vec<String>,
    #[serde(default)]
    en: Vec<String>,
}
#[derive(Deserialize)]
struct Package {
    url: String,
    size: u64,
    sha256: String,
}

/// "1.2.0" -> [1, 2, 0]
pub fn version(s: &str) -> Option<[u32; 3]> {
    let mut n = s.split('.').map(|p| p.parse::<u32>().ok());
    let v = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(v)
}
pub fn newer(a: &str, b: &str) -> bool {
    matches!((version(a), version(b)), (Some(a), Some(b)) if a > b)
}

/// Kiểm chữ ký rồi đọc. Ok(None): không có bộ cài cho loại máy này.
pub fn open(bytes: &[u8], key: &str) -> Result<Option<Release>> {
    const BAD: &str = "Thông tin bản mới không đọc được";
    let s: Signed = serde_json::from_slice(bytes).map_err(|_| anyhow!(BAD))?;
    ensure!(verify(s.data.as_bytes(), &s.sig, key), "Thông tin bản mới sai chữ ký nên đã bị từ chối");
    let mut i: Info = serde_json::from_str(&s.data).map_err(|_| anyhow!(BAD))?;
    ensure!(version(&i.version).is_some(), BAD);
    let Some(p) = i.files.remove(std::env::consts::ARCH) else { return Ok(None) };
    ensure!(p.size > 0 && p.size <= MAX_FILE && unhex(&p.sha256).is_some_and(|h| h.len() == 32), BAD);
    Ok(Some(Release { version: i.version, date: i.date, notes_vi: i.notes.vi, notes_en: i.notes.en, url: p.url, size: p.size, sha256: p.sha256.to_lowercase() }))
}

pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().as_bytes();
    (s.len() % 2 == 0).then_some(())?;
    s.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn verify(data: &[u8], sig: &str, key: &str) -> bool {
    let (Some(sig), Some(key)) = (unhex(sig), unhex(key)) else { return false };
    if sig.len() != 64 || key.len() != 64 {
        return false;
    }
    let mut hash = [0u8; 32];
    // BCRYPT_ECCKEY_BLOB: magic, độ dài toạ độ, X, Y.
    let mut blob = BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes().to_vec();
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    unsafe {
        if BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).is_err() {
            return false;
        }
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(k, None, &hash, &sig, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        ok
    }
}

/// SHA-256 tính dần theo từng đoạn.
pub(crate) struct Sha(BCRYPT_HASH_HANDLE);
impl Sha {
    pub(crate) fn new() -> Result<Self> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }.ok()?;
        Ok(Self(h))
    }
    pub(crate) fn add(&mut self, b: &[u8]) -> Result<()> {
        Ok(unsafe { BCryptHashData(self.0, b, 0) }.ok()?)
    }
    pub(crate) fn finish(self) -> Result<String> {
        let mut out = [0u8; 32];
        unsafe { BCryptFinishHash(self.0, &mut out, 0) }.ok()?;
        Ok(hex(&out))
    }
}
impl Drop for Sha {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

/// Tệp đã tải còn nguyên vẹn và đúng bản này không.
pub fn intact(path: &Path, r: &Release) -> bool {
    let check = || -> Result<bool> {
        let mut f = std::fs::File::open(path)?;
        if f.metadata()?.len() != r.size {
            return Ok(false);
        }
        let (mut sha, mut buf) = (Sha::new()?, vec![0u8; 1 << 20]);
        loop {
            match f.read(&mut buf)? {
                0 => return Ok(sha.finish()? == r.sha256),
                n => sha.add(&buf[..n])?,
            }
        }
    };
    check().unwrap_or(false)
}

/// Tải bộ cài vào `dir`, vừa tải vừa tính mã. `step(đã tải)` trả về false là dừng -> Ok(None).
pub fn download(r: &Release, dir: &Path, local: bool, mut step: impl FnMut(u64) -> bool) -> Result<Option<PathBuf>> {
    use std::io::Write;
    const DISK: &str = "Không ghi được tệp tải về";
    std::fs::create_dir_all(dir).context(DISK)?;
    let path = dir.join(format!("MayBooth-{}.msi", r.version));
    if intact(&path, r) {
        return Ok(Some(path));
    }
    let part = path.with_extension("part");
    let mut f = std::fs::File::create(&part).context(DISK)?;
    let (mut sha, mut n, mut stopped) = (Sha::new()?, 0u64, false);
    let got = fetch(&r.url, local, r.size, NONE, &mut |b| {
        f.write_all(b).context(DISK)?;
        sha.add(b)?;
        n += b.len() as u64;
        stopped = !step(n);
        Ok(!stopped)
    });
    let done = got.and_then(|_| {
        if stopped {
            return Ok(false);
        }
        f.sync_all().context(DISK)?;
        ensure!(n == r.size && sha.finish()? == r.sha256, "Tệp tải về bị lỗi hoặc không đúng bản. Hãy thử lại.");
        Ok(true)
    });
    drop(f);
    match done {
        Ok(true) => {
            std::fs::rename(&part, &path).context(DISK)?;
            Ok(Some(path))
        }
        other => {
            let _ = std::fs::remove_file(&part);
            other.map(|_| None)
        }
    }
}

/// Tải tệp phiên bản (chưa kiểm chữ ký).
pub fn info(url: &str, local: bool) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    fetch(url, local, MAX_INFO, NONE, &mut |b| {
        v.extend_from_slice(b);
        Ok(true)
    })?;
    Ok(v)
}

struct Net(*mut c_void);
impl Drop for Net {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}
fn net(h: *mut c_void) -> windows::core::Result<Net> {
    if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Net(h)) }
}

/// GET. `missing`: lời báo khi máy chủ không có tệp. Chỉ nhận HTTPS; `local` cho phép thêm http://127.0.0.1 khi kiểm thử. `sink` trả về false là dừng.
pub(crate) fn fetch(url: &str, local: bool, max: u64, missing: &'static str, sink: &mut dyn FnMut(&[u8]) -> Result<bool>) -> Result<()> {
    const OFFLINE: &str = "Không kết nối được. Hãy kiểm tra mạng rồi thử lại.";
    let (secure, rest) = match url.split_once("://") {
        Some(("https", r)) => (true, r),
        Some(("http", r)) if local && r.starts_with("127.0.0.1:") => (false, r),
        _ => bail!("Địa chỉ tải không hợp lệ"),
    };
    let (host, path) = rest.split_once('/').context("Địa chỉ tải không hợp lệ")?;
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().ok().context("Địa chỉ tải không hợp lệ")?),
        None => (host, 443),
    };
    let none = PCWSTR::null();
    unsafe {
        let s = net(WinHttpOpen(w!("MayBooth"), if secure { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY } else { WINHTTP_ACCESS_TYPE_NO_PROXY }, none, none, 0)).context(OFFLINE)?;
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 30_000)?;
        let c = net(WinHttpConnect(s.0, &HSTRING::from(host), port, 0)).context(OFFLINE)?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = net(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), none, none, std::ptr::null(), flags)).context(OFFLINE)?;
        // GitHub chuyển hướng sang máy chủ tệp; không bao giờ hạ xuống HTTP.
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_le_bytes()))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(|_| anyhow!(OFFLINE))?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|_| anyhow!(OFFLINE))?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, none, Some((&mut code as *mut u32).cast()), &mut n, std::ptr::null_mut())?;
        match code {
            200 => {}
            404 => bail!(missing),
            _ => bail!("Máy chủ đang bận. Hãy thử lại sau."),
        }
        let (mut buf, mut total) = (vec![0u8; 64 << 10], 0u64);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n).map_err(|_| anyhow!("Mất kết nối khi đang tải. Hãy thử lại."))?;
            if n == 0 {
                return Ok(());
            }
            total += n as u64;
            ensure!(total <= max, "Tệp tải về bị lỗi hoặc không đúng bản. Hãy thử lại.");
            if !sink(&buf[..n as usize])? {
                return Ok(());
            }
        }
    }
}

/// Thư mục mà bộ cài MSI đã cài vào.
pub fn installed_dir() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut n = std::mem::size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\MayBooth"), w!("InstallDir"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut n)) };
    let s = String::from_utf16_lossy(&buf[..n as usize / 2]).trim_end_matches('\0').to_owned();
    (r.is_ok() && !s.is_empty()).then(|| s.into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    /// Cặp khoá tạm: (khoá công khai, hàm ký).
    pub(crate) fn keys() -> (String, impl Fn(&str) -> String) {
        unsafe {
            let mut k = BCRYPT_KEY_HANDLE::default();
            BCryptGenerateKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, &mut k, 256, 0).ok().unwrap();
            BCryptFinalizeKeyPair(k, 0).ok().unwrap();
            let (mut b, mut n) = ([0u8; 72], 0);
            BCryptExportKey(k, None, BCRYPT_ECCPUBLIC_BLOB, Some(&mut b), &mut n, 0).ok().unwrap();
            (hex(&b[8..]), move |d: &str| {
                let (mut h, mut s, mut n) = ([0u8; 32], [0u8; 64], 0);
                BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d.as_bytes(), &mut h).ok().unwrap();
                BCryptSignHash(k, None, &h, Some(&mut s), &mut n, BCRYPT_FLAGS(0)).ok().unwrap();
                hex(&s)
            })
        }
    }
    pub(crate) fn signed(data: &str, sig: &str) -> Vec<u8> {
        serde_json::json!({"data": data, "sig": sig}).to_string().into_bytes()
    }
    pub(crate) fn sha(b: &[u8]) -> String {
        let mut s = Sha::new().unwrap();
        s.add(b).unwrap();
        s.finish().unwrap()
    }
    /// Máy chủ HTTP nhỏ: trả `body` cho mọi yêu cầu ("/thieu" -> 404, "/dut" -> đứt giữa chừng, "/nhay" -> chuyển hướng).
    fn server(body: Vec<u8>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut lines = std::io::BufReader::new(s.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let _ = if first.contains("/thieu") {
                    s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                } else if first.contains("/nhay") {
                    s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /tep\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                } else {
                    let n = if first.contains("/dut") { body.len() / 2 } else { body.len() };
                    s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).and_then(|_| s.write_all(&body[..n]))
                };
            }
        });
        at
    }
    fn info_text(version: &str, url: &str, body: &[u8]) -> String {
        serde_json::json!({"version": version, "date": "24.12.2026", "notes": {"vi": ["Một"], "en": ["One"]},
            "files": {std::env::consts::ARCH: {"url": url, "size": body.len(), "sha256": sha(body)}}}).to_string()
    }

    #[test]
    fn so_phiên_bản() {
        assert!(newer("1.10.0", "1.9.9") && newer("2.0.0", "1.9.9") && !newer("1.2.0", "1.2.0") && !newer("1.1.9", "1.2.0"));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "-1.2.3"] {
            assert!(version(bad).is_none() && !newer(bad, "0.0.1"), "{bad}");
        }
    }
    #[test]
    fn mã_sha256_đúng_chuẩn() {
        assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn chỉ_nhận_đúng_chữ_ký() {
        let ((key, sign), (other, _)) = (keys(), keys());
        let d = info_text("9.0.0", "https://x/y", b"abc");
        let r = open(&signed(&d, &sign(&d)), &key).unwrap().unwrap();
        assert_eq!((r.version.as_str(), r.size, r.notes_en[0].as_str()), ("9.0.0", 3, "One"));
        assert!(open(&signed(&d, &sign(&d)), &other).is_err(), "khoá khác");
        assert!(open(&signed(&d.replace("9.0.0", "9.0.1"), &sign(&d)), &key).is_err(), "sửa nội dung");
        for bad in ["", "00", &"0".repeat(128), &"z".repeat(128)] {
            assert!(open(&signed(&d, bad), &key).is_err(), "{bad}");
        }
        assert!(open(b"<html>", &key).is_err());
        // Loại máy khác: không báo có bản mới.
        let d = d.replace(std::env::consts::ARCH, "loai-khac");
        assert_eq!(open(&signed(&d, &sign(&d)), &key).unwrap(), None);
        assert_eq!(unhex(KEY).map(|k| k.len()), Some(64), "update.pub");
    }
    #[test]
    fn tải_và_xác_minh() {
        let body: Vec<u8> = (0..700_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let at = server(body.clone());
        let dir = std::env::temp_dir().join(format!("pb-update-{}", std::process::id()));
        let (key, sign) = keys();
        let make = |path: &str, b: &[u8]| {
            let d = info_text("9.1.0", &format!("{at}{path}"), b);
            open(&signed(&d, &sign(&d)), &key).unwrap().unwrap()
        };
        let files = || std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
        let good = make("/nhay", &body);
        assert!(download(&good, &dir, false, |_| true).is_err(), "bản phát hành không nhận http");
        // Người dùng huỷ, đứt mạng, tệp bị tráo, 404: không để lại gì.
        assert_eq!(download(&good, &dir, true, |n| n < 200_000).unwrap(), None);
        assert!(download(&make("/dut", &body), &dir, true, |_| true).is_err());
        let mut fake = body.clone();
        fake[5] ^= 1;
        assert!(download(&make("/tep", &fake), &dir, true, |_| true).is_err());
        assert!(download(&make("/tep", &body[1..]), &dir, true, |_| true).is_err(), "dài hơn đã khai");
        assert!(download(&make("/thieu", &body), &dir, true, |_| true).unwrap_err().to_string().contains("Chưa có"));
        assert_eq!(files(), 0);
        let mut last = 0;
        let p = download(&good, &dir, true, |n| { last = n; true }).unwrap().unwrap();
        assert_eq!((last, std::fs::read(&p).unwrap() == body, files()), (body.len() as u64, true, 1));
        // Đã có sẵn thì không tải lại; bị sửa thì phát hiện.
        assert!(download(&good, &dir, true, |_| panic!("tải lại")).unwrap().is_some());
        std::fs::write(&p, &fake).unwrap();
        assert!(!intact(&p, &good));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(info(&format!("{at}/tep"), true).is_err(), "tệp phiên bản quá lớn");
        assert!(info("http://127.0.0.1:1/x", true).unwrap_err().to_string().contains("mạng"));
    }
}
