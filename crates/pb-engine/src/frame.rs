//! Khung hình thô (NV12 từ camera hoặc RGBA từ ảnh tĩnh) và lấy mẫu cho AI.
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PixelFormat {
    /// Y (w*h) rồi UV xen kẽ (w*h/2), không đệm dòng.
    Nv12,
    /// RGBA8, không đệm dòng.
    Rgba,
}

#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub data: Vec<u8>,
    /// Thời điểm nhận khung, để đo độ trễ.
    pub arrived: std::time::Instant,
    pub seq: u64,
    /// Số lần đã xoay 90° theo chiều kim đồng hồ so với hình camera gửi.
    pub turns: u8,
}

impl Frame {
    pub fn empty() -> Self {
        Self { width: 0, height: 0, format: PixelFormat::Nv12, data: Vec::new(), arrived: std::time::Instant::now(), seq: 0, turns: 0 }
    }

    /// Ảnh tĩnh; thu nhỏ về tối đa `max_side`, kích thước chẵn.
    pub fn from_image(img: image::DynamicImage, max_side: u32) -> Self {
        let img = if img.width().max(img.height()) > max_side {
            img.resize(max_side, max_side, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let (w, h) = (img.width() & !1, img.height() & !1);
        let rgba = image::imageops::crop_imm(&img.to_rgba8(), 0, 0, w, h).to_image();
        Self { width: w, height: h, format: PixelFormat::Rgba, data: rgba.into_raw(), arrived: std::time::Instant::now(), seq: 0, turns: 0 }
    }

    /// Xoay `k` × 90° theo chiều kim đồng hồ vào khung `out` (giữ nguyên thời điểm, số thứ tự).
    pub fn rotate_into(&self, k: u8, out: &mut Frame) {
        let (w, h) = (self.width as usize, self.height as usize);
        let k = k % 4;
        (out.width, out.height) = if k % 2 == 1 { (self.height, self.width) } else { (self.width, self.height) };
        (out.format, out.arrived, out.seq) = (self.format, self.arrived, self.seq);
        out.data.resize(self.data.len(), 0);
        match self.format {
            PixelFormat::Rgba => rotate_plane::<4>(&self.data, w, h, k, &mut out.data),
            PixelFormat::Nv12 => {
                let n = w * h;
                let (y, uv) = out.data.split_at_mut(n);
                rotate_plane::<1>(&self.data[..n], w, h, k, y);
                rotate_plane::<2>(&self.data[n..], w / 2, h / 2, k, uv);
            }
        }
    }

    /// Độ sáng tại điểm nguyên (0..255), đủ dùng để đo độ nét.
    #[inline]
    fn luma_at(&self, x: usize, y: usize) -> f32 {
        let i = y * self.width as usize + x;
        match self.format {
            PixelFormat::Nv12 => self.data[i] as f32,
            PixelFormat::Rgba => self.data[i * 4 + 1] as f32,
        }
    }
    /// Độ nét trung bình (biên độ Laplace) trong hình chữ nhật.
    pub fn sharpness(&self, x: f32, y: f32, w: f32, h: f32) -> f32 {
        let (fw, fh) = (self.width as f32, self.height as f32);
        let (x0, x1) = (x.clamp(2.0, fw - 3.0) as usize, (x + w).clamp(2.0, fw - 3.0) as usize);
        let (y0, y1) = (y.clamp(2.0, fh - 3.0) as usize, (y + h).clamp(2.0, fh - 3.0) as usize);
        let step = ((x1.saturating_sub(x0)) / 160).max(1);
        let (mut acc, mut n) = (0.0f32, 0.0f32);
        for y in (y0..y1).step_by(step) {
            for x in (x0..x1).step_by(step) {
                let c = self.luma_at(x, y);
                acc += (4.0 * c - self.luma_at(x - 2, y) - self.luma_at(x + 2, y) - self.luma_at(x, y - 2) - self.luma_at(x, y + 2)).abs();
                n += 1.0;
            }
        }
        acc / n.max(1.0)
    }

    /// Gộp nhiều khung liên tiếp để giảm nhiễu mà không mất chi tiết: vùng đứng yên được trung bình,
    /// vùng chuyển động giữ nguyên khung chính (trọng số theo khối 16×16, nội suy nên không lộ ô vuông).
    pub fn stack(&self, others: &[Arc<Frame>]) -> Frame {
        const B: usize = 16;
        let (w, h) = (self.width as usize, self.height as usize);
        let mut out = self.clone();
        let same: Vec<_> = others.iter().filter(|o| (o.width, o.height, o.format, o.data.len()) == (self.width, self.height, self.format, self.data.len())).collect();
        if same.is_empty() {
            return out;
        }
        let (gw, gh) = (w.div_ceil(B), h.div_ceil(B));
        let weights: Vec<Vec<f32>> = same
            .iter()
            .map(|o| {
                let mut g = vec![0.0f32; gw * gh];
                for (i, v) in g.iter_mut().enumerate() {
                    let (bx, by) = (i % gw * B, i / gw * B);
                    let (mut s, mut a, mut n) = (0.0f32, 0.0f32, 0.0f32);
                    for y in (by..(by + B).min(h)).step_by(2) {
                        for x in (bx..(bx + B).min(w)).step_by(2) {
                            let d = o.luma_at(x, y) - self.luma_at(x, y);
                            s += d;
                            a += d.abs();
                            n += 1.0;
                        }
                    }
                    // Lệch trung bình = đổi nội dung; lệch tuyệt đối lớn = biên bị dịch. Nhiễu thuần thì cả hai đều nhỏ.
                    let (s, a) = (s.abs() / n, a / n);
                    *v = (1.0 - (s - 0.8) / 2.2).clamp(0.0, 1.0) * (1.0 - (a - 5.0) / 6.0).clamp(0.0, 1.0);
                }
                // Co lại một ô: cạnh vùng chuyển động cũng không trộn.
                (0..gw * gh)
                    .map(|i| {
                        let (x, y) = (i % gw, i / gw);
                        let mut m = 1.0f32;
                        for yy in y.saturating_sub(1)..(y + 2).min(gh) {
                            for xx in x.saturating_sub(1)..(x + 2).min(gw) {
                                m = m.min(g[yy * gw + xx]);
                            }
                        }
                        m
                    })
                    .collect()
            })
            .collect();
        // Trọng số nội suy tại (x, y) điểm ảnh.
        let at = |g: &[f32], x: usize, y: usize| {
            let (fx, fy) = (((x as f32 + 0.5) / B as f32 - 0.5).max(0.0), ((y as f32 + 0.5) / B as f32 - 0.5).max(0.0));
            let (x0, y0) = ((fx as usize).min(gw - 1), (fy as usize).min(gh - 1));
            let (x1, y1) = ((x0 + 1).min(gw - 1), (y0 + 1).min(gh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let a = g[y0 * gw + x0] * (1.0 - tx) + g[y0 * gw + x1] * tx;
            let b = g[y1 * gw + x0] * (1.0 - tx) + g[y1 * gw + x1] * tx;
            a + (b - a) * ty
        };
        let mut plane = |off: usize, row: usize, rows: usize, bpp: usize, sub: usize| {
            for y in 0..rows {
                let base = off + y * row;
                for i in (0..row / bpp).step_by(4) {
                    let ws: Vec<f32> = weights.iter().map(|g| at(g, i * sub, y * sub)).collect();
                    let total = 1.0 + ws.iter().sum::<f32>();
                    if total < 1.02 {
                        continue;
                    }
                    for k in base + i * bpp..(base + (i + 4) * bpp).min(base + row) {
                        let v = self.data[k] as f32 + same.iter().zip(&ws).map(|(o, w)| o.data[k] as f32 * w).sum::<f32>();
                        out.data[k] = (v / total + 0.5) as u8;
                    }
                }
            }
        };
        match self.format {
            PixelFormat::Rgba => plane(0, w * 4, h, 4, 1),
            PixelFormat::Nv12 => {
                plane(0, w, h, 1, 1);
                plane(w * h, w, h / 2, 2, 2);
            }
        }
        out
    }

    pub fn open(path: &std::path::Path, max_side: u32) -> anyhow::Result<Self> {
        use image::ImageDecoder;
        let mut dec = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let orientation = dec.orientation()?;
        let mut img = image::DynamicImage::from_decoder(dec)?;
        img.apply_orientation(orientation);
        anyhow::ensure!(img.width() >= 16 && img.height() >= 16, "Ảnh quá nhỏ");
        Ok(Self::from_image(img, max_side))
    }

    /// Màu RGB 0..1 tại toạ độ điểm ảnh (nội suy song tuyến tính), ngoài biên = kẹp mép.
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (w, h) = (self.width as usize, self.height as usize);
        let x = (x - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (y - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let d = &self.data;
        let lerp4 = |a: f32, b: f32, c: f32, e: f32| {
            let t = a + (b - a) * fx;
            let u = c + (e - c) * fx;
            t + (u - t) * fy
        };
        match self.format {
            PixelFormat::Rgba => {
                let at = |x: usize, y: usize, c: usize| d[(y * w + x) * 4 + c] as f32;
                std::array::from_fn(|c| lerp4(at(x0, y0, c), at(x1, y0, c), at(x0, y1, c), at(x1, y1, c)) / 255.0)
            }
            PixelFormat::Nv12 => {
                let l = lerp4(
                    d[y0 * w + x0] as f32,
                    d[y0 * w + x1] as f32,
                    d[y1 * w + x0] as f32,
                    d[y1 * w + x1] as f32,
                );
                // Sắc độ: điểm gần nhất là đủ cho đầu vào AI 256×256.
                let uv = w * h + (y0 / 2) * w + (x0 & !1);
                yuv_to_rgb(l, d[uv] as f32, d[uv + 1] as f32, self.height >= 720)
            }
        }
    }

    /// Cắt vùng vuông xoay (tâm, cạnh, góc rad) thành tensor NHWC RGB.
    pub fn crop_rotated(&self, cx: f32, cy: f32, side: f32, angle: f32, n: usize, out: &mut Vec<f32>) {
        let (s, c) = angle.sin_cos();
        let k = side / n as f32;
        let h = side * 0.5;
        self.affine([cx - h * c + h * s, cy - h * s - h * c], [k * c, k * s], [-k * s, k * c], [n, n], out);
    }

    /// Co giãn toàn khung về rộng×cao (NHWC RGB 0..1).
    pub fn stretch(&self, size: [usize; 2], out: &mut Vec<f32>) {
        self.affine([0.0, 0.0], [self.width as f32 / size[0] as f32, 0.0], [0.0, self.height as f32 / size[1] as f32], size, out);
    }

    /// Đường nóng: chạy mỗi khung cho mỗi mặt. Lấy 2 mẫu chéo khi thu nhỏ để chống răng cưa.
    fn affine(&self, o: [f32; 2], du: [f32; 2], dv: [f32; 2], size: [usize; 2], out: &mut Vec<f32>) {
        let n = size[0];
        out.resize(n * size[1] * 3, 0.0);
        let shrink = du[0].hypot(du[1]).max(dv[0].hypot(dv[1])) > 1.4;
        match self.format {
            PixelFormat::Nv12 => self.affine_impl::<true>(o, du, dv, n, shrink, out),
            PixelFormat::Rgba => self.affine_impl::<false>(o, du, dv, n, shrink, out),
        }
    }

    fn affine_impl<const NV12: bool>(&self, o: [f32; 2], du: [f32; 2], dv: [f32; 2], n: usize, shrink: bool, out: &mut [f32]) {
        let (w, h) = (self.width as usize, self.height as usize);
        let (mx, my) = ((w - 1) as f32, (h - 1) as f32);
        let need = if NV12 { w * h * 3 / 2 } else { w * h * 4 };
        assert!(w >= 2 && h >= 2 && self.data.len() >= need);
        let d = self.data.as_slice();
        let bt709 = h >= 720;
        let offs: &[f32] = if shrink { &[0.25, 0.75] } else { &[0.5] };
        let gain = 1.0 / offs.len() as f32;
        for (j, row) in out.chunks_exact_mut(n * 3).enumerate() {
            for (i, px) in row.chunks_exact_mut(3).enumerate() {
                let mut acc = [0.0f32; 3];
                for &f in offs {
                    let (u, v) = (i as f32 + f, j as f32 + f);
                    // max/min (không phải clamp) để NaN cũng thành 0 => chỉ số luôn hợp lệ.
                    let x = (o[0] + u * du[0] + v * dv[0] - 0.5).max(0.0).min(mx);
                    let y = (o[1] + u * du[1] + v * dv[1] - 0.5).max(0.0).min(my);
                    let (x0, y0) = (x as usize, y as usize);
                    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
                    // SAFETY: x0,x1 < w; y0,y1 < h và độ dài `d` đã kiểm ở trên.
                    let at = |i: usize| unsafe { *d.get_unchecked(i) as f32 };
                    let bil = |a: f32, b: f32, c: f32, e: f32| {
                        let t = a + (b - a) * fx;
                        t + (c + (e - c) * fx - t) * fy
                    };
                    let c = if NV12 {
                        let l = bil(at(y0 * w + x0), at(y0 * w + x1), at(y1 * w + x0), at(y1 * w + x1));
                        let uv = w * h + (y0 / 2) * w + (x0 & !1);
                        yuv_to_rgb(l, at(uv), at(uv + 1), bt709)
                    } else {
                        let (a, b, c, e) = ((y0 * w + x0) * 4, (y0 * w + x1) * 4, (y1 * w + x0) * 4, (y1 * w + x1) * 4);
                        [0, 1, 2].map(|k| bil(at(a + k), at(b + k), at(c + k), at(e + k)) * (1.0 / 255.0))
                    };
                    for k in 0..3 {
                        acc[k] += c[k];
                    }
                }
                for k in 0..3 {
                    px[k] = acc[k] * gain;
                }
            }
        }
    }

    /// Đặt vừa vào n×n (đệm đen phải/dưới), NCHW BGR 0..255. Trả về tỉ lệ khung->đích.
    pub fn letterbox_bgr(&self, n: usize, out: &mut Vec<f32>) -> f32 {
        let scale = n as f32 / self.width.max(self.height) as f32;
        let (tw, th) = ((self.width as f32 * scale) as usize, (self.height as f32 * scale) as usize);
        out.clear();
        out.resize(n * n * 3, 0.0);
        let inv = 1.0 / scale;
        for j in 0..th.min(n) {
            for i in 0..tw.min(n) {
                let p = self.sample((i as f32 + 0.5) * inv, (j as f32 + 0.5) * inv);
                let k = j * n + i;
                out[k] = p[2] * 255.0;
                out[n * n + k] = p[1] * 255.0;
                out[2 * n * n + k] = p[0] * 255.0;
            }
        }
        scale
    }
}

/// Xoay một mặt phẳng ảnh `N` byte/điểm, đi theo ô nhỏ để hợp bộ nhớ đệm.
fn rotate_plane<const N: usize>(src: &[u8], w: usize, h: usize, k: u8, dst: &mut [u8]) {
    const T: usize = 32;
    let at = |x: usize, y: usize| match k {
        1 => x * h + (h - 1 - y),
        2 => (h - 1 - y) * w + (w - 1 - x),
        3 => (w - 1 - x) * h + y,
        _ => y * w + x,
    };
    for ty in (0..h).step_by(T) {
        for tx in (0..w).step_by(T) {
            for y in ty..(ty + T).min(h) {
                for x in tx..(tx + T).min(w) {
                    let (s, d) = ((y * w + x) * N, at(x, y) * N);
                    dst[d..d + N].copy_from_slice(&src[s..s + N]);
                }
            }
        }
    }
}

#[inline]
fn yuv_to_rgb(y: f32, u: f32, v: f32, bt709: bool) -> [f32; 3] {
    let y = (y - 16.0) / 219.0;
    let u = (u - 128.0) / 224.0;
    let v = (v - 128.0) / 224.0;
    let (rv, gu, gv, bu) = if bt709 { (1.5748, 0.1873, 0.4681, 1.8556) } else { (1.402, 0.3441, 0.7141, 1.772) };
    [(y + rv * v).clamp(0.0, 1.0), (y - gu * u - gv * v).clamp(0.0, 1.0), (y + bu * u).clamp(0.0, 1.0)]
}

/// Hộp thư một ngăn: luôn giữ khung MỚI NHẤT, khung cũ bị bỏ => không bao giờ dồn trễ.
#[derive(Default)]
pub struct Mailbox {
    slot: std::sync::Mutex<Option<Arc<Frame>>>,
    cv: std::sync::Condvar,
}

impl Mailbox {
    pub fn put(&self, f: Arc<Frame>) {
        *self.slot.lock().unwrap() = Some(f);
        self.cv.notify_one();
    }
    pub fn clear(&self) {
        self.slot.lock().unwrap().take();
    }
    pub fn wake(&self) {
        self.cv.notify_all();
    }
    pub fn take(&self, timeout: std::time::Duration) -> Option<Arc<Frame>> {
        let mut g = self.slot.lock().unwrap();
        if g.is_none() {
            g = self.cv.wait_timeout(g, timeout).unwrap().0; // `wake` cũng kết thúc chờ
        }
        g.take()
    }
}

/// Tái sử dụng bộ đệm khung để không cấp phát lại 3 MB mỗi khung.
#[derive(Default)]
pub struct FramePool(Vec<Arc<Frame>>);

impl FramePool {
    pub fn fill(&mut self, f: impl FnOnce(&mut Frame)) -> Arc<Frame> {
        let i = match self.0.iter_mut().position(|a| Arc::get_mut(a).is_some()) {
            Some(i) => i,
            None => {
                // Ảnh đã chụp giữ khung lâu dài: không để pool phình ra.
                if self.0.len() >= 10 {
                    self.0.remove(0);
                }
                self.0.push(Arc::new(Frame::empty()));
                self.0.len() - 1
            }
        };
        f(Arc::get_mut(&mut self.0[i]).unwrap());
        self.0[i].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nv12_white_black() {
        let mut f = Frame { width: 4, height: 4, format: PixelFormat::Nv12, data: vec![235; 16], arrived: std::time::Instant::now(), seq: 0, turns: 0 };
        f.data.extend([128u8; 8]);
        assert!(f.sample(2.0, 2.0).iter().all(|v| (*v - 1.0).abs() < 1e-3));
        f.data[..16].fill(16);
        assert!(f.sample(1.0, 3.0).iter().all(|v| v.abs() < 1e-3));
    }

    #[test]
    fn crop_matches_sampling_and_survives_nan() {
        let mut f = Frame { width: 8, height: 8, format: PixelFormat::Rgba, data: vec![0; 256], arrived: std::time::Instant::now(), seq: 0, turns: 0 };
        for i in 0..64 {
            f.data[i * 4] = (i % 8 * 30) as u8;
        }
        let mut out = vec![];
        f.crop_rotated(4.0, 4.0, 8.0, 0.0, 8, &mut out);
        assert!((0..64).all(|i| (out[i * 3] - (i % 8 * 30) as f32 / 255.0).abs() < 1e-3));
        f.crop_rotated(f32::NAN, 1e30, f32::INFINITY, 1.0, 8, &mut out);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn rotation_is_clockwise_and_cycles() {
        // 4×2 RGBA: điểm góc trên-trái đỏ phải sang góc trên-phải sau khi xoay 90° theo chiều kim đồng hồ.
        let mut f = Frame { width: 4, height: 2, format: PixelFormat::Rgba, data: vec![0; 32], arrived: std::time::Instant::now(), seq: 7, turns: 0 };
        f.data[0] = 200;
        let mut r = Frame::empty();
        f.rotate_into(1, &mut r);
        assert_eq!((r.width, r.height, r.data[(2 - 1) * 4], r.seq), (2, 4, 200, 7));
        for fmt in [PixelFormat::Rgba, PixelFormat::Nv12] {
            let n = if fmt == PixelFormat::Rgba { 48 * 32 * 4 } else { 48 * 32 * 3 / 2 };
            let f = Frame { width: 48, height: 32, format: fmt, data: (0..n).map(|i| (i * 7 % 251) as u8).collect(), arrived: std::time::Instant::now(), seq: 0, turns: 0 };
            let (mut a, mut b) = (Frame::empty(), Frame::empty());
            f.rotate_into(1, &mut a);
            a.rotate_into(3, &mut b);
            assert_eq!(b.data, f.data);
            f.rotate_into(2, &mut a);
            a.rotate_into(2, &mut b);
            assert_eq!(b.data, f.data);
        }
    }

    #[test]
    fn stacking_reduces_noise_but_not_motion() {
        let make = |seed: u32, shift: usize| {
            let mut r = seed;
            let mut f = Frame { width: 128, height: 96, format: PixelFormat::Nv12, data: vec![128; 128 * 96 * 3 / 2], arrived: std::time::Instant::now(), seq: 0, turns: 0 };
            for y in 0..96 {
                for x in 0..128 {
                    r = r.wrapping_mul(1664525).wrapping_add(1013904223);
                    let n = ((r >> 24) % 9) as i32 - 4;
                    // Nửa phải có vạch dịch chuyển giữa các khung.
                    let v = if x >= 64 && (x + shift) % 32 < 16 { 200 } else { 90 };
                    f.data[y * 128 + x] = (v + n) as u8;
                }
            }
            f
        };
        let a = make(1, 0);
        let o: Vec<Arc<Frame>> = (0..3).map(|i| Arc::new(make(77 + i, 9))).collect();
        let s = a.stack(&o);
        let dev = |f: &Frame| (0..96).flat_map(|y| (0..40).map(move |x| (x, y))).map(|(x, y)| (f.data[y * 128 + x] as f32 - 90.0).powi(2)).sum::<f32>().sqrt();
        assert!(dev(&s) < 0.65 * dev(&a), "{} {}", dev(&s), dev(&a));
        let moved = (0..96).flat_map(|y| (80..128).map(move |x| y * 128 + x)).filter(|i| s.data[*i].abs_diff(a.data[*i]) > 3).count();
        assert_eq!(moved, 0);
    }

    #[test]
    fn pool_reuses_buffers() {
        let mut p = FramePool::default();
        let a = p.fill(|f| f.seq = 1);
        let b = p.fill(|f| f.seq = 2);
        assert!(!Arc::ptr_eq(&a, &b));
        let pa = Arc::as_ptr(&a);
        drop(a);
        assert_eq!(Arc::as_ptr(&p.fill(|f| f.seq = 3)), pa);
        assert_eq!(b.seq, 2);
    }
}
