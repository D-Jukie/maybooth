//! Danh mục thông số chỉnh ảnh. UI vẽ thanh trượt theo bảng này; shader đọc theo thứ tự này.

pub struct ParamDef {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub min: f32,
    /// Giá trị "trung tính" (đặt lại).
    pub neutral: f32,
    /// Giá trị của nút "Đẹp tự động".
    pub auto: f32,
}

macro_rules! params {
    ($($id:ident $key:literal $label:literal $group:literal $min:literal $neutral:literal $auto:literal;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(usize)]
        pub enum P { $($id),* }
        pub const DEFS: &[ParamDef] = &[$(ParamDef { key: $key, label: $label, group: $group, min: $min, neutral: $neutral, auto: $auto }),*];
        /// Hằng số chỉ mục cho WGSL, sinh từ cùng một bảng nên không bao giờ lệch.
        pub fn wgsl_consts() -> String {
            let mut s = String::new();
            $( s.push_str(&format!("const P_{}: u32 = {}u;\n", stringify!($id), P::$id as usize)); )*
            s
        }
    };
}

params! {
    SMOOTH    "smooth"    "Mịn da"            "skin"   0.0 0.0 48.0;
    BLEMISH   "blemish"   "Mờ khuyết điểm"    "skin"   0.0 0.0 45.0;
    TEXTURE   "texture"   "Giữ kết cấu da"    "skin"   0.0 50.0 50.0;
    EVEN      "even"      "Đều màu da"        "skin"   0.0 0.0 35.0;
    WHITEN    "whiten"    "Trắng sáng"        "skin"   0.0 0.0 22.0;
    ROSY      "rosy"      "Hồng hào"          "skin"   0.0 0.0 14.0;
    UNDEREYE  "undereye"  "Giảm quầng thâm"   "skin"   0.0 0.0 40.0;

    SLIM      "slim"      "Thon mặt"          "shape"  0.0 0.0 24.0;
    SMALL     "small"     "Mặt nhỏ"           "shape"  0.0 0.0 10.0;
    JAW       "jaw"       "Gọn hàm"           "shape"  0.0 0.0 14.0;
    CHIN      "chin"      "Cằm"               "shape"  -100.0 0.0 0.0;
    FOREHEAD  "forehead"  "Trán"              "shape"  -100.0 0.0 0.0;
    EYES      "eyes"      "Mắt to"            "shape"  0.0 0.0 22.0;
    NOSE      "nose"      "Mũi thon"          "shape"  0.0 0.0 14.0;
    MOUTH     "mouth"     "Khuôn miệng"       "shape"  -100.0 0.0 0.0;

    LIP       "lip"       "Son môi"           "makeup" 0.0 0.0 18.0;
    BLUSH     "blush"     "Má hồng"           "makeup" 0.0 0.0 16.0;
    BROW      "brow"      "Lông mày"          "makeup" 0.0 0.0 12.0;
    CONTOUR   "contour"   "Tạo khối"          "makeup" 0.0 0.0 14.0;
    EYELIGHT  "eyelight"  "Mắt sáng"          "makeup" 0.0 0.0 30.0;
    TEETH     "teeth"     "Răng trắng"        "makeup" 0.0 0.0 35.0;

    AUTO      "auto_env"  "Mức tự chỉnh" "color" 0.0 0.0 60.0;
    EXPOSURE  "exposure"  "Phơi sáng"         "color"  -100.0 0.0 0.0;
    CONTRAST  "contrast"  "Tương phản"        "color"  -100.0 0.0 0.0;
    HIGHLIGHT "highlights" "Vùng sáng"        "color"  -100.0 0.0 -10.0;
    SHADOW    "shadows"   "Vùng tối"          "color"  -100.0 0.0 12.0;
    TEMP      "temp"      "Nhiệt độ màu"      "color"  -100.0 0.0 0.0;
    TINT      "tint"      "Sắc thái"          "color"  -100.0 0.0 0.0;
    VIBRANCE  "vibrance"  "Độ rực"            "color"  -100.0 0.0 8.0;
    SATURATION "saturation" "Bão hoà"         "color"  -100.0 0.0 0.0;
    FADE      "fade"      "Phai màu"          "color"  0.0 0.0 0.0;

    SHARPEN   "sharpen"   "Làm nét"           "detail" 0.0 0.0 28.0;
    CLARITY   "clarity"   "Độ trong"          "detail" -100.0 0.0 0.0;
    DENOISE   "denoise"   "Khử nhiễu"         "detail" 0.0 0.0 35.0;
    SOFT      "soft"      "Làm mờ"            "detail" 0.0 0.0 0.0;
    GLOW      "glow"      "Hào quang mềm"     "detail" 0.0 0.0 8.0;
    GRAIN     "grain"     "Hạt phim"          "detail" 0.0 0.0 0.0;
    VIGNETTE  "vignette"  "Tối góc"           "detail" 0.0 0.0 0.0;

    FOCUS     "focus"     "Lấy nét theo người" "background" 0.0 0.0 45.0;
    BGBLUR    "bg_blur"   "Xoá phông"         "background" 0.0 0.0 0.0;
    BGDIM     "bg_dim"    "Độ sáng nền"       "background" -100.0 0.0 0.0;
    BGSAT     "bg_sat"    "Màu nền"           "background" -100.0 0.0 0.0;
}

