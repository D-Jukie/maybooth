//! Bộ lọc màu: mỗi "look" là công thức chỉnh màu trong OKLab, nướng thành LUT 3D 33³.
//! `LOOKS` có sẵn trong app; bộ lọc tải từ thư viện hiệu ứng đọc từ JSON (`parse`) rồi đăng ký bằng `set_extra`.
use anyhow::{Context, Result, bail, ensure};
use std::sync::{Mutex, RwLock};

pub const LUT_N: usize = 33;

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub id: &'static str,
    pub name: &'static str,
    /// Rỗng = tra bảng dịch của app (bộ lọc có sẵn).
    pub name_en: &'static str,
    pub cat: &'static str,
    exp: f32,
    con: f32,
    sat: f32,
    temp: f32,
    tint: f32,
    fade: f32,
    /// Nén vùng sáng (0..1): giữ chi tiết da, cảm giác phim.
    roll: f32,
    lift: [f32; 3],
    gain: [f32; 3],
    /// Ám màu vùng tối / vùng sáng (a, b của OKLab).
    sh: [f32; 2],
    hi: [f32; 2],
    /// (xoay sắc độ, hệ số bão hoà) cho dải xanh lá và xanh dương.
    green: [f32; 2],
    blue: [f32; 2],
    mono: Option<[f32; 3]>,
    /// Hiệu ứng kèm theo: hạt phim, quầng sáng đỏ, tối góc, hào quang.
    pub fx: [f32; 4],
}

const D: Look = Look {
    id: "none", name: "Gốc", name_en: "", cat: "natural", exp: 0.0, con: 0.0, sat: 1.0, temp: 0.0, tint: 0.0, fade: 0.0, roll: 0.0,
    lift: [0.0; 3], gain: [1.0; 3], sh: [0.0; 2], hi: [0.0; 2], green: [0.0, 1.0], blue: [0.0, 1.0], mono: None, fx: [0.0; 4],
};

pub const CATEGORIES: &[(&str, &str)] = &[
    ("all", "Tất cả"), ("natural", "Tự nhiên"), ("korea", "Hàn Quốc"), ("film", "Phim nhựa"),
    ("cinema", "Điện ảnh"), ("retro", "Hoài cổ"), ("mono", "Đen trắng"), ("festive", "Lễ hội"),
];

