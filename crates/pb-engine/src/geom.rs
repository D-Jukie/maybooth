//! Từ điểm mốc khuôn mặt -> hình học cho GPU: mặt nạ trang điểm, phép chỉnh dáng, phụ kiện AR.
use crate::ai::{Depth, Face, Pts, face_width};
use crate::params::{P, Params};

const LIP_OUT: [usize; 20] = [61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 409, 270, 269, 267, 0, 37, 39, 40, 185];
const LIP_IN: [usize; 20] = [78, 95, 88, 178, 87, 14, 317, 402, 318, 324, 308, 415, 310, 311, 312, 13, 82, 81, 80, 191];
const EYE_R: [usize; 16] = [33, 7, 163, 144, 145, 153, 154, 155, 133, 173, 157, 158, 159, 160, 161, 246];
const EYE_L: [usize; 16] = [263, 249, 390, 373, 374, 380, 381, 382, 362, 398, 384, 385, 386, 387, 388, 466];
const BROW_R: ([usize; 5], [usize; 5]) = ([70, 63, 105, 66, 107], [46, 53, 52, 65, 55]);
const BROW_L: ([usize; 5], [usize; 5]) = ([300, 293, 334, 296, 336], [276, 283, 282, 295, 285]);
const OVAL: [usize; 36] = [
    10, 338, 297, 332, 284, 251, 389, 356, 454, 323, 361, 288, 397, 365, 379, 378, 400, 377, 152, 148, 176, 149, 150, 136, 172, 58, 132, 93, 234,
    127, 162, 21, 54, 103, 67, 109,
];

type V2 = [f32; 2];
fn add(a: V2, b: V2) -> V2 { [a[0] + b[0], a[1] + b[1]] }
fn sub(a: V2, b: V2) -> V2 { [a[0] - b[0], a[1] - b[1]] }
fn mul(a: V2, k: f32) -> V2 { [a[0] * k, a[1] * k] }
fn dot(a: V2, b: V2) -> f32 { a[0] * b[0] + a[1] * b[1] }
fn mid(a: V2, b: V2) -> V2 { mul(add(a, b), 0.5) }

/// Khuôn mặt trong hệ toạ độ HIỂN THỊ (đã lật gương), đơn vị điểm ảnh.
#[derive(Clone)]
pub struct FaceGeom {
    pub pts: Pts,
    pub z: Depth,
    pub fade: f32,
    pub width: f32,
    /// Trục ngang / dọc của đầu (đơn vị), y hướng xuống cằm.
    pub ex: V2,
    pub ey: V2,
    /// Kiểu làm đẹp: 0 = nữ, 1 = nam (giữ nét góc cạnh, gần như không son phấn).
    pub masc: f32,
}