pub const COUNT: usize = DEFS.len();

#[derive(Clone, Debug, PartialEq)]
pub struct Params(pub [f32; COUNT]);

impl Params {
    pub fn neutral() -> Self {
        Self(std::array::from_fn(|i| DEFS[i].neutral))
    }
    pub fn auto() -> Self {
        Self(std::array::from_fn(|i| DEFS[i].auto))
    }
    pub fn get(&self, p: P) -> f32 {
        self.0[p as usize] / 100.0
    }
    pub fn set(&mut self, key: &str, v: f32) -> bool {
        match DEFS.iter().position(|d| d.key == key) {
            Some(i) if v.is_finite() => {
                self.0[i] = v.clamp(DEFS[i].min, 100.0);
                true
            }
            _ => false,
        }
    }
    /// Màu tự động có công tắc riêng nên "Đặt lại" và "Đẹp tự động" không đụng tới.
    pub fn reset_group(&mut self, group: &str) {
        for (i, d) in DEFS.iter().enumerate() {
            if d.group == group && i != P::AUTO as usize {
                self.0[i] = d.neutral;
            }
        }
    }
    /// "Đẹp tự động" chỉ chạm nhóm làm đẹp + ánh sáng nhẹ, giữ nguyên nền do người dùng chọn.
    pub fn apply_auto(&mut self) {
        for (i, d) in DEFS.iter().enumerate() {
            if d.group != "background" && i != P::AUTO as usize {
                self.0[i] = d.auto;
            }
        }
    }
}

/// Màu son (sRGB).
pub const LIP_COLORS: &[[u8; 3]] = &[
    [0xd9, 0x5a, 0x6e], // hồng đất
    [0xc4, 0x26, 0x3e], // đỏ cherry
    [0xe8, 0x5d, 0x4a], // cam san hô
    [0xb0, 0x4a, 0x4c], // đỏ gạch
    [0xe8, 0x7f, 0x9c], // hồng baby
    [0x8e, 0x2f, 0x45], // rượu vang
    [0xb8, 0x6b, 0x60], // nude
];

/// Màu nền thay thế (chỉ mục 0 = nền gốc).
pub const BG_COLORS: &[[u8; 3]] = &[
    [0, 0, 0],
    [0xf4, 0xf1, 0xec], // trắng ngà
    [0xf6, 0xd3, 0xdc], // hồng phấn
    [0xcf, 0xe3, 0xf2], // xanh trời
    [0xd8, 0xe8, 0xd3], // xanh bạc hà
    [0xf5, 0xe3, 0xb8], // vàng bơ
    [0xdc, 0xd3, 0xee], // tím oải hương
    [0xb3, 0x1b, 0x2c], // đỏ Tết
    [0x2b, 0x2b, 0x30], // than
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_unique_and_in_range() {
        for (i, d) in DEFS.iter().enumerate() {
            assert!(DEFS[i + 1..].iter().all(|e| e.key != d.key), "{}", d.key);
            assert!(d.auto >= d.min && d.auto <= 100.0 && d.neutral >= d.min);
        }
    }
    #[test]
    fn rejects_bad_values() {
        let mut p = Params::neutral();
        assert!(!p.set("smooth", f32::NAN) && !p.set("khong-co", 1.0));
        assert!(p.set("smooth", 900.0) && p.get(P::SMOOTH) == 1.0);
        assert!(p.set("chin", -900.0) && p.get(P::CHIN) == -1.0);
    }
}