pub static LOOKS: &[Look] = &[
    D,
    // --- Tự nhiên
    Look { id: "clear", name: "Trong Veo", cat: "natural", exp: 0.10, con: 0.10, sat: 1.05, roll: 0.35, blue: [0.0, 1.05], ..D },
    Look { id: "peach", name: "Đào Tơ", cat: "natural", exp: 0.10, con: 0.04, sat: 1.04, temp: 0.10, tint: 0.05, roll: 0.35, hi: [0.010, 0.008], ..D },
    Look { id: "milk", name: "Sữa Tươi", cat: "natural", exp: 0.20, con: -0.12, sat: 0.92, temp: 0.03, fade: 0.05, roll: 0.55, hi: [0.003, 0.004], fx: [0.0, 0.0, 0.0, 0.18], ..D },
    Look { id: "honey", name: "Mật Ong", cat: "natural", exp: 0.05, con: 0.10, sat: 1.04, temp: 0.17, roll: 0.35, hi: [0.004, 0.018], sh: [0.004, 0.004], ..D },
    Look { id: "mint", name: "Bạc Hà", cat: "natural", exp: 0.10, con: 0.02, sat: 0.95, temp: -0.12, tint: -0.05, roll: 0.4, sh: [-0.012, -0.002], ..D },
    // --- Hàn Quốc
    Look { id: "seoul", name: "Seoul", cat: "korea", exp: 0.16, con: -0.04, sat: 0.92, temp: -0.07, tint: 0.05, fade: 0.045, roll: 0.55, sh: [0.002, -0.010], green: [0.10, 0.75], fx: [0.0, 0.0, 0.0, 0.10], ..D },
    Look { id: "life4", name: "Buồng Trắng", cat: "korea", exp: 0.28, con: 0.08, sat: 0.94, temp: -0.03, tint: 0.03, roll: 0.70, hi: [0.002, -0.002], ..D },
    Look { id: "ulzzang", name: "Ulzzang", cat: "korea", exp: 0.18, con: -0.14, sat: 0.86, temp: 0.05, tint: 0.07, fade: 0.08, roll: 0.55, hi: [0.008, 0.002], sh: [0.004, -0.008], fx: [0.06, 0.0, 0.0, 0.16], ..D },
    Look { id: "sakura", name: "Anh Đào", cat: "korea", exp: 0.14, con: -0.05, sat: 0.98, temp: 0.01, tint: 0.14, fade: 0.04, roll: 0.5, hi: [0.016, 0.000], green: [0.05, 0.70], fx: [0.0, 0.0, 0.0, 0.12], ..D },
    Look { id: "hanriver", name: "Sông Hàn", cat: "korea", exp: 0.06, con: 0.06, sat: 0.94, temp: -0.16, fade: 0.03, roll: 0.4, sh: [-0.006, -0.018], hi: [0.004, 0.006], blue: [-0.10, 1.10], ..D },
    Look { id: "latte", name: "Latte", cat: "korea", exp: 0.05, con: 0.02, sat: 0.78, temp: 0.16, fade: 0.06, roll: 0.45, sh: [0.006, 0.012], hi: [0.003, 0.012], green: [-0.25, 0.60], ..D },
    // --- Phim nhựa
    Look { id: "portra", name: "Chân Dung 400", cat: "film", exp: 0.10, con: 0.06, sat: 0.94, temp: 0.06, fade: 0.035, roll: 0.60, sh: [-0.004, 0.004], hi: [0.006, 0.014], green: [-0.18, 0.80], blue: [-0.12, 0.85], fx: [0.16, 0.10, 0.0, 0.0], ..D },
    Look { id: "gold", name: "Vàng 200", cat: "film", exp: 0.06, con: 0.14, sat: 1.06, temp: 0.14, fade: 0.03, roll: 0.5, sh: [0.002, 0.012], hi: [0.004, 0.022], green: [-0.20, 0.90], fx: [0.22, 0.12, 0.05, 0.0], ..D },
    Look { id: "fuji", name: "Phú Sĩ", cat: "film", exp: 0.06, con: 0.08, sat: 0.98, temp: -0.05, tint: -0.05, fade: 0.04, roll: 0.5, sh: [-0.014, 0.000], hi: [0.004, 0.006], green: [0.14, 1.05], blue: [-0.10, 0.95], fx: [0.16, 0.05, 0.0, 0.0], ..D },
    Look { id: "tokyo", name: "Tokyo Đêm", cat: "film", exp: 0.02, con: 0.18, sat: 1.06, temp: -0.16, fade: 0.03, roll: 0.45, sh: [-0.016, -0.020], hi: [0.014, 0.008], fx: [0.24, 0.35, 0.10, 0.05], ..D },
    Look { id: "ektar", name: "Rực Rỡ 100", cat: "film", con: 0.20, sat: 1.22, temp: 0.03, roll: 0.45, blue: [-0.05, 1.12], green: [0.02, 1.05], fx: [0.08, 0.04, 0.0, 0.0], ..D },
    Look { id: "disposable", name: "Máy Dùng Một Lần", cat: "film", exp: 0.12, con: 0.24, sat: 1.08, temp: 0.08, fade: 0.06, roll: 0.35, lift: [0.004, 0.012, 0.014], hi: [0.004, 0.014], sh: [-0.010, 0.002], fx: [0.36, 0.22, 0.24, 0.0], ..D },
    // --- Điện ảnh
    Look { id: "teal", name: "Cam & Xanh", cat: "cinema", con: 0.18, sat: 1.04, roll: 0.5, sh: [-0.026, -0.022], hi: [0.012, 0.022], green: [0.25, 0.70], fx: [0.08, 0.06, 0.12, 0.0], ..D },
    Look { id: "moody", name: "Trầm Mặc", cat: "cinema", exp: -0.08, con: 0.16, sat: 0.80, temp: 0.04, fade: 0.05, roll: 0.5, sh: [-0.008, -0.006], hi: [0.004, 0.012], green: [-0.20, 0.55], fx: [0.12, 0.0, 0.20, 0.0], ..D },
    Look { id: "dune", name: "Sa Mạc", cat: "cinema", exp: 0.02, con: 0.14, sat: 0.82, temp: 0.20, roll: 0.55, sh: [0.004, 0.012], hi: [0.004, 0.026], blue: [0.0, 0.50], fx: [0.12, 0.05, 0.12, 0.0], ..D },
    Look { id: "neon", name: "Neon", cat: "cinema", exp: -0.02, con: 0.20, sat: 1.18, temp: -0.10, tint: 0.14, roll: 0.45, sh: [0.012, -0.040], hi: [0.016, -0.004], fx: [0.10, 0.30, 0.15, 0.12], ..D },
    // --- Hoài cổ
    Look { id: "y2k", name: "Y2K", cat: "retro", exp: 0.18, con: 0.26, sat: 1.10, temp: -0.12, tint: 0.04, roll: 0.15, lift: [0.0, 0.004, 0.014], blue: [0.05, 1.15], fx: [0.14, 0.0, 0.10, 0.14], ..D },
    Look { id: "polaroid", name: "Ảnh Lấy Liền", cat: "retro", exp: 0.12, con: -0.04, sat: 0.86, temp: 0.08, fade: 0.11, roll: 0.55, sh: [-0.012, -0.006], hi: [0.004, 0.018], fx: [0.16, 0.0, 0.14, 0.08], ..D },
    Look { id: "seventies", name: "Thập Niên 70", cat: "retro", exp: 0.04, con: 0.04, sat: 0.88, temp: 0.24, tint: 0.04, fade: 0.09, roll: 0.5, sh: [0.014, 0.010], hi: [0.006, 0.026], green: [-0.30, 0.65], fx: [0.26, 0.14, 0.18, 0.0], ..D },
    Look { id: "sepia", name: "Nâu Xưa", cat: "retro", con: 0.06, fade: 0.06, roll: 0.45, mono: Some([0.35, 0.50, 0.15]), sh: [0.014, 0.022], hi: [0.010, 0.034], fx: [0.24, 0.0, 0.22, 0.0], ..D },
    // --- Đen trắng
    Look { id: "mono", name: "Đen Trắng", cat: "mono", exp: 0.06, con: 0.12, roll: 0.45, mono: Some([0.42, 0.46, 0.12]), ..D },
    Look { id: "silver", name: "Bạc", cat: "mono", exp: 0.12, con: 0.30, roll: 0.5, mono: Some([0.52, 0.40, 0.08]), fx: [0.20, 0.0, 0.10, 0.0], ..D },
    Look { id: "noir", name: "Noir", cat: "mono", exp: -0.06, con: 0.46, roll: 0.4, mono: Some([0.40, 0.45, 0.15]), fx: [0.28, 0.0, 0.34, 0.0], ..D },
    Look { id: "softmono", name: "Sương Mờ", cat: "mono", exp: 0.20, con: -0.14, fade: 0.09, roll: 0.6, mono: Some([0.50, 0.42, 0.08]), hi: [0.001, 0.004], fx: [0.10, 0.0, 0.0, 0.26], ..D },
    // --- Lễ hội
    Look { id: "tet", name: "Xuân Đỏ", cat: "festive", exp: 0.08, con: 0.12, sat: 1.10, temp: 0.16, tint: 0.05, roll: 0.45, sh: [0.012, 0.004], hi: [0.006, 0.020], green: [-0.10, 0.85], fx: [0.0, 0.10, 0.0, 0.10], ..D },
    Look { id: "noel", name: "Giáng Sinh", cat: "festive", exp: 0.04, con: 0.12, sat: 1.04, temp: 0.08, roll: 0.5, sh: [-0.020, -0.004], hi: [0.010, 0.022], green: [0.12, 1.00], fx: [0.06, 0.20, 0.12, 0.14], ..D },
    Look { id: "lantern", name: "Đèn Lồng", cat: "festive", exp: 0.02, con: 0.12, sat: 1.0, temp: 0.24, roll: 0.55, sh: [0.012, -0.010], hi: [0.010, 0.034], fx: [0.06, 0.26, 0.16, 0.16], ..D },
    Look { id: "halloween", name: "Ma Mị", cat: "festive", exp: -0.08, con: 0.24, sat: 0.92, temp: 0.10, roll: 0.45, sh: [0.012, -0.034], hi: [0.006, 0.030], fx: [0.16, 0.12, 0.34, 0.0], ..D },
    Look { id: "party", name: "Tiệc Tùng", cat: "festive", exp: 0.08, con: 0.18, sat: 1.18, tint: 0.09, roll: 0.45, sh: [0.010, -0.026], hi: [0.012, 0.010], fx: [0.0, 0.24, 0.06, 0.16], ..D },
];

