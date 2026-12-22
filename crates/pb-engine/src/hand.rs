//! Nhận dấu tay OK (MediaPipe: tìm lòng bàn tay ► 21 điểm mốc ► xét hình dạng ngón).
//! Chỉ chạy khi người dùng bật; nhìn vài lần mỗi giây trên luồng riêng nên không làm chậm hình.
use crate::ai::{Roi, session};
use crate::frame::Frame;
use anyhow::Result;
use ort::session::Session;
use ort::value::TensorRef;
use std::path::Path;
use std::time::{Duration, Instant};

const PALM: usize = 192;
const HAND: usize = 224;
/// Bám tối đa từng này bàn tay cùng lúc.
const MAX_HANDS: usize = 4;

pub struct Hand {
    /// Điểm mốc trên khung hình (điểm ảnh).
    pub pts: [[f32; 2]; 21],
    /// Điểm mốc trong không gian, đơn vị mét: không phụ thuộc bàn tay nghiêng hay xa gần.
    pub world: [[f32; 3]; 21],
    pub score: f32,
}

impl Hand {
    pub fn is_ok(&self) -> bool {
        is_ok(&self.pts, &self.world)
    }
    fn roi(&self) -> Roi {
        let p = &self.pts;
        around(p, up_angle(p[0], p[9]), 0.1, 1.65)
    }
}

/// Dấu OK: đầu ngón cái chạm đầu ngón trỏ thành vòng, ba ngón còn lại duỗi.
/// Ngưỡng chọn trên một phần bộ ảnh HaGRID, kiểm lại trên phần khác (xem docs/ARCHITECTURE.md).
fn is_ok(pts: &[[f32; 2]; 21], w: &[[f32; 3]; 21]) -> bool {
    let d = |a: usize, b: usize| (0..3).map(|k| (w[a][k] - w[b][k]).powi(2)).sum::<f32>().sqrt();
    let flat = |a: usize, b: usize| (pts[a][0] - pts[b][0]).hypot(pts[a][1] - pts[b][1]);
    let palm = d(0, 9).max(d(5, 17) * 1.2).max(1e-4);
    let palm_flat = flat(0, 9).max(flat(5, 17) * 1.2).max(1e-4);
    // Độ thẳng: khoảng cách gốc–đầu ngón chia cho tổng chiều dài các đốt (1 = thẳng hẳn).
    let straight = |m: usize| d(m, m + 3) / (d(m, m + 1) + d(m + 1, m + 2) + d(m + 2, m + 3)).max(1e-4);
    // Hai đầu ngón chạm nhau cả trong không gian lẫn trên hình.
    let touch = d(4, 8) < 0.58 * palm && flat(4, 8) < 0.55 * palm_flat;
    // Vòng tròn phải hở: ngón trỏ cong vừa phải, không gập sát lòng bàn tay như nắm đấm.
    let ring = straight(5) < 0.96 && d(8, 5) > 0.32 * palm;
    // Ngón giữa vươn hẳn khỏi ngón trỏ: loại bàn tay buông lỏng, các đầu ngón chụm gần nhau.
    let apart = d(8, 12) > 0.4 * palm && d(12, 0) > 1.12 * d(8, 0);
    touch && ring && apart && [9, 13, 17].into_iter().all(|m| straight(m) > 0.82)
}

/// Góc cắt sao cho hướng cổ tay ► gốc ngón giữa quay lên trên.
fn up_angle(wrist: [f32; 2], middle: [f32; 2]) -> f32 {
    (middle[0] - wrist[0]).atan2(wrist[1] - middle[1])
}

/// Ô vuông xoay theo `angle` bao các điểm, dời lên `shift` lần chiều cao rồi phóng `grow` lần.
fn around(p: &[[f32; 2]], angle: f32, shift: f32, grow: f32) -> Roi {
    let (s, c) = angle.sin_cos();
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in p {
        let r = [q[0] * c + q[1] * s, -q[0] * s + q[1] * c];
        for k in 0..2 {
            lo[k] = lo[k].min(r[k]);
            hi[k] = hi[k].max(r[k]);
        }
    }
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let (mx, my) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0 - shift * h);
    Roi { cx: mx * c - my * s, cy: mx * s + my * c, side: w.max(h) * grow, angle }
}