impl FaceGeom {
    pub fn new(f: &Face, frame_w: f32, mirror: bool) -> Self {
        let mut pts = f.pts.clone();
        if mirror {
            pts.iter_mut().for_each(|p| p[0] = frame_w - p[0]);
        }
        let mut d = sub(pts[263], pts[33]);
        if mirror {
            d = mul(d, -1.0);
        }
        let n = d[0].hypot(d[1]).max(1e-3);
        let ex = mul(d, 1.0 / n);
        Self { width: face_width(&pts), pts, z: f.z.clone(), fade: f.fade, ex, ey: [-ex[1], ex[0]], masc: 0.0 }
    }
    pub fn center(&self) -> V2 {
        mid(mid(self.pts[234], self.pts[454]), mid(self.pts[10], self.pts[152]))
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaskVertex {
    pub pos: V2,
    pub loc: V2,
    pub a: [f32; 4],
    pub b: [f32; 4],
}

const Z: [f32; 4] = [0.0; 4];

/// Tam giác mặt nạ. Kênh a: môi, mắt, mày, trong miệng. Kênh b: bầu mặt, quầng mắt, má hồng, tạo khối.
pub fn mask_mesh(faces: &[FaceGeom], size: V2, out: &mut Vec<MaskVertex>) {
    out.clear();
    let inv = [1.0 / size[0], 1.0 / size[1]];
    for f in faces {
        let p = &f.pts;
        let v = |q: V2, a: [f32; 4], b: [f32; 4]| MaskVertex { pos: [q[0] * inv[0], q[1] * inv[1]], loc: [0.0; 2], a: a.map(|x| x * f.fade), b: b.map(|x| x * f.fade) };
        let mut fan = |idx: &[usize], grow: f32, a: [f32; 4], b: [f32; 4]| {
            let c = mul(idx.iter().fold([0.0; 2], |s, &i| add(s, p[i])), 1.0 / idx.len() as f32);
            for k in 0..idx.len() {
                let g = |i: usize| add(c, mul(sub(p[idx[i % idx.len()]], c), grow));
                out.extend([v(c, a, b), v(g(k), a, b), v(g(k + 1), a, b)]);
            }
        };
        fan(&OVAL, 1.0, Z, [1.0, 0.0, 0.0, 0.0]);
        fan(&EYE_R, 1.08, [0.0, 1.0, 0.0, 0.0], Z);
        fan(&EYE_L, 1.08, [0.0, 1.0, 0.0, 0.0], Z);
        // Miệng khép: bỏ vùng răng để không tẩy nhầm môi.
        let open = sub(p[14], p[13]);
        if dot(open, f.ey) > 0.018 * f.width {
            fan(&LIP_IN, 1.0, [0.0, 0.0, 0.0, 1.0], Z);
        }
        let mut strip = |a: &[usize], b: &[usize], close: bool, c: [f32; 4]| {
            let n = a.len();
            for k in 0..if close { n } else { n - 1 } {
                let (i, j) = (k, (k + 1) % n);
                out.extend([v(p[a[i]], c, Z), v(p[b[i]], c, Z), v(p[a[j]], c, Z), v(p[a[j]], c, Z), v(p[b[i]], c, Z), v(p[b[j]], c, Z)]);
            }
        };
        strip(&LIP_OUT, &LIP_IN, true, [1.0, 0.0, 0.0, 0.0]);
        for (hi, lo) in [&BROW_R, &BROW_L] {
            strip(hi, lo, false, [0.0, 0.0, 1.0, 0.0]);
        }
        // Đốm mềm hình ê-líp, xoay theo đầu.
        let mut blob = |c: V2, rx: f32, ry: f32, tilt: f32, b: [f32; 4]| {
            let (s, co) = tilt.sin_cos();
            let ax = add(mul(f.ex, co * rx), mul(f.ey, s * rx));
            let ay = add(mul(f.ex, -s * ry), mul(f.ey, co * ry));
            let q = |u: f32, w: f32| MaskVertex { loc: [u, w], ..v(add(c, add(mul(ax, u), mul(ay, w))), Z, b) };
            out.extend([q(-1.0, -1.0), q(1.0, -1.0), q(-1.0, 1.0), q(-1.0, 1.0), q(1.0, -1.0), q(1.0, 1.0)]);
        };
        let w = f.width;
        for (cheek, low_lid, jaw, temple, side) in [(50usize, 145usize, 172usize, 21usize, 234usize), (280, 374, 397, 251, 454)] {
            // Phía nào của mặt trên màn hình: để nghiêng đốm má đúng chiều sau khi lật gương.
            let sgn = dot(sub(p[side], f.center()), f.ex).signum();
            // Mặt quay nghiêng: má khuất thu hẹp theo bề ngang thật.
            let vis = (dot(sub(p[side], p[1]), f.ex).abs() / (0.5 * w)).clamp(0.15, 1.0);
            blob(add(p[cheek], mul(f.ex, sgn * 0.03 * w * vis)), 0.20 * w * vis, 0.13 * w, -sgn * 0.45, [0.0, 0.0, 1.0, 0.0]);
            blob(add(p[low_lid], mul(f.ey, 0.055 * w)), 0.15 * w * vis, 0.075 * w, 0.0, [0.0, 1.0, 0.0, 0.0]);
            blob(mid(p[jaw], p[side]), 0.13 * w * vis, 0.32 * w, -sgn * 0.35, [0.0, 0.0, 0.0, 1.0]);
            blob(p[temple], 0.14 * w * vis, 0.20 * w, sgn * 0.3, [0.0, 0.0, 0.0, 0.7]);
        }
        for (a, b) in [(129usize, 193usize), (358, 417)] {
            blob(mid(p[a], p[b]), 0.035 * w, 0.13 * w, 0.0, [0.0, 0.0, 0.0, 0.55]);
        }
    }
}

pub const MAX_WARPS: usize = 112;

/// Phép chỉnh dáng: [tâm x, tâm y, bán kính, loại] + [vector | hệ số].
/// Loại 0: dịch vùng theo vector. Loại 1: phóng/thu quanh tâm.
pub fn warps(faces: &[FaceGeom], pr: &Params, out: &mut Vec<[f32; 8]>) {
    out.clear();
    let on = |v: f32| v.abs() > 1e-3;
    for f in faces {
        let (p, w, k) = (&f.pts, f.width, f.fade);
        // Kiểu nam: vẫn gọn mặt nhưng không gọt hàm, không làm mắt to như búp bê.
        let get = |x: P, male: f32| pr.get(x) * (1.0 + (male - 1.0) * f.masc);
        let nose = p[1];
        let mut push = |c: V2, r: f32, m: V2| {
            // Chặn biên độ: |m| < r/3 thì ánh xạ luôn đơn điệu, không gấp hình.
            let n = m[0].hypot(m[1]);
            let m = if n > r * 0.33 { mul(m, r * 0.33 / n) } else { m };
            if n > 0.05 {
                out.push([c[0], c[1], r, 0.0, m[0], m[1], 0.0, 0.0]);
            }
        };
        // Kéo ngang về trục mũi; mặt nghiêng thì phía khuất tự kéo ít hơn vì gần mũi hơn.
        let inward = |q: V2, s: f32| mul(f.ex, -dot(sub(q, nose), f.ex) * s * k);
        let slim = get(P::SLIM, 0.5);
        if on(slim) {
            for (i, r, s) in [(132usize, 0.40, 0.085), (361, 0.40, 0.085), (58, 0.38, 0.10), (288, 0.38, 0.10), (172, 0.36, 0.10), (397, 0.36, 0.10)] {
                push(p[i], r * w, inward(p[i], s * slim));
            }
        }
        let jaw = get(P::JAW, 0.15);
        if on(jaw) {
            for i in [136usize, 365, 150, 379] {
                push(p[i], 0.30 * w, add(inward(p[i], 0.13 * jaw), mul(f.ey, -0.022 * w * jaw * k)));
            }
        }
        let chin = pr.get(P::CHIN);
        if on(chin) {
            push(p[152], 0.36 * w, mul(f.ey, 0.075 * w * chin * k));
        }
        let fore = pr.get(P::FOREHEAD);
        if on(fore) {
            push(p[10], 0.50 * w, mul(f.ey, -0.075 * w * fore * k));
        }
        let nz = get(P::NOSE, 0.6);
        if on(nz) {
            for i in [129usize, 358] {
                push(p[i], 0.17 * w, inward(p[i], 0.24 * nz));
            }
        }
        let mut scale = |c: V2, r: f32, s: f32| out.push([c[0], c[1], r, 1.0, s * k, 0.0, 0.0, 0.0]);
        let eyes = get(P::EYES, 0.35);
        if on(eyes) {
            for (a, b) in [(33usize, 133usize), (263, 362)] {
                let ew = sub(p[a], p[b]);
                scale(mid(p[a], p[b]), ew[0].hypot(ew[1]).max(0.12 * w) * 1.05, 0.24 * eyes);
            }
        }
        let mouth = pr.get(P::MOUTH);
        if on(mouth) {
            scale(mid(p[61], p[291]), 0.34 * w, 0.20 * mouth);
        }
        let small = get(P::SMALL, 0.6);
        if on(small) {
            scale(f.center(), 1.05 * w, -0.13 * small);
        }
    }
    out.truncate(MAX_WARPS);
}

/// Vị trí nguồn -> vị trí sau chỉnh dáng (xấp xỉ nghịch đảo), để phụ kiện AR bám đúng mặt đã thon.
pub fn forward_warp(ops: &[[f32; 8]], q: V2) -> V2 {
    let inv = |mut p: V2| {
        for o in ops {
            let d = sub(p, [o[0], o[1]]);
            let k = 1.0 - dot(d, d) / (o[2] * o[2]);
            if k > 0.0 {
                p = if o[3] < 0.5 { sub(p, mul([o[4], o[5]], k * k)) } else { add([o[0], o[1]], mul(d, 1.0 - o[4] * k * k)) };
            }
        }
        p
    };
    let mut p = q;
    for _ in 0..4 {
        p = add(p, sub(q, inv(p)));
    }
    p
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArAnchor {
    HeadTop,
    Forehead,
    Eyes,
    Nose,
    Mouth,
    Chin,
    LeftCheek,
    RightCheek,
}

pub struct ArPart {
    pub anchor: ArAnchor,
    pub width: f32,
    pub dx: f32,
    pub dy: f32,
    /// cao / rộng của ảnh
    pub ratio: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ArVertex {
    pub pos: V2,
    pub uv: V2,
    pub alpha: f32,
}

pub fn ar_quad(f: &FaceGeom, part: &ArPart, ops: &[[f32; 8]], size: V2, out: &mut Vec<ArVertex>) {
    let p = &f.pts;
    let (cl, cr) = if dot(sub(p[50], p[280]), f.ex) < 0.0 { (p[50], p[280]) } else { (p[280], p[50]) };
    let c = match part.anchor {
        // Đỉnh đầu nằm cao hơn điểm mốc trán (chân tóc) một đoạn.
        ArAnchor::HeadTop => add(p[10], mul(f.ey, -0.16 * f.width)),
        ArAnchor::Forehead => p[151],
        ArAnchor::Eyes => mid(mid(p[33], p[133]), mid(p[263], p[362])),
        ArAnchor::Nose => p[4],
        ArAnchor::Mouth => mid(p[13], p[14]),
        ArAnchor::Chin => p[152],
        ArAnchor::LeftCheek => cl,
        ArAnchor::RightCheek => cr,
    };
    let c = forward_warp(ops, c);
    let c = add(c, add(mul(f.ex, part.dx * f.width), mul(f.ey, part.dy * f.width)));
    let hx = mul(f.ex, part.width * f.width * 0.5);
    let hy = mul(f.ey, part.width * part.ratio * f.width * 0.5);
    let q = |u: f32, v: f32| {
        let s = add(c, add(mul(hx, u), mul(hy, v)));
        ArVertex { pos: [s[0] / size[0], s[1] / size[1]], uv: [u * 0.5 + 0.5, v * 0.5 + 0.5], alpha: f.fade }
    };
    out.extend([q(-1.0, -1.0), q(1.0, -1.0), q(-1.0, 1.0), q(-1.0, 1.0), q(1.0, -1.0), q(1.0, 1.0)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_warp_inverts() {
        let ops = [[100.0, 100.0, 80.0, 0.0, 12.0, -6.0, 0.0, 0.0], [120.0, 90.0, 60.0, 1.0, 0.2, 0.0, 0.0, 0.0]];
        let out = forward_warp(&ops, [110.0, 95.0]);
        // Lấy mẫu tại `out` phải trả đúng điểm nguồn.
        let mut p = out;
        for o in &ops {
            let d = sub(p, [o[0], o[1]]);
            let k = 1.0 - dot(d, d) / (o[2] * o[2]);
            if k > 0.0 {
                p = if o[3] < 0.5 { sub(p, mul([o[4], o[5]], k * k)) } else { add([o[0], o[1]], mul(d, 1.0 - o[4] * k * k)) };
            }
        }
        assert!((p[0] - 110.0).abs() < 0.3 && (p[1] - 95.0).abs() < 0.3, "{p:?}");
    }
}