static EXTRA: RwLock<Vec<&'static Look>> = RwLock::new(Vec::new());

/// Bộ lọc đã tải, mới nhất trước.
pub fn set_extra(v: Vec<&'static Look>) {
    *EXTRA.write().unwrap() = v;
}
/// Gốc, rồi bộ lọc đã tải, rồi bộ có sẵn.
pub fn all() -> Vec<&'static Look> {
    let (first, rest) = LOOKS.split_at(1);
    first.iter().chain(EXTRA.read().unwrap().iter().copied()).chain(rest).collect()
}
pub fn find(id: &str) -> &'static Look {
    LOOKS.iter().find(|l| l.id == id).or_else(|| EXTRA.read().unwrap().iter().copied().find(|l| l.id == id)).unwrap_or(&LOOKS[0])
}

#[derive(serde::Deserialize)]
#[serde(default)]
struct Spec {
    cat: String,
    exp: f32,
    con: f32,
    sat: f32,
    temp: f32,
    tint: f32,
    fade: f32,
    roll: f32,
    lift: [f32; 3],
    gain: [f32; 3],
    sh: [f32; 2],
    hi: [f32; 2],
    green: [f32; 2],
    blue: [f32; 2],
    mono: Option<[f32; 3]>,
    fx: [f32; 4],
}
impl Default for Spec {
    fn default() -> Self {
        Self { cat: String::new(), exp: D.exp, con: D.con, sat: D.sat, temp: D.temp, tint: D.tint, fade: D.fade, roll: D.roll, lift: D.lift, gain: D.gain, sh: D.sh, hi: D.hi, green: D.green, blue: D.blue, mono: None, fx: D.fx }
    }
}