pub struct HandFinder {
    palm: Session,
    hand: Session,
    buf: Vec<f32>,
    /// Bàn tay thấy ở lượt trước: xem lại đúng chỗ đó, khỏi tìm từ đầu.
    track: Vec<Roi>,
    turn: usize,
}

impl HandFinder {
    pub fn new(models: &Path) -> Result<Self> {
        Ok(Self { palm: session(&models.join("hand_palm.onnx"), 1)?, hand: session(&models.join("hand_landmarks.onnx"), 1)?, buf: Vec::new(), track: Vec::new(), turn: 0 })
    }
    pub fn clear(&mut self) {
        self.track.clear();
    }

    /// Một lượt nhìn. `faces`: tâm và bề rộng từng mặt. Bộ tìm tay chỉ nhìn ảnh 192 điểm, nên ngoài
    /// cả khung còn soi riêng vùng quanh từng người: đứng xa vẫn thấy tay.
    pub fn look(&mut self, f: &Frame, faces: &[[f32; 3]]) -> Result<Vec<Hand>> {
        let mut hands: Vec<Hand> = Vec::new();
        for r in std::mem::take(&mut self.track) {
            self.add(f, &r, &mut hands)?;
        }
        if !hands.iter().any(Hand::is_ok) {
            let n = self.turn;
            self.turn = self.turn.wrapping_add(1);
            for area in areas(f, faces, n) {
                for r in self.palms(f, &area)? {
                    if hands.len() < MAX_HANDS && !hands.iter().any(|h| same(&h.roi(), &r)) {
                        self.add(f, &r, &mut hands)?;
                    }
                }
            }
        }
        self.track = hands.iter().map(Hand::roi).collect();
        Ok(hands)
    }

    fn add(&mut self, f: &Frame, r: &Roi, hands: &mut Vec<Hand>) -> Result<()> {
        if !(r.side.is_finite() && r.side > 16.0) {
            return Ok(());
        }
        let h = self.landmarks(f, r)?;
        if h.score > 0.6 && !hands.iter().any(|o| same(&o.roi(), &h.roi())) {
            hands.push(h);
        }
        Ok(())
    }

    fn landmarks(&mut self, f: &Frame, r: &Roi) -> Result<Hand> {
        f.crop_rotated(r.cx, r.cy, r.side, r.angle, HAND, &mut self.buf);
        let input = TensorRef::from_array_view(([1usize, HAND, HAND, 3], self.buf.as_slice()))?;
        let out = self.hand.run(ort::inputs![input])?;
        let get = |i: usize| -> Result<&[f32]> { Ok(out[i].try_extract_tensor::<f32>()?.1) };
        let (p, score, w) = (get(0)?, get(1)?[0], get(3)?);
        let (s, c) = r.angle.sin_cos();
        let k = r.side / HAND as f32;
        let half = HAND as f32 / 2.0;
        Ok(Hand {
            pts: std::array::from_fn(|i| {
                let (x, y) = ((p[i * 3] - half) * k, (p[i * 3 + 1] - half) * k);
                [r.cx + x * c - y * s, r.cy + x * s + y * c]
            }),
            world: std::array::from_fn(|i| [w[i * 3], w[i * 3 + 1], w[i * 3 + 2]]),
            score,
        })
    }

