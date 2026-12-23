//! Cài đặt lưu giữa các lần mở, tại %APPDATA%\MayBooth\settings.json
use pb_engine::engine::{Settings, Style};
use pb_engine::params::{DEFS, Params};
use pb_engine::bench::Speed;
use pb_engine::tuning::Locks;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Lần đánh giá cấu hình gần nhất và máy đã đo (đổi máy thì bỏ qua).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Check {
    pub speed: Speed,
    /// Năm, tháng, ngày, giờ, phút.
    pub at: [u16; 5],
    pub cpu: String,
    pub gpu: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Store {
    pub params: BTreeMap<String, f32>,
    pub filter: String,
    pub filter_strength: f32,
    pub lip: usize,
    pub mirror: bool,
    pub layout: String,
    pub frame: String,
    pub timer: i32,
    pub show_date: bool,
    pub camera: String,
    /// link camera -> (rộng, cao, fps)
    pub modes: BTreeMap<String, (u32, u32, u32)>,
    /// link camera -> số lần xoay hình 90°
    pub turns: BTreeMap<String, u8>,
    /// link camera -> mức sáng, nét đang khoá
    pub locks: BTreeMap<String, Locks>,
    /// Chống nhấp nháy đèn: 0 theo vùng của Windows, 1 = 50 Hz, 2 = 60 Hz.
    pub flicker: usize,
    /// Phong cách làm đẹp (chỉ mục trong Style::ALL)
    pub style: usize,
    pub pose: bool,
    /// Mức màu tự động khi bật (đang tắt thì params["auto_env"] = 0).
    pub auto_level: f32,
    /// Chớp trắng khi chụp.
    pub flash: bool,
    /// Giơ dấu OK để bắt đầu đếm ngược (chỉ chạy khi có hẹn giờ).
    pub gesture: bool,
    /// Cách sắp xếp thư viện ảnh (chỉ mục trong library::Sort::ALL).
    pub photo_sort: usize,
    pub photo_descending: bool,
    /// "vi" hoặc "en".
    pub language: String,
    /// Bíp đếm ngược và tiếng chụp.
    pub sound: bool,
    /// Rỗng = Ảnh/Photobooth.
    pub photo_dir: String,
    pub photo_jpg: bool,
    pub jpg_quality: f32,
    pub save_singles: bool,
    pub auto_save: bool,
    /// Phím tắt đã đổi: hành động -> "ctrl+s".
    pub shortcuts: BTreeMap<String, String>,
    pub check: Option<Check>,
    /// Tự hỏi bản mới mỗi ngày một lần.
    pub update_auto: bool,
    /// Lần kiểm tra bản mới thành công gần nhất (giây từ 1970); 0 = chưa lần nào.
    pub update_at: u64,
    /// Hiệu ứng trong thư viện đã từng hiện ra ("ar/mu-noi"): không báo chấm đỏ nữa.
    pub effects_seen: BTreeSet<String>,
    /// Chạy việc AI nền trên NPU (chỉ có tác dụng khi máy có NPU dùng được).
    pub npu: bool,
    /// Hạ cỡ hình xem trước khi card đồ hoạ vẽ không kịp.
    pub preview_auto: bool,
}

impl Default for Store {
    fn default() -> Self {
        let s = Settings::default();
        Self {
            params: BTreeMap::new(),
            filter: s.filter,
            filter_strength: s.filter_strength,
            lip: s.lip,
            mirror: s.mirror,
            layout: "strip4".into(),
            frame: "white".into(),
            timer: 3,
            show_date: true,
            camera: String::new(),
            modes: BTreeMap::new(),
            turns: BTreeMap::new(),
            locks: BTreeMap::new(),
            flicker: 0,
            style: 0,
            pose: false,
            auto_level: 60.0,
            flash: true,
            gesture: false,
            photo_sort: 0,
            photo_descending: true,
            language: "vi".into(),
            sound: true,
            photo_dir: String::new(),
            photo_jpg: false,
            jpg_quality: 92.0,
            save_singles: false,
            auto_save: false,
            shortcuts: BTreeMap::new(),
            check: None,
            update_auto: true,
            update_at: 0,
            effects_seen: BTreeSet::new(),
            npu: false,
            preview_auto: true,
        }
    }
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("PB_DATA").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("MayBooth")
}

/// Bộ cài tải về: để ở thư mục không đồng bộ theo tài khoản.
pub fn updates_dir() -> PathBuf {
    std::env::var_os("PB_DATA").or_else(|| std::env::var_os("LOCALAPPDATA")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("MayBooth").join("updates")
}

impl Store {
    pub fn load() -> Self {
        std::fs::read_to_string(data_dir().join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    /// Ghi ra tệp tạm rồi đổi tên: mất điện giữa chừng không làm hỏng cài đặt.
    pub fn save(&self) {
        let dir = data_dir();
        let tmp = dir.join("settings.tmp");
        let ok = std::fs::create_dir_all(&dir).is_ok() && serde_json::to_string_pretty(self).is_ok_and(|s| std::fs::write(&tmp, s).is_ok());
        if ok {
            let _ = std::fs::rename(tmp, dir.join("settings.json"));
        }
    }
    pub fn settings(&self) -> Settings {
        let mut p = Params::auto();
        for (k, v) in &self.params {
            p.set(k, *v);
        }
        Settings { params: p, filter: self.filter.clone(), filter_strength: self.filter_strength.clamp(0.0, 1.0), lip: self.lip, mirror: self.mirror, style: Style::from_index(self.style), ..Settings::default() }
    }
    pub fn take(&mut self, s: &Settings) {
        self.params = DEFS.iter().zip(s.params.0).map(|(d, v)| (d.key.to_owned(), v)).collect();
        self.filter = s.filter.clone();
        self.filter_strength = s.filter_strength;
        self.lip = s.lip;
        self.mirror = s.mirror;
        self.style = Style::ALL.iter().position(|x| x.0 == s.style).unwrap_or(0);
    }
}