/// Dựng bộ lọc từ công thức JSON. Cùng nội dung luôn trả về cùng một địa chỉ, nên gọi lại không tốn thêm RAM.
pub fn parse(id: &str, name: &str, name_en: &str, spec: &serde_json::Value) -> Result<&'static Look> {
    static KNOWN: Mutex<Vec<(String, &'static Look)>> = Mutex::new(Vec::new());
    let key = format!("{id}\n{name}\n{name_en}\n{spec}");
    let mut known = KNOWN.lock().unwrap();
    if let Some(k) = known.iter().find(|k| k.0 == key) {
        return Ok(k.1);
    }
    let s: Spec = serde_json::from_value(spec.clone()).context("công thức màu sai định dạng")?;
    let Some(cat) = CATEGORIES.iter().find(|c| c.0 == s.cat && c.0 != "all") else { bail!("nhóm bộ lọc không có: {}", s.cat) };
    let ok = |v: &[f32], lo: f32, hi: f32| v.iter().all(|x| (lo..=hi).contains(x));
    ensure!(
        ok(&[s.exp, s.con, s.temp, s.tint], -0.6, 0.6) && ok(&[s.sat], 0.0, 2.0) && ok(&[s.fade, s.roll], 0.0, 1.0) && ok(&s.lift, -0.3, 0.3) && ok(&s.gain, 0.5, 1.5)
            && ok(&s.sh, -0.1, 0.1) && ok(&s.hi, -0.1, 0.1) && ok(&[s.green[0], s.blue[0]], -1.0, 1.0) && ok(&[s.green[1], s.blue[1]], 0.0, 2.0)
            && ok(&s.mono.unwrap_or_default(), -1.0, 2.0) && ok(&s.fx, 0.0, 1.0),
        "công thức màu vượt giới hạn"
    );
    let keep = |s: &str| -> &'static str { Box::leak(s.to_owned().into_boxed_str()) };
    let l: &'static Look = Box::leak(Box::new(Look {
        id: keep(id), name: keep(name), name_en: keep(name_en), cat: cat.0, exp: s.exp, con: s.con, sat: s.sat, temp: s.temp, tint: s.tint, fade: s.fade, roll: s.roll,
        lift: s.lift, gain: s.gain, sh: s.sh, hi: s.hi, green: s.green, blue: s.blue, mono: s.mono, fx: s.fx,
    }));
    known.push((key, l));
    Ok(l)
}