    /// Các lòng bàn tay trong ô vuông `a`, trả về vùng cắt cho bước điểm mốc.
    fn palms(&mut self, f: &Frame, a: &Roi) -> Result<Vec<Roi>> {
        f.crop_rotated(a.cx, a.cy, a.side, 0.0, PALM, &mut self.buf);
        // Phần ngoài khung hình phải đen, không phải vệt kéo dài từ mép ảnh.
        let k = a.side / PALM as f32;
        let (x0, y0) = (a.cx - a.side / 2.0, a.cy - a.side / 2.0);
        for (i, px) in self.buf.chunks_exact_mut(3).enumerate() {
            let (x, y) = (x0 + (i % PALM) as f32 * k, y0 + (i / PALM) as f32 * k);
            if x < 0.0 || y < 0.0 || x > f.width as f32 || y > f.height as f32 {
                px.fill(0.0);
            }
        }
        let input = TensorRef::from_array_view(([1usize, PALM, PALM, 3], self.buf.as_slice()))?;
        let out = self.palm.run(ort::inputs![input])?;
        let (d, s) = (out[0].try_extract_tensor::<f32>()?.1, out[1].try_extract_tensor::<f32>()?.1);
        let mut found: Vec<(f32, Roi)> = Vec::new();
        for (i, s) in s.iter().enumerate() {
            if *s < 0.0 {
                continue; // sigmoid(0) = 0,5
            }
            let o = anchor(i);
            let at = |j: usize| -> [f32; 2] { std::array::from_fn(|k| [x0, y0][k] + (d[i * 18 + j + k] / PALM as f32 + o[k]) * a.side) };
            // Thứ tự: cổ tay, gốc trỏ, gốc giữa, gốc áp út, gốc út, hai điểm ngón cái.
            let p: [[f32; 2]; 7] = std::array::from_fn(|n| at(4 + n * 2));
            found.push((*s, around(&p, up_angle(p[0], p[2]), 0.4, 3.0)));
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut keep: Vec<Roi> = Vec::new();
        for (_, r) in found {
            if keep.len() < MAX_HANDS && !keep.iter().any(|k| same(k, &r)) {
                keep.push(r);
            }
        }
        Ok(keep)
    }
}

fn same(a: &Roi, b: &Roi) -> bool {
    (a.cx - b.cx).hypot(a.cy - b.cy) < 0.3 * a.side.max(b.side)
}

/// 24×24 ô, 2 điểm neo mỗi ô, rồi 12×12 ô, 6 điểm neo mỗi ô.
fn anchor(i: usize) -> [f32; 2] {
    let (c, n) = if i < 1152 { (i / 2, 24) } else { ((i - 1152) / 6, 12) };
    [((c % n) as f32 + 0.5) / n as f32, ((c / n) as f32 + 0.5) / n as f32]
}

/// Những vùng cần tìm ở lượt thứ `n`: luân phiên cả khung và quanh từng người (tối đa 2 người mỗi lượt).
fn areas(f: &Frame, faces: &[[f32; 3]], n: usize) -> Vec<Roi> {
    let (w, h) = (f.width as f32, f.height as f32);
    let whole = Roi { cx: w / 2.0, cy: h / 2.0, side: w.max(h), angle: 0.0 };
    let near: Vec<Roi> = faces.iter().map(|[x, y, b]| Roi { cx: *x, cy: y + b * 0.4, side: b * 5.5, angle: 0.0 }).filter(|r| r.side < whole.side * 0.8 && r.side > 32.0).collect();
    if n % 3 == 0 || (near.is_empty() && !faces.is_empty()) {
        return vec![whole];
    }
    if near.is_empty() {
        // Không thấy mặt ai (đứng quá xa, quay đi): soi lần lượt ba phần chồng nhau của khung.
        let s = w.min(h) * 0.75;
        let at = |k: usize| s / 2.0 + (w - s) * (k % 3) as f32 / 2.0;
        let k = (n - n / 3 - 1) * 2;
        return (k..k + 2).map(|k| Roi { cx: at(k), cy: h * 0.45, side: s, angle: 0.0 }).collect();
    }
    let k = (n - n / 3 - 1) * 2;
    (0..near.len().min(2)).map(|i| near[(k + i) % near.len()]).collect()
}

/// Đổi chuỗi "có / không thấy dấu OK" thành một lần bấm máy: phải giữ một chút mới tính,
/// và phải hạ tay xuống rồi mới tính lần nữa.
#[derive(Default)]
pub struct Trigger {
    since: Option<Instant>,
    seen: Option<Instant>,
    hits: u32,
    fired: bool,
}
impl Trigger {
    const HOLD: Duration = Duration::from_millis(350);
    /// Mất dấu ngắn hơn mức này thì coi như vẫn đang giữ.
    const GAP: Duration = Duration::from_millis(320);
    const RELEASE: Duration = Duration::from_millis(700);

