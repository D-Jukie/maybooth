//! Tự chỉnh theo môi trường: đọc ánh sáng + sắc màu của cảnh (và da người trong khung) rồi tính
//! bù sáng, cân bằng trắng, tương phản, khử nhiễu. Chạy trên ảnh thu nhỏ 64×36 nên gần như miễn phí.
use crate::ai::Face;
use crate::filters::{oklab, to_linear};
use crate::frame::Frame;
use crate::params::{P, Params};

const W: usize = 64;
const H: usize = 36;
/// Các điểm da phẳng, ít bóng: hai má, trán, sống mũi.
const SKIN: [usize; 8] = [50, 280, 205, 425, 151, 9, 101, 330];

/// Mức chỉnh đầy đủ (ứng với thanh trượt 100). Mặc định = không chỉnh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// Bù sáng (EV).
    pub ev: f32,
    /// Hệ số cân bằng trắng trong không gian tuyến tính, giữ nguyên độ sáng.
    pub wb: [f32; 3],
    pub contrast: f32,
    pub shadows: f32,
    pub highlights: f32,
    pub denoise: f32,
    pub vibrance: f32,
    pub light: Light,
    pub cast: Cast,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Good,
    Dim,
    Dark,
    Backlit,
    Harsh,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    None,
    Yellow,
    Blue,
    Green,
    Pink,
}