pub fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
pub fn to_srgb(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

pub fn oklab(c: [f32; 3]) -> [f32; 3] {
    let l = (0.41222147 * c[0] + 0.53633254 * c[1] + 0.05144599 * c[2]).max(0.0).cbrt();
    let m = (0.21190350 * c[0] + 0.68069955 * c[1] + 0.10739696 * c[2]).max(0.0).cbrt();
    let s = (0.08830246 * c[0] + 0.28171884 * c[1] + 0.62997870 * c[2]).max(0.0).cbrt();
    [
        0.21045426 * l + 0.79361779 * m - 0.00407205 * s,
        1.97799850 * l - 2.42859220 * m + 0.45059371 * s,
        0.02590404 * l + 0.78277177 * m - 0.80867577 * s,
    ]
}

pub fn oklab_inv(c: [f32; 3]) -> [f32; 3] {
    let l = (c[0] + 0.39633778 * c[1] + 0.21580376 * c[2]).powi(3);
    let m = (c[0] - 0.10556135 * c[1] - 0.06385417 * c[2]).powi(3);
    let s = (c[0] - 0.08948418 * c[1] - 1.29148554 * c[2]).powi(3);
    [
        4.07674166 * l - 3.30771159 * m + 0.23096993 * s,
        -1.26843800 * l + 2.60975740 * m - 0.34131940 * s,
        -0.00419609 * l - 0.70347614 * m + 1.70761470 * s,
    ]
}

fn hue_weight(h: f32, center: f32, width: f32) -> f32 {
    let mut d = (h - center).abs() % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d = std::f32::consts::TAU - d;
    }
    let t = (1.0 - d / width).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Look {
    /// sRGB 0..1 -> sRGB 0..1
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        if self.id == "none" {
            return rgb;
        }
        // 1. Cân bằng trắng + phơi sáng trong không gian tuyến tính.
        let wb = [1.0 + 0.22 * self.temp + 0.06 * self.tint, 1.0 - 0.10 * self.tint, 1.0 - 0.30 * self.temp + 0.06 * self.tint];
        let e = (self.exp * 1.6).exp2();
        let mut c: [f32; 3] = std::array::from_fn(|i| to_linear(rgb[i]) * wb[i] * e * self.gain[i]);
        if let Some(m) = self.mono {
            c = [m[0] * c[0] + m[1] * c[1] + m[2] * c[2]; 3];
        }
        // 2. Nén vùng sáng rồi đường cong chữ S.
        let c = c.map(|v| {
            let v = to_srgb(v.max(0.0));
            // Nén trơn phần trên 0.6 về 1.0 thay vì cắt cụt.
            let k = 0.92 - 0.42 * self.roll;
            let v = if v > k { k + (1.0 - k) * (1.0 - (-(v - k) / (1.0 - k)).exp()) / (1.0 - (-(1.0f32 * e.max(1.0) - k) / (1.0 - k)).exp()).max(0.6) } else { v };
            let v = v.clamp(0.0, 1.0);
            let s = v * v * (3.0 - 2.0 * v);
            if self.con >= 0.0 { v + (s - v) * self.con * 1.6 } else { v + (0.5 + (v - 0.5) * 0.7 - v) * -self.con * 1.6 }
        });
        let c: [f32; 3] = std::array::from_fn(|i| (c[i] + self.lift[i] * (1.0 - c[i])).clamp(0.0, 1.0));
        // 3. Sắc độ trong OKLab.
        let mut lab = oklab(c.map(to_linear));
        if self.mono.is_some() {
            lab[1] = 0.0;
            lab[2] = 0.0;
        }
        let (mut ch, mut h) = (lab[1].hypot(lab[2]), lab[2].atan2(lab[1]));
        let (g, b) = (hue_weight(h, 2.45, 0.85), hue_weight(h, -1.75, 0.95));
        h += g * self.green[0] + b * self.blue[0];
        ch *= self.sat * (1.0 + g * (self.green[1] - 1.0)) * (1.0 + b * (self.blue[1] - 1.0));
        // Bảo vệ da: sắc cam-hồng ở độ rực của da (0.09-0.2) không được bị đẩy thành cam gắt;
        // đỏ/cam rực thật sự (áo, hoa) nằm ngoài dải nên giữ nguyên.
        if self.mono.is_none() && ch > 0.092 {
            let t = ((ch - 0.15) / 0.08).clamp(0.0, 1.0);
            ch -= hue_weight(h, 0.80, 0.75) * 0.5 * (ch - 0.092) * (1.0 - t * t * (3.0 - 2.0 * t));
        }
        // 4. Ám màu tách vùng sáng/tối; hai đầu mút giữ trung tính.
        let l = lab[0].clamp(0.0, 1.0);
        let (ws, wh) = ((1.0 - l).powf(1.4) * (l * 5.0).min(1.0), l.powf(1.4) * ((1.02 - l) * 6.0).clamp(0.0, 1.0));
        let a = ch * h.cos() + self.sh[0] * ws * 1.5 + self.hi[0] * wh;
        let b = ch * h.sin() + self.sh[1] * ws * 1.5 + self.hi[1] * wh;
        let l = l * (1.0 - self.fade) + self.fade * (0.55 + 0.45 * l);
        // 5. Về sRGB, giảm sắc độ dần nếu vượt gam màu (không bệt màu).
        let mut k = 1.0f32;
        for _ in 0..12 {
            let o = oklab_inv([l, a * k, b * k]);
            if o.iter().all(|v| (-0.002..=1.002).contains(v)) {
                break;
            }
            k *= 0.93;
        }
        oklab_inv([l, a * k, b * k]).map(|v| to_srgb(v.clamp(0.0, 1.0)))
    }

    pub fn label(&self) -> &'static str {
        if self.name_en.is_empty() { crate::lang::tr(self.name) } else { crate::lang::pick(self.name, self.name_en) }
    }

    /// Kiểm chất lượng: thang xám phải tăng đều, da phải vẫn là màu da (trừ đen trắng).
    pub fn check(&self) -> Result<(), String> {
        let mut prev = -1.0;
        for i in 0..=64 {
            let v = i as f32 / 64.0;
            let o = self.apply([v; 3]);
            if !o.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)) {
                return Err(format!("màu ngoài khoảng tại {v}"));
            }
            let y = oklab(o.map(to_linear))[0];
            if y < prev - 1e-3 {
                return Err(format!("thang xám đảo sáng tại {v:.2}: {y:.3} < {prev:.3}"));
            }
            prev = y;
        }
        for s in [[0.91, 0.76, 0.66], [0.78, 0.58, 0.46], [0.48, 0.32, 0.24]].iter().filter(|_| self.mono.is_none()) {
            let (a, b) = (oklab(s.map(to_linear)), oklab(self.apply(*s).map(to_linear)));
            let d = (b[2].atan2(b[1]) - a[2].atan2(a[1])).abs();
            if d >= 0.45 {
                return Err(format!("lệch sắc da {d:.2} rad"));
            }
        }
        Ok(())
    }

    /// LUT RGBA8 33³, thứ tự r nhanh nhất.
    pub fn bake(&self) -> Vec<half::f16> {
        let n = (LUT_N - 1) as f32;
        let mut v = Vec::with_capacity(LUT_N.pow(3) * 4);
        for b in 0..LUT_N {
            for g in 0..LUT_N {
                for r in 0..LUT_N {
                    let o = self.apply([r as f32 / n, g as f32 / n, b as f32 / n]);
                    v.extend(o.map(half::f16::from_f32));
                    v.push(half::f16::ONE);
                }
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_sane() {
        for l in LOOKS {
            assert_eq!(LOOKS.iter().filter(|o| o.id == l.id).count(), 1);
            assert!(CATEGORIES.iter().any(|c| c.0 == l.cat), "{}", l.id);
            l.check().unwrap_or_else(|e| panic!("{}: {e}", l.id));
        }
    }

    #[test]
    fn đọc_công_thức_từ_json() {
        let j = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        let l = parse("kem", "Kem", "Cream", &j(r#"{"cat":"korea","exp":0.1,"green":[0.1,0.8]}"#)).unwrap();
        assert_eq!((l.exp, l.sat, l.green, l.gain, l.cat), (0.1, 1.0, [0.1, 0.8], [1.0; 3], "korea"));
        assert!(std::ptr::eq(l, parse("kem", "Kem", "Cream", &j(r#"{"cat":"korea","exp":0.1,"green":[0.1,0.8]}"#)).unwrap()), "không rò thêm RAM");
        for bad in [r#"{"cat":"x"}"#, r#"{"exp":0.1}"#, r#"{"cat":"all"}"#, r#"{"cat":"korea","exp":9}"#, r#"{"cat":"korea","exp":1e99}"#, r#"{"cat":"korea","fx":[0]}"#, "[]"] {
            assert!(parse("x", "X", "X", &j(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn oklab_roundtrip() {
        let c = [0.2, 0.5, 0.8];
        let r = oklab_inv(oklab(c));
        assert!((0..3).all(|i| (c[i] - r[i]).abs() < 1e-3));
    }
}