    /// Vừa ngừng theo dõi (đang chụp, sang màn khác): lúc quay lại mà tay vẫn còn giơ thì chưa tính.
    pub fn rest() -> Self {
        Self { fired: true, ..Self::default() }
    }

    pub fn update(&mut self, ok: bool, now: Instant) -> bool {
        if self.fired && self.seen.is_none() {
            self.seen = Some(now);
        }
        let away = self.seen.map_or(Duration::MAX, |t| now.saturating_duration_since(t));
        if ok {
            if away > Self::GAP || self.since.is_none() {
                (self.since, self.hits) = (Some(now), 0);
            }
            if away > Self::RELEASE {
                self.fired = false;
            }
            self.seen = Some(now);
            self.hits += 1;
        }
        let held = ok && self.hits >= 3 && self.since.is_some_and(|t| now.saturating_duration_since(t) >= Self::HOLD);
        let fire = held && !self.fired;
        self.fired |= held;
        fire
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_needs_a_steady_hand_and_a_release() {
        let t0 = Instant::now();
        // Mỗi ký tự là một lượt nhìn cách nhau 120 ms; trả về các lượt đã kích hoạt.
        let from = |mut t: Trigger, s: &str| {
            s.chars().enumerate().filter(|(i, c)| t.update(*c == 'x', t0 + Duration::from_millis(120 * *i as u64))).map(|(i, _)| i).collect::<Vec<_>>()
        };
        let run = |s: &str| from(Trigger::default(), s);
        assert!(run("..xx..xx...x..").is_empty()); // thoáng qua
        assert_eq!(run("..xxxxxxxxxxxx"), [5]); // giữ mãi chỉ tính một lần
        assert_eq!(run("xx.xx"), [3]);
        assert_eq!(run("xxxxxx...xxxxxx"), [3]); // mất dấu chốc lát không phải là hạ tay
        assert_eq!(run("xxxxx.......xxxxx"), [3, 15]);
        // Vừa huỷ chụp mà tay vẫn giơ: đợi hạ tay rồi giơ lại.
        assert_eq!(from(Trigger::rest(), "xxxxxxxxxx.......xxxxx"), [20]);
        assert_eq!(from(Trigger::rest(), ".......xxxxx"), [10]);
    }

    #[test]
    fn far_people_are_searched_up_close() {
        let mut f = Frame::empty();
        (f.width, f.height) = (1920, 1080);
        let far: Vec<[f32; 3]> = (0..5).map(|i| [200.0 + 350.0 * i as f32, 400.0, 90.0]).collect();
        let mut seen = [0; 5];
        for n in 0..9 {
            for r in areas(&f, &far, n) {
                if let Some(i) = far.iter().position(|p| p[0] == r.cx) {
                    seen[i] += 1;
                }
            }
        }
        assert!(seen.iter().all(|n| *n >= 1), "{seen:?}");
        // Không thấy mặt: vài lượt là soi hết bề ngang.
        let x: Vec<f32> = (0..6).flat_map(|n| areas(&f, &[], n)).map(|r| r.cx).collect();
        assert!([405.0, 960.0, 1515.0].iter().all(|c| x.contains(c)), "{x:?}");
        // Đứng gần: chỉ cần nhìn cả khung.
        assert_eq!(areas(&f, &[[900.0, 500.0, 600.0]], 1)[0].side, 1920.0);
    }
}
