//! Gợi ý tạo dáng: chọn dáng hợp với số người và khoảng cách đang đứng, rồi hướng dẫn khớp vào hình.
use crate::lang::{pick, tr, trf};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Framing {
    Close,
    Half,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Pose {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_en: String,
    pub people: usize,
    pub framing: Framing,
    pub tip: String,
    #[serde(default)]
    pub tip_en: String,
    /// Từng khuôn mặt: tâm x, y, bề rộng (0..1 theo khung dáng vuông), độ nghiêng.
    pub heads: Vec<[f32; 4]>,
    /// Thư mục riêng nếu tải từ thư viện hiệu ứng; None = có sẵn trong assets/poses.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
}

impl Pose {
    pub fn label(&self) -> &str {
        pick(&self.name, &self.name_en)
    }
    pub fn advice(&self) -> &str {
        pick(&self.tip, &self.tip_en)
    }
    /// Đường dẫn cho `Composer::raster`.
    pub fn thumb(&self) -> PathBuf {
        self.dir.as_ref().map_or_else(|| format!("poses/thumbs/{}.svg", self.id).into(), |d| d.join("thumb.svg"))
    }
    pub fn guide(&self) -> PathBuf {
        self.dir.as_ref().map_or_else(|| format!("poses/guides/{}.svg", self.id).into(), |d| d.join("guide.svg"))
    }
    pub fn valid(&self) -> bool {
        (1..=6).contains(&self.people) && self.heads.len() == self.people && self.heads.iter().all(|h| h[..3].iter().all(|v| (0.0..=1.0).contains(v)) && h[2] > 0.02 && h[3].abs() <= 90.0)
    }
}

pub fn load(assets: &Path) -> Vec<Pose> {
    let v: Vec<Pose> = std::fs::read_to_string(assets.join("poses/index.json")).ok().and_then(|s| serde_json::from_str(&s).map_err(|e| eprintln!("poses/index.json: {e}")).ok()).unwrap_or_default();
    v.into_iter().filter(Pose::valid).collect()
}

/// Đổi mặt từ toạ độ khung hình (chia cho chiều cao) sang khung dáng vuông đặt sát đáy, giữa ô ảnh.
/// `aspect`: tỉ lệ khung hình; `slot`: tỉ lệ ô ảnh.
pub fn to_guide(heads: &[[f32; 4]], aspect: f32, slot: f32) -> Vec<[f32; 4]> {
    let (cw, ch) = if aspect > slot { (slot, 1.0) } else { (aspect, aspect / slot) };
    let s = cw.min(ch).max(1e-3);
    let (x0, y0) = (aspect * 0.5 - s * 0.5, 0.5 + ch * 0.5 - s);
    heads.iter().map(|h| [(h[0] - x0) / s, (h[1] - y0) / s, h[2] / s, h[3]]).collect()
}

/// Mức khớp 0..1 và lời nhắc quan trọng nhất ("" = đã ổn). `heads` ở toạ độ khung dáng.
pub fn judge(p: &Pose, heads: &[[f32; 4]], mirrored: bool) -> (f32, String) {
    let n = heads.len();
    if n == 0 {
        return (0.0, tr("Hãy bước vào khung hình").into());
    }
    if n < p.people {
        return (0.0, trf("Dáng này cần thêm {} người", &[&(p.people - n)]));
    }
    if n > p.people {
        return (0.0, trf("Dáng này dành cho {} người", &[&p.people]));
    }
    // Ghép người với vị trí sao cho tổng quãng đường ngắn nhất (tối đa 6 người nên duyệt hết được).
    let pairs = assign(&p.heads, heads);
    let k = n as f32;
    let mean = |f: &dyn Fn(&[f32; 4], &[f32; 4]) -> f32| pairs.iter().map(|(t, h)| f(t, h)).sum::<f32>() / k;
    let size = mean(&|t, _| t[2]);
    let ratio = mean(&|t, h| (h[2] / t[2]).ln()).exp();
    let dx = mean(&|t, h| h[0] - t[0]) / size;
    let dy = mean(&|t, h| h[1] - t[1]) / size;
    // Khoảng cách giữa mọi người so với mẫu, sau khi bỏ phần lệch chung.
    let spread = |v: &dyn Fn(&([f32; 4], [f32; 4])) -> f32| {
        let m = pairs.iter().map(v).sum::<f32>() / k;
        pairs.iter().map(|q| (v(q) - m).abs()).sum::<f32>() / k
    };
    let (want, have) = (spread(&|q| q.0[0]), spread(&|q| q.1[0]) / ratio);
    let score = pairs
        .iter()
        .map(|(t, h)| {
            let d = (h[0] - t[0]).hypot(h[1] - t[1]) / size;
            let r = (h[2] / t[2]).ln();
            let tilt = ((h[3] - t[3]).abs() - 8.0).max(0.0) / 40.0;
            (-(d / 0.75).powi(2) * 0.7 - (r / 0.42).powi(2) * 0.7 - tilt * tilt).exp()
        })
        .sum::<f32>()
        / k;
    let who = if n > 1 { tr("Cả nhóm ") } else { "" };
    let cap = |s: &str| {
        let s = format!("{who}{}", tr(s));
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    let hint = if score >= 0.8 {
        tr("Đẹp lắm, giữ nguyên nhé!").into()
    } else if ratio > 1.28 {
        cap("lùi lại một chút")
    } else if ratio < 0.76 {
        cap("lại gần hơn một chút")
    } else if n > 1 && have > want * 1.35 + 0.02 {
        tr("Đứng sát nhau hơn").into()
    } else if n > 1 && have < want * 0.6 - 0.01 {
        tr("Đứng giãn ra một chút").into()
    } else if dx.abs() > 0.28 && dx.abs() >= dy.abs() {
        // Hình lật gương: người thật dịch cùng phía với hình; không lật thì ngược lại.
        let left = (dx > 0.0) == mirrored;
        cap(if left { "dịch sang trái" } else { "dịch sang phải" })
    } else if dy < -0.28 {
        cap("hạ thấp người xuống")
    } else if dy > 0.28 {
        cap("đứng cao lên một chút")
    } else if pairs.iter().any(|(t, h)| (h[3] - t[3]).abs() > 16.0) {
        tr("Nghiêng đầu theo hình mẫu").into()
    } else {
        tr("Sắp khớp rồi").into()
    };
    (score, hint)
}

fn assign(want: &[[f32; 4]], have: &[[f32; 4]]) -> Vec<([f32; 4], [f32; 4])> {
    fn go(i: usize, want: &[[f32; 4]], have: &[[f32; 4]], used: &mut Vec<usize>, cost: f32, best: &mut (f32, Vec<usize>)) {
        if cost >= best.0 {
            return;
        }
        if i == want.len() {
            *best = (cost, used.clone());
            return;
        }
        for j in 0..have.len() {
            if !used.contains(&j) {
                used.push(j);
                let d = (want[i][0] - have[j][0]).powi(2) + (want[i][1] - have[j][1]).powi(2);
                go(i + 1, want, have, used, cost + d, best);
                used.pop();
            }
        }
    }
    let mut best = (f32::MAX, (0..want.len()).collect());
    go(0, want, have, &mut Vec::new(), 0.0, &mut best);
    want.iter().zip(best.1).map(|(w, j)| (*w, have[j])).collect()
}

/// Thứ tự dáng cho nhóm này: đúng số người, đúng tầm đứng (gần/xa), dáng ít phải di chuyển nhất lên đầu.
pub fn recommend(all: &[Pose], heads: &[[f32; 4]]) -> Vec<usize> {
    let people = heads.len().clamp(1, 6);
    // Không có dáng đúng số người thì lấy nhóm gần nhất.
    let near = all.iter().map(|p| p.people).min_by_key(|n| (n.abs_diff(people), *n)).unwrap_or(1);
    let mut v: Vec<(f32, usize)> = all
        .iter()
        .enumerate()
        .filter(|(_, p)| p.people == near)
        .map(|(i, p)| {
            if heads.len() != p.people {
                return ((p.framing == Framing::Half) as u8 as f32, i);
            }
            let size = |h: &[[f32; 4]]| h.iter().map(|x| x[2]).sum::<f32>() / h.len() as f32;
            let r = (size(heads) / size(&p.heads)).max(1e-3).ln().abs();
            // Chỉ xét cỡ mặt theo nấc để các dáng cùng tầm giữ thứ tự biên soạn, không nhảy lung tung.
            ((r / 0.35).floor(), i)
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Pose> {
        load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"))
    }

    #[test]
    fn library_is_complete() {
        let v = all();
        assert!(v.len() >= 36, "{}", v.len());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/poses");
        for (i, p) in v.iter().enumerate() {
            assert!(v[i + 1..].iter().all(|q| q.id != p.id), "trùng {}", p.id);
            for d in ["guides", "thumbs"] {
                assert!(root.join(d).join(format!("{}.svg", p.id)).is_file(), "{d}/{}", p.id);
            }
            assert!(p.heads.iter().all(|h| (0.0..1.0).contains(&h[0]) && (0.0..1.0).contains(&h[1]) && (0.05..0.5).contains(&h[2]) && h[3].abs() < 60.0), "{}", p.id);
            assert!(!p.name.is_empty() && !p.tip.is_empty());
        }
        assert!((1..=6).all(|n| v.iter().any(|p| p.people == n)));
    }

    #[test]
    fn perfect_match_and_hints() {
        for p in all() {
            let (s, h) = judge(&p, &p.heads, true);
            assert!(s > 0.99, "{} {s} {h}", p.id);
            let near: Vec<_> = p.heads.iter().map(|h| [0.5 + (h[0] - 0.5) * 1.5, 0.5 + (h[1] - 0.5) * 1.5, h[2] * 1.5, h[3]]).collect();
            assert!(judge(&p, &near, true).1.contains("ùi lại"), "{}", p.id);
            let right: Vec<_> = p.heads.iter().map(|h| [h[0] + h[2] * 0.7, h[1], h[2], h[3]]).collect();
            assert!(judge(&p, &right, true).1.contains("trái") && judge(&p, &right, false).1.contains("phải"), "{}", p.id);
        }
        let two = all().into_iter().find(|p| p.people == 2).unwrap();
        assert_eq!(judge(&two, &two.heads[..1], true).1, "Dáng này cần thêm 1 người");
        assert!(judge(&two, &[], true).1.contains("bước vào"));
    }

    #[test]
    fn recommends_for_the_right_group() {
        let v = all();
        for n in 1..=6usize {
            let h: Vec<_> = (0..n).map(|i| [(i as f32 + 0.5) / n as f32, 0.4, 0.15, 0.0]).collect();
            let r = recommend(&v, &h);
            assert!(!r.is_empty() && r.iter().all(|i| v[*i].people == n));
        }
        assert!(!recommend(&v, &[]).is_empty());
        // Mặt to (ngồi sát webcam) thì dáng cận phải đứng đầu.
        let close = recommend(&v, &[[0.5, 0.5, 0.3, 0.0]]);
        assert_eq!(v[close[0]].framing, Framing::Close);
    }

    #[test]
    fn guide_square_sits_at_bottom_of_slot() {
        // Khung 16:9, ô 3:4 dọc: ô rộng 0,75 cao 1 => hình vuông 0,75 nằm sát đáy.
        let g = to_guide(&[[16.0 / 18.0, 1.0, 0.15, 0.0]], 16.0 / 9.0, 0.75);
        assert!((g[0][0] - 0.5).abs() < 1e-4 && (g[0][1] - 1.0).abs() < 1e-4 && (g[0][2] - 0.2).abs() < 1e-4, "{g:?}");
    }
}