impl Default for Tone {
    fn default() -> Self {
        Self { ev: 0.0, wb: [1.0; 3], contrast: 0.0, shadows: 0.0, highlights: 0.0, denoise: 0.0, vibrance: 0.0, light: Light::Good, cast: Cast::None }
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn lum(c: [f32; 3]) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

impl Tone {
    pub fn analyze(f: &Frame, faces: &[Face]) -> Self {
        let mut buf = Vec::new();
        f.stretch([W, H], &mut buf);
        let px: Vec<[f32; 3]> = buf.chunks_exact(3).map(|c| [to_linear(c[0]), to_linear(c[1]), to_linear(c[2])]).collect();
        // Màu da từng người, lấy trung vị để tóc mái, kính, bóng loá không làm lệch.
        let mut skin: Vec<([f32; 3], f32)> = Vec::new();
        for x in faces {
            let mut s: Vec<[f32; 3]> = SKIN.iter().map(|i| f.sample(x.pts[*i][0], x.pts[*i][1]).map(to_linear)).collect();
            s.sort_by(|a, b| lum(*a).total_cmp(&lum(*b)));
            let m = std::array::from_fn(|k| s[2..6].iter().map(|c| c[k]).sum::<f32>() / 4.0);
            skin.push((m, crate::ai::face_width(&x.pts)));
        }
        let ws: f32 = skin.iter().map(|s| s.1).sum();
        let skin = (ws > 0.0).then(|| std::array::from_fn(|k| skin.iter().map(|s| s.0[k] * s.1).sum::<f32>() / ws));
        Self::from_pixels(&px, skin)
    }

    /// `px`: màu tuyến tính của cảnh; `skin`: màu da trung bình (tuyến tính).
    pub fn from_pixels(px: &[[f32; 3]], skin: Option<[f32; 3]>) -> Self {
        let mut l: Vec<f32> = px.iter().map(|c| lum(*c)).collect();
        let key = (l.iter().map(|v| (v + 0.002).ln()).sum::<f32>() / l.len().max(1) as f32).exp();
        l.sort_by(f32::total_cmp);
        let q = |p: f32| l[((l.len() - 1) as f32 * p) as usize];
        let (lo, mid, hi) = (q(0.05), q(0.5), q(0.95));
        let clipped = l.iter().filter(|v| **v > 0.92).count() as f32 / l.len() as f32;

        // --- Sáng: kéo một phần về mức chuẩn, không ép mọi cảnh (và mọi tông da) về một mức.
        let dim = smooth(0.11, 0.025, key);
        let mut ev = ((0.17 / key).log2() * (0.5 + 0.25 * dim)).clamp(-0.7, 2.2);
        let face = skin.map(lum);
        let mut backlit = 0.0;
        if let Some(y) = face {
            // Mặt tối hơn hẳn cảnh = ngược sáng; mặt tối đều cùng cảnh = da tối tự nhiên hoặc phòng tối.
            backlit = smooth(0.6, 2.2, ((mid.max(key) + 0.01) / (y + 0.01)).log2());
            let want = (0.20 / y.max(0.004)).log2();
            let by_face = if want > 0.0 { want * (0.40 + 0.35 * dim + 0.3 * backlit * (1.0 - dim)) } else { (want + 1.0).min(0.0) * 0.6 };
            ev = ev * 0.45 + by_face.clamp(-0.9, 2.2) * 0.55;
            // Mặt không được cháy sáng.
            ev = ev.min((0.62 / y.max(0.004)).log2().max(0.0));
        }
        // Vùng sáng sẵn thì đừng đẩy thêm cho cháy: chừa phần đó cho "vùng tối".
        let head = (0.95 / hi.max(0.02)).log2().max(0.0);
        let over = (ev - head - 0.5).max(0.0);
        ev -= over * 0.6;

        // --- Cân bằng trắng: nguồn sáng ước lượng từ vùng ít màu + màu da phải nằm trong dải da thật.
        // Hai lượt: lượt đầu lấy trung bình thô, lượt sau chỉ giữ vật gần trung tính DƯỚI ánh sáng đó,
        // nên phòng đèn vàng đậm vẫn đo được. Bỏ qua vùng cùng màu da để khuôn mặt to không bị coi là ánh vàng.
        let chroma = |c: [f32; 3]| {
            let y = lum(c).max(1e-4);
            [(c[0] / y).max(0.02).ln(), (c[2] / y).max(0.02).ln()]
        };
        let skin_c = skin.map(chroma);
        let usable: Vec<([f32; 2], f32)> = px
            .iter()
            .filter(|c| c[0].max(c[1]).max(c[2]) < 0.93 && lum(**c) > 0.006)
            .map(|c| {
                let k = chroma(*c);
                let near_skin = skin_c.map_or(0.0, |s| 1.0 - smooth(0.12, 0.4, (k[0] - s[0]).hypot((k[1] - s[1]) * 0.6)));
                (k, lum(*c).sqrt() * (1.0 - 0.9 * near_skin))
            })
            .collect();
        let (mut est, mut wsum) = ([0.0f32; 2], 0.0f32);
        for pass in 0..3 {
            let (mut acc, mut ws) = ([0.0f32; 2], 0.0f32);
            for (k, w0) in &usable {
                let d = (k[0] - est[0]).hypot((k[1] - est[1]) * 0.6);
                let w = w0 * if pass == 0 { 1.0 } else { 1.0 - smooth(0.15, 0.7, d) };
                acc[0] += k[0] * w;
                acc[1] += k[1] * w;
                ws += w;
            }
            if ws > 0.0 {
                est = [acc[0] / ws, acc[1] / ws];
            }
            wsum = ws;
        }
        let conf = (wsum / px.len() as f32 / 0.10).clamp(0.0, 1.0);
        let light: [f32; 3] = {
            let (a, b) = (est[0].exp(), est[1].exp());
            [a, ((1.0 - 0.2126 * a - 0.0722 * b) / 0.7152).max(0.1), b]
        };
        let gains = |t: f32, g: f32| {
            let v = [(0.45 * t + 0.10 * g).exp(), (-0.20 * g).exp(), (-0.75 * t + 0.10 * g).exp()];
            let y = lum(v);
            v.map(|x| x / y)
        };
        let mut best = (f32::MAX, 0.0, 0.0);
        for i in -14..=14 {
            for j in -8..=8 {
                let (t, g) = (i as f32 / 14.0, j as f32 / 8.0);
                let k = gains(t, g);
                let n = oklab(std::array::from_fn(|c| light[c] * k[c] * 0.4));
                let mut cost = conf * (n[1] * n[1] + n[2] * n[2]) * 200.0 + 0.10 * (t * t + 1.6 * g * g);
                if let Some(s) = skin {
                    // Da người mọi tông màu tụ quanh góc sắc ~48° trong OKLab khi cân bằng trắng đúng.
                    let a = oklab(std::array::from_fn(|c| (s[c] * k[c]).max(1e-4)));
                    let hue = a[2].atan2(a[1]).to_degrees();
                    let off = ((hue - 50.0).abs() - 9.0).max(0.0) / 20.0;
                    let c = a[1].hypot(a[2]) / a[0].max(0.05);
                    let far = (c - 0.24).max(0.0) / 0.10 + (0.05 - c).max(0.0) / 0.05;
                    cost += off * off * 1.1 + far * far * 0.5;
                }
                if cost < best.0 {
                    best = (cost, t, g);
                }
            }
        }
        let (t, g) = (best.1, best.2);

        // --- Tương phản, vùng sáng/tối, nhiễu
        let gain = ev.exp2();
        let spread = ((hi * gain + 0.01) / (lo * gain + 0.01)).log2();
        let flat = 1.0 - smooth(2.2, 4.2, spread);
        let hard = smooth(5.6, 7.5, spread);
        let dark = smooth(0.06, 0.012, key);
        let light_kind = if backlit > 0.55 {
            Light::Backlit
        } else if key < 0.022 {
            Light::Dark
        } else if key < 0.065 {
            Light::Dim
        } else if clipped > 0.16 || hard > 0.8 && clipped > 0.05 {
            Light::Harsh
        } else {
            Light::Good
        };
        let cast = if t < -0.24 && t.abs() >= g.abs() {
            Cast::Yellow
        } else if t > 0.24 && t.abs() >= g.abs() {
            Cast::Blue
        } else if g > 0.3 {
            Cast::Green
        } else if g < -0.3 {
            Cast::Pink
        } else {
            Cast::None
        };
        Self {
            ev,
            wb: gains(t, g),
            contrast: 0.30 * flat - 0.14 * hard,
            shadows: (0.45 * hard + 0.5 * backlit + over * 0.5).min(0.8),
            highlights: -(0.35 * hard + 1.6 * clipped + 0.25 * ev.max(0.0)).min(0.7),
            denoise: (0.75 * dark + 0.22 * ev.max(0.0)).min(0.9),
            vibrance: 0.14 + 0.10 * flat,
            light: light_kind,
            cast,
        }
    }

    /// Đổi từ từ để hình không nhấp nháy khi người đi qua lại; nhãn lấy theo lần đo mới nhất.
    pub fn ease(&mut self, to: &Self, k: f32) {
        let l = |a: &mut f32, b: f32| *a += (b - *a) * k;
        l(&mut self.ev, to.ev);
        (0..3).for_each(|i| l(&mut self.wb[i], to.wb[i]));
        l(&mut self.contrast, to.contrast);
        l(&mut self.shadows, to.shadows);
        l(&mut self.highlights, to.highlights);
        l(&mut self.denoise, to.denoise);
        l(&mut self.vibrance, to.vibrance);
        (self.light, self.cast) = (to.light, to.cast);
    }

    /// Cộng phần tự chỉnh vào thông số của người dùng. Trả về hệ số cân bằng trắng.
    pub fn apply(&self, p: &mut Params) -> [f32; 3] {
        let s = p.get(P::AUTO);
        if s <= 0.0 {
            return [1.0; 3];
        }
        let mut add = |k: P, v: f32| {
            let min = crate::params::DEFS[k as usize].min;
            let o = &mut p.0[k as usize];
            *o = (*o + v * s * 100.0).clamp(min, 100.0);
        };
        add(P::EXPOSURE, self.ev / 1.4); // thanh "Phơi sáng" 100 = 1,4 EV
        add(P::CONTRAST, self.contrast);
        add(P::SHADOW, self.shadows + (self.ev - 1.4).max(0.0) * 0.7);
        add(P::HIGHLIGHT, self.highlights);
        add(P::DENOISE, self.denoise);
        add(P::VIBRANCE, self.vibrance);
        self.wb.map(|w| w.max(0.05).powf(s))
    }

    pub fn note(&self) -> String {
        let l = match self.light {
            Light::Good => "Ánh sáng tốt",
            Light::Dim => "Ánh sáng hơi yếu",
            Light::Dark => "Ánh sáng yếu, nên bật thêm đèn",
            Light::Backlit => "Ngược sáng, nên quay mặt về phía đèn",
            Light::Harsh => "Ánh sáng gắt",
        };
        let c = match self.cast {
            Cast::None => return crate::lang::tr(l).to_owned(),
            Cast::Yellow => "ám vàng",
            Cast::Blue => "ám xanh",
            Cast::Green => "ám lục",
            Cast::Pink => "ám hồng",
        };
        format!("{} · {}", crate::lang::tr(l), crate::lang::tr(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(gain: f32, tint: [f32; 3]) -> Vec<[f32; 3]> {
        // Phòng xám nhiều mức sáng, thêm ít vật có màu.
        (0..W * H)
            .map(|i| {
                let v = 0.03 + 0.6 * ((i * 37 % 101) as f32 / 100.0).powi(2);
                let c = if i % 9 == 0 { [v, v * 0.4, v * 0.3] } else { [v; 3] };
                std::array::from_fn(|k| c[k] * tint[k] * gain)
            })
            .collect()
    }
    const SKIN_REF: [f32; 3] = [0.42, 0.245, 0.165];
    fn lit(tint: [f32; 3], g: f32) -> Option<[f32; 3]> {
        Some(std::array::from_fn(|k| SKIN_REF[k] * tint[k] * g))
    }

    #[test]
    fn good_light_is_left_almost_alone() {
        let t = Tone::from_pixels(&scene(1.0, [1.0; 3]), lit([1.0; 3], 1.0));
        assert!(t.ev.abs() < 0.35, "{t:?}");
        assert!(t.wb.iter().all(|w| (w - 1.0).abs() < 0.08), "{t:?}");
        assert_eq!((t.light, t.cast), (Light::Good, Cast::None));
    }

    #[test]
    fn dark_room_is_lifted_not_blown() {
        let t = Tone::from_pixels(&scene(0.12, [1.0; 3]), lit([1.0; 3], 0.12));
        assert!(t.ev > 0.7 && 0.66 * 0.12 * t.ev.exp2() < 0.75 && t.denoise > 0.2, "{t:?}");
        assert!(matches!(t.light, Light::Dim | Light::Dark), "{t:?}");
    }

    #[test]
    fn casts_are_reduced() {
        for (tint, cast) in [([1.35, 1.0, 0.5], Cast::Yellow), ([0.75, 1.0, 1.5], Cast::Blue)] {
            let t = Tone::from_pixels(&scene(1.0, tint), lit(tint, 1.0));
            assert_eq!(t.cast, cast, "{t:?}");
            let dev = |w: [f32; 3]| (tint[0] * w[0] / (tint[2] * w[2])).ln().abs();
            assert!(dev(t.wb) < 0.55 * dev([1.0; 3]), "{t:?}");
        }
    }

    #[test]
    fn dark_skin_is_not_forced_light() {
        // Da tối trong phòng đủ sáng: không kéo sáng quá nửa EV.
        let t = Tone::from_pixels(&scene(1.0, [1.0; 3]), Some([0.11, 0.06, 0.04]));
        assert!(t.ev < 0.95, "{t:?}");
        let light = Tone::from_pixels(&scene(1.0, [1.0; 3]), lit([1.0; 3], 1.0));
        assert!(0.063 * t.ev.exp2() < 0.5 * 0.28 * light.ev.exp2(), "da tối vẫn phải tối hơn da sáng");
    }

    #[test]
    fn strength_zero_changes_nothing_and_black_frame_is_finite() {
        let mut p = Params::neutral();
        let t = Tone::from_pixels(&vec![[0.0; 3]; W * H], None);
        assert_eq!(t.apply(&mut p), [1.0; 3]);
        assert_eq!(p, Params::neutral());
        p.set("auto_env", 100.0);
        assert!(t.apply(&mut p).iter().all(|v| v.is_finite()) && p.0.iter().all(|v| v.is_finite()));
    }
}
