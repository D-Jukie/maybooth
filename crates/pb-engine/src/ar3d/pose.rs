//! X right, Y down, Z away. One model unit spans the cheekbones.
use super::Head;
use std::ops::{Add, Mul, Neg, Sub};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Zeroable, bytemuck::Pod)]
pub(super) struct V(pub f32, pub f32, pub f32);
impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        V(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        self + (-b)
    }
}
impl Neg for V {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, b: f32) -> Self {
        V(self.0 * b, self.1 * b, self.2 * b)
    }
}
impl V {
    pub fn dot(self, b: V) -> f32 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    pub fn cross(self, b: V) -> V {
        V(self.1 * b.2 - self.2 * b.1, self.2 * b.0 - self.0 * b.2, self.0 * b.1 - self.1 * b.0)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn unit(self) -> V {
        self * (1. / self.len().max(1e-9))
    }
    pub fn mix(self, b: V, t: f32) -> V {
        self + (b - self) * t
    }
    pub fn arr(self) -> [f32; 3] {
        [self.0, self.1, self.2]
    }
}

pub(super) const Y: V = V(0., 1., 0.);
pub(super) const Z: V = V(0., 0., 1.);
pub(super) fn point(h: &Head, i: usize) -> V {
    V(h.pts[i][0], h.pts[i][1], h.z[i])
}

// Symmetric neutral template. Avoid iris, eyelids, moving jaw and mouth.
const LANDMARKS: &[(usize, V)] = &[
    (168, V(0., 0., 0.)),
    (6, V(0., 0.055, -0.025)),
    (1, V(0., 0.30, -0.13)),
    (9, V(0., -0.11, -0.02)),
    (10, V(0., -0.37, 0.015)),
    (67, V(-0.26, -0.34, 0.075)),
    (297, V(0.26, -0.34, 0.075)),
    (54, V(-0.435, -0.24, 0.25)),
    (284, V(0.435, -0.24, 0.25)),
    (127, V(-0.50, 0.045, 0.54)),
    (356, V(0.50, 0.045, 0.54)),
    (234, V(-0.50, 0.145, 0.58)),
    (454, V(0.50, 0.145, 0.58)),
    (93, V(-0.49, 0.25, 0.60)),
    (323, V(0.49, 0.25, 0.60)),
    (33, V(-0.33, 0.025, 0.16)),
    (263, V(0.33, 0.025, 0.16)),
    (133, V(-0.13, 0.04, 0.12)),
    (362, V(0.13, 0.04, 0.12)),
    (205, V(-0.30, 0.315, 0.12)),
    (425, V(0.30, 0.315, 0.12)),
    (70, V(-0.42, -0.095, 0.16)),
    (300, V(0.42, -0.095, 0.16)),
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    pub o: V,
    pub axes: [V; 3],
    pub w: f32,
    pub nose: V,
}
impl Pose {
    pub fn rotate(&self, v: V) -> V {
        self.axes[0] * v.0 + self.axes[1] * v.1 + self.axes[2] * v.2
    }
    pub fn fit(h: &Head) -> Option<Self> {
        if !h.fade.is_finite() || h.fade <= 0. || h.pts.iter().flatten().chain(h.z.iter()).any(|x| !x.is_finite() || x.abs() > 1e6) {
            return None;
        }
        let mut a = V::default();
        let mut b = a;
        let inv = 1. / LANDMARKS.len() as f32;
        for &(i, v) in LANDMARKS {
            a = a + v * inv;
            b = b + point(h, i) * inv;
        }
        let mut cov = [V::default(); 3];
        let mut var = 0.;
        for &(i, v) in LANDMARKS {
            let p = v - a;
            let q = point(h, i) - b;
            var += p.dot(p);
            for (c, t) in cov.iter_mut().zip(p.arr()) {
                *c = *c + q * t;
            }
        }
        // Orthogonal Procrustes: polar factor of the cross covariance via Newton.
        // Retain the reflection for mirrored input. Both sides are rasterised.
        let scale = cov.iter().map(|v| v.len()).sum::<f32>();
        let mut axes = cov.map(|v| v * (3. / scale));
        for _ in 0..8 {
            let [x, y, z] = axes;
            let det = x.dot(y.cross(z));
            if !det.is_finite() || det.abs() < 1e-4 || (det < 0.) != h.mirrored {
                return None;
            }
            for (r, c) in axes.iter_mut().zip([y.cross(z), z.cross(x), x.cross(y)]) {
                *r = (*r + c * (1. / det)) * 0.5;
            }
        }
        let w = axes.iter().zip(cov).map(|(r, c)| r.dot(c)).sum::<f32>() / var;
        if !(8.0..=32768.).contains(&w) || axes.iter().any(|v| (v.len() - 1.).abs() > 0.001) {
            return None;
        }
        let mut p = Pose { o: b, axes, w, nose: V::default() };
        let err = LANDMARKS
            .iter()
            .map(|&(i, v)| {
                let d = (point(h, i) - b) * (1. / w) - p.rotate(v - a);
                d.dot(d)
            })
            .sum::<f32>()
            * inv;
        if err > 0.025 {
            return None;
        }
        // Bias translation toward the saddle of the nose for a snug bridge fit.
        p.o = (b - p.rotate(a) * w).mix(point(h, 168), 0.72);
        p.nose = (point(h, 1) - p.o) * (1. / w);
        Some(p)
    }
    pub fn smooth(&mut self, prev: Self) {
        let delta = (self.o - prev.o).len() / self.w
            + (self.w / prev.w - 1.).abs()
            + (self.axes[2] - prev.axes[2]).len() * 0.38
            + (self.axes[0] - prev.axes[0]).len() * 0.32;
        // Lock subpixel jitter without delaying a deliberate change of pose.
        // The rigid fit and the measured nose can jitter independently.
        // Keep the noise floor in pixels, not a fraction of the face size.
        let pixels = (delta * self.w).max((self.nose - prev.nose).len() * self.w);
        if pixels < 1.05 {
            *self = prev;
            return;
        }
        // Unlock progressively over a few pixels. A fast pan or rotation
        // immediately uses the measurement, even on a small, distant face.
        let t = (0.045 + (pixels - 1.25).max(0.) * 0.23).max((delta - 0.016) * 26.).min(1.);
        if t >= 1. {
            return;
        }
        self.o = prev.o.mix(self.o, t);
        self.w = prev.w + (self.w - prev.w) * t;
        self.nose = prev.nose.mix(self.nose, t);
        let x = prev.axes[0].mix(self.axes[0], t).unit();
        let z = prev.axes[2].mix(self.axes[2], t);
        let y = z.cross(x).unit() * self.axes[1].dot(z.cross(x)).signum();
        self.axes = [x, y, (z - x * z.dot(x)).unit()];
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_pose_and_reflection() {
        for mirrored in [true, false] {
            let (s, c) = 0.69f32.sin_cos();
            let (t, u) = (-0.32f32).sin_cos();
            let (r, k) = 0.23f32.sin_cos();
            let x = V(k, r, 0.);
            let y = V(-r, k, 0.);
            let axes = [x * c + Z * s, y * u + (Z * c - x * s) * t, (Z * c - x * s) * u - y * t]
                .map(|v| V(if mirrored { -v.0 } else { v.0 }, v.1, v.2));
            let o = V(902., 503., -66.);
            let mut pts = [[0.; 2]; 478];
            let mut z = [0.; 478];
            for &(i, v) in LANDMARKS {
                let p = o + (axes[0] * v.0 + axes[1] * v.1 + axes[2] * v.2) * 298.;
                pts[i] = [p.0, p.1];
                z[i] = p.2;
            }
            let h = Head { id: 0, pts: &pts, z: &z, fade: 1., mirrored };
            let p = Pose::fit(&h).unwrap();
            assert!((p.w - 298.).abs() < 0.001 && (p.o - o).len() < 0.001);
            for (v, b) in axes.into_iter().zip(p.axes) {
                assert!((v - b).len() < 0.0001);
            }
            assert!(Pose::fit(&Head { mirrored: !mirrored, ..h }).is_none());
            z[477] = f32::NAN;
            assert!(Pose::fit(&Head { id: 0, pts: &pts, z: &z, fade: 1., mirrored }).is_none());
        }
    }
    #[test]
    fn suppresses_jitter_but_tracks_steps() {
        let old = Pose { o: V(242., 170., 0.), axes: [V(1., 0., 0.), Y, Z], w: 300., nose: V(0., 0.3, -0.1) };
        let mut next = old;
        next.o.0 += 0.3;
        next.smooth(old);
        assert_eq!(next.o.0, old.o.0);
        next.o.0 += 45.;
        next.smooth(old);
        assert_eq!(next.o.0, 287.);
    }
    // Synthetic sequence with independent XYZ noise, including the first frame.
    // Compare every pair of frames, since a slow drift can pass an adjacent-frame check.
    #[test]
    fn steady_face_and_fast_turns() {
        let mut rng = 0x52bb869fu32;
        let mut noise = || {
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            (rng as f32 / u32::MAX as f32 - 0.5) * 0.8
        };
        let mut peak = 0f32;
        let mut raw_peak = 0f32;
        for mirrored in [false, true] {
            for w in [160., 300., 700.] {
                let mut fit = |yaw: f32, jitter: bool| {
                    let (s, c) = yaw.sin_cos();
                    let mut pts = [[0.; 2]; 478];
                    let mut z = [0.; 478];
                    for &(i, v) in LANDMARKS {
                        let x = (v.0 * c - v.2 * s) * if mirrored { -1. } else { 1. };
                        let offset = if jitter { V(noise(), noise(), noise()) } else { V::default() };
                        let p = V(940., 556., -40.) + V(x, v.1, v.0 * s + v.2 * c) * w + offset;
                        pts[i] = [p.0, p.1];
                        z[i] = p.2;
                    }
                    Pose::fit(&Head { id: 1, pts: &pts, z: &z, mirrored, fade: 1. }).unwrap()
                };
                let project = |pose: Pose| {
                    let lens = (pose.w / (1920. * 1.32)).min(0.105);
                    // Lens, tip of the ear, crown and red nose.
                    [
                        pose.rotate(V(-0.45, 0.02, 0.04)),
                        pose.rotate(V(0.4, -1.33, 0.18)),
                        pose.rotate(V(0., -0.87, -0.16)),
                        pose.nose - pose.axes[2] * 0.033,
                    ]
                    .map(|v| {
                        let q = pose.o + v * (pose.w / (1. + lens * v.2));
                        V(q.0, q.1, 0.)
                    })
                };
                let mut sample = Vec::new();
                let mut prev = None;
                for _ in 0..60 {
                    let mut pose = fit(0.42, true);
                    let raw = project(pose);
                    if let Some(old) = prev {
                        pose.smooth(old);
                    }
                    let filtered = project(pose);
                    for &(a, b) in &sample {
                        for (x, y) in raw.into_iter().zip(a) {
                            raw_peak = raw_peak.max((x - y).len());
                        }
                        for (x, y) in filtered.into_iter().zip(b) {
                            peak = peak.max((x - y).len());
                        }
                    }
                    sample.push((raw, filtered));
                    prev = Some(pose);
                }
                for yaw in [0.31, 0.19, 0.07, -0.06, -0.23, -0.44, -0.6, 0.27] {
                    let mut current = fit(yaw, false);
                    let expected = project(current);
                    current.smooth(prev.unwrap());
                    for (a, b) in project(current).into_iter().zip(expected) {
                        assert!((a - b).len() < 0.001, "lag at {yaw}");
                    }
                    prev = Some(current);
                }
            }
        }
        println!("Peak displacement over 60 frames: {raw_peak:.3} px raw, {peak:.3} px filtered");
        assert!(peak <= 0.3);
    }
    #[test]
    fn rejects_collapsed() {
        assert!(Pose::fit(&Head { id: 0, pts: &[[1., 1.]; 478], z: &[0.; 478], fade: 1., mirrored: false }).is_none());
    }
}
