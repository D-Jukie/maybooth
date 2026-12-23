//! Parametric surfaces, generated once when the selected item changes.
use super::pose::*;
use std::f32::consts::{PI, TAU};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Vertex {
    pub p: V,
    pub(super) n: V,
    pub(super) color: [u8; 4],
    pub(super) props: [u8; 4],
}
#[derive(Clone, Copy)]
struct Mat(u32, u8, u8, u8);
const GOLD: Mat = Mat(0xffc258, 58, 242, 1);
const PEARL: Mat = Mat(0xfff5e9, 60, 32, 1);
const PINK: Mat = Mat(0xff386e, 50, 40, 1);
const RUBY: Mat = Mat(0xe61132, 55, 29, 1);
const LEAF: Mat = Mat(0x468649, 138, 0, 2);
const WHITE: Mat = Mat(0xfff8f4, 192, 0, 3);
fn vertex(p: V, n: V, m: Mat) -> Vertex {
    let [_, r, g, b] = m.0.to_be_bytes();
    Vertex { p, n, color: [r, g, b, m.1], props: [m.2, m.3, 0, 0] }
}
pub(super) fn measured(p: V) -> Vertex {
    vertex(p, Z, Mat(0, 0, 0, 0))
}
#[derive(Default)]
pub(super) struct Mesh {
    pub v: Vec<Vertex>,
    pub i: Vec<u32>,
    pub skull: u32,
    // Index range starting at fur is drawn again for each shell.
    pub fur: u32,
    pile: Vec<u32>,
}
impl Mesh {
    fn grid(&mut self, m: Mat, n: usize, k: usize, f: impl Fn(f32, f32) -> (V, V)) {
        for j in 0..=k {
            for i in 0..=n {
                let (p, norm) = f(i as f32 / n as f32, j as f32 / k as f32);
                let b = self.v.len() as u32;
                self.v.push(vertex(p, norm, m));
                if i < n && j < k {
                    let c = b + n as u32 + 1;
                    let indices = if m.3 >= 15 { &mut self.pile } else { &mut self.i };
                    indices.extend([b, b + 1, c, c, b + 1, c + 1]);
                }
            }
        }
    }
    fn surface(&mut self, m: Mat, n: usize, k: usize, f: impl Fn(f32, f32) -> V) {
        self.grid(m, n, k, |u, v| {
            let d = 0.0005;
            let a = f(u + d, v) - f(u - d, v);
            let b = f(u, (v + d).min(1.)) - f(u, (v - d).max(0.));
            (f(u, v), a.unit().cross(b.unit()).unit())
        })
    }
    // Unlike double-sided fabric the shells need consistently outward normals.
    fn plush(&mut self, m: Mat, n: usize, k: usize, sign: f32, f: impl Fn(f32, f32) -> V) {
        let first = self.v.len();
        self.surface(m, n, k, f);
        for v in &mut self.v[first..] {
            v.n = v.n * sign;
        }
    }
    fn ball(&mut self, m: Mat, p: V, r: V) {
        let n = if r.0 > 0.095 { 32 } else { 14 };
        self.grid(m, n, n / 2, |u, v| {
            let (s, c) = (TAU * u).sin_cos();
            let (h, w) = ((v - 0.5) * PI).sin_cos();
            (p + V(r.0 * s * w, r.1 * h, r.2 * c * w), V(s * w / r.0, h / r.1, c * w / r.2).unit())
        })
    }
    fn pearl(&mut self, m: Mat, p: V, r: f32) {
        self.ball(m, p, V(r, r, r))
    }
    // Varying radius around a curve. Keep the frame continuous around closed contours.
    fn tube(&mut self, m: Mat, n: usize, axis: V, f: impl Fn(f32) -> (V, f32)) {
        self.grid(m, 10, n, |u, v| {
            let (p, r) = f(v);
            let (l, rl) = f(v - 0.0005);
            let (h, rh) = f(v + 0.0005);
            let d = (h - l).unit();
            let a = d.cross(axis).unit();
            let b = d.cross(a);
            let (s, c) = (TAU * u).sin_cos();
            let q = a * s + b * c;
            (p + q * r, (q - d * ((rh - rl) / (h - l).len().max(1e-6))).unit())
        })
    }
    fn hoop(&mut self, m: Mat, r: f32, f: impl Fn(f32) -> V) {
        self.tube(m, 80, Y, |t| (f(TAU * t), r))
    }
    fn cord(&mut self, m: Mat, r: f32, a: V, b: V, c: V) {
        let d = (c - a).unit();
        let axis = if d.2.abs() > 0.8 { Y } else { Z };
        self.tube(m, 15, axis, |t| (a.mix(b, t).mix(b.mix(c, t), t), r));
        self.pearl(m, c, r);
    }
    fn glasses(&mut self, id: &str) {
        let sun = id == "sunglasses";
        let heart = id == "heart-glasses";
        let (frame, lens, r) = if heart {
            (PINK, 5, 0.017)
        } else if sun {
            (Mat(0x19161c, 51, 19, 1), 6, 0.012)
        } else {
            (GOLD, 7, 0.009)
        };
        let center = if heart {
            0.018
        } else if sun {
            0.028
        } else {
            0.039
        };
        let bend_z = if sun { 0.345 } else { 0.28 };
        let curve = if sun { 0.78 } else { 0.56 };
        let origin_z = if sun { -0.045 } else { -0.054 };
        let pos = |side: f32, v: V| V(side * (0.252 + v.0), center + v.1, origin_z + v.0 * bend_z + curve * v.dot(v));
        let contour = |t: f32| {
            let (s, c) = (t * TAU).sin_cos();
            if heart {
                V(
                    0.208 * s * (0.14 + 0.86 * s * s),
                    -0.011 - 0.0106 * (13. * c - 5. * (2. * TAU * t).cos() - 2. * (3. * TAU * t).cos() - (4. * TAU * t).cos()),
                    0.,
                )
            } else if sun {
                // A soft lower bowl, raised outer point and a fuller brow.
                let power = 3.0 + 0.85 * c;
                let k = (s.abs().powf(power) + c.abs().powf(power)).powf(-1. / power);
                let (x, y) = (s * k, c * k);
                V(x * (0.205 + 0.026 * y) + 0.009 * y, -0.154 * y - 0.028 * x - 0.016 * x * y + 0.013 * x * x, 0.)
            } else {
                V(0.202 * s, -0.19 * c, 0.)
            }
        };
        for side in [-1., 1.] {
            let edge = |t| pos(side, contour(t));
            self.tube(frame, 104, Z, |t| {
                (edge(t), r * if sun { 1. + 0.39 * (TAU * t).cos() + 0.12 * (2. * TAU * t).sin() } else { 1. })
            });
            if sun {
                // The flattened acetate temple rounds the corner at the hinge.
                let start = edge(0.174);
                let elbow = V(side * 0.51, start.1 + 0.006, 0.166);
                let path = |t: f32| {
                    if t < 0.18 {
                        let u = t / 0.18;
                        let corner = V(side * 0.508, start.1, start.2 + 0.005);
                        start.mix(corner, u).mix(corner.mix(elbow, u), u)
                    } else {
                        let u = (t - 0.18) / 0.82;
                        let hook = ((u - 0.76).max(0.) / 0.24).powi(2);
                        V(
                            side * (0.51 + 0.013 * (u * PI).sin() - 0.072 * hook),
                            elbow.1 + (-0.015 - elbow.1) * u + 0.103 * hook,
                            0.166 + 0.65 * u,
                        )
                    }
                };
                self.surface(frame, 16, 56, |u, t| {
                    let tangent = (path(t + 0.0001) - path(t - 0.0001)).unit();
                    let lateral = Y.cross(tangent).unit();
                    let vertical = tangent.cross(lateral);
                    let (a, b) = (TAU * u).sin_cos();
                    let round = (a.powi(4) + b.powi(4)).powf(-0.25);
                    let h = 0.011 + 0.016 * (1. - t).powi(3);
                    path(t) + (lateral * (0.007 * a) + vertical * (h * b)) * round
                });
                self.ball(GOLD, start + V(0.01 * side, 0., -0.011), V(0.011, 0.0045, 0.004));
                self.ball(GOLD, elbow + V(0.007 * side, 0., 0.016), V(0.0035, 0.005, 0.019));
            } else {
                let hinge = edge(0.212);
                let bend = V(side * 0.504, hinge.1 + 0.005, 0.132);
                self.cord(frame, r * 1.04, hinge, V(side * 0.507, hinge.1, hinge.2 - 0.004), bend);
                let ear = V(side * 0.511, -0.019, 0.665);
                self.cord(frame, r * 0.89, bend, V(side * 0.529, -0.027, 0.39), ear);
                self.cord(frame, r, ear, V(side * 0.519, -0.044, 0.76), V(side * 0.448, 0.083, 0.833));
                self.pearl(frame, ear, r);
                self.pearl(GOLD, V(side * 0.476, hinge.1, hinge.2 - r * 0.88), 0.008);
                self.ball(GOLD, V(side * 0.516, bend.1, 0.163), V(0.007, 0.009, 0.03));
            }
            self.ball(Mat(0xc4967b, 98, 54, 1), V(side * 0.056, 0.057, -0.057), V(0.012, 0.033, 0.02));
        }
        let end = if heart { 0.049 } else { 0.053 };
        self.tube(if heart { GOLD } else { frame }, 24, Z, |t| {
            let x = 2. * t - 1.;
            (V(x * end, -0.029 + 0.034 * x * x, -0.116 + 0.03 * x * x), if sun { 0.0125 } else { 0.009 })
        });
        // Draw transmissive parts last so the temples remain visible through them.
        for side in [-1., 1.] {
            self.grid(Mat(0xffffff, 28, 0, lens), 104, 8, |t, v| {
                let p = contour(t) * v;
                (pos(side, p), V(side * (bend_z + 2. * curve * p.0), 2. * curve * p.1, -1.).unit())
            });
        }
    }
    fn crown(&mut self) {
        let pos = |a: f32, h: f32, r: f32| V(a.sin() * r, -0.503 - h - 0.015 * a.cos(), 0.434 - a.cos() * (r + 0.09));
        let band = |t: f32, v: f32| {
            let a = TAU * t;
            let teeth = (0.5 + 0.5 * (a * 10.).cos()).powf(2.);
            pos(a, v * (0.112 + teeth * (0.127 + 0.098 * (0.5 + 0.5 * (2. * a).cos()).powi(6))), 0.466 + 0.037 * v * v)
        };
        self.surface(GOLD, 240, 8, band);
        self.hoop(GOLD, 0.017, |a| pos(a, 0., 0.466));
        self.hoop(GOLD, 0.009, |a| pos(a, 0.07, 0.474));
        self.tube(GOLD, 320, Y, |t| (band(t, 1.), 0.011));
        for i in 0..10 {
            let t = i as f32 / 10.;
            let a = t * TAU;
            self.pearl(PEARL, band(t, 1.), 0.032);
            let r = if i == 0 { 0.078 } else { 0.043 };
            let p = pos(a, 0.109, 0.491);
            let dx = V(a.cos(), 0., a.sin());
            let dz = dx.cross(Y);
            self.tube(GOLD, 36, dz, |u| {
                let (s, c) = (u * TAU).sin_cos();
                (p + dx * (r * s * 0.76) + Y * (r * c), 0.009)
            });
            let gem = if i % 2 == 0 { Mat(0xed185d, 38, 80, 8) } else { Mat(0x50cefc, 42, 68, 8) };
            let first = self.i.len();
            self.surface(gem, 10, 3, |u, v| {
                let (s, c) = (u * TAU).sin_cos();
                p + (dx * (s * 0.77) + Y * c) * (r * (1. - v * v)) - dz * (r * v * 0.69)
            });
            // Cut flat facets into the stone, keeping the bezel polished.
            for tri in self.i[first..].chunks_exact_mut(3) {
                let [a, b, c] = std::array::from_fn(|j| self.v[tri[j] as usize].p);
                let normal = (b - a).cross(c - a).unit();
                for index in tri {
                    let v = self.v[*index as usize];
                    *index = self.v.len() as u32;
                    self.v.push(Vertex { n: normal, ..v });
                }
            }
            for k in 1..5 {
                self.pearl(PEARL, pos(a + TAU * k as f32 / 50., 0.035, 0.48), 0.013);
            }
        }
    }
    fn santa(&mut self) {
        // Loft successive fabric cross sections around the fold.
        let rings = [
            (0., -0.47, 0.55, 0.59, 0.),
            (-0.012, -0.65, 0.528, 0.535, 0.04),
            (-0.005, -0.815, 0.448, 0.43, 0.165),
            (0.083, -0.943, 0.355, 0.32, 0.47),
            (0.226, -1.033, 0.202, 0.223, 1.12),
            (0.386, -1.015, 0.157, 0.169, 2.22),
            (0.431, -0.892, 0.145, 0.135, 2.91),
            (0.458, -0.747, 0.094, 0.096, 2.94),
            (0.509, -0.646, 0.01, 0.01, 3.04),
        ];
        self.surface(Mat(0xc61729, 202, 0, 2), 96, 48, |u, v| {
            let x = v * 7.999;
            let i = x as usize;
            let t = x - i as f32;
            let section = |j: usize| {
                let (cx, cy, w, d, a): (f32, f32, f32, f32, f32) = rings[j];
                let b = u * TAU;
                // Broad stationary folds near the cuff taper away towards the tip.
                let wave = 1.
                    + (1. - v).powi(2) * (0.048 * (6. * b + 0.8 * v).sin() + 0.021 * (11. * b - v).cos())
                    + 0.023 * (3. * b - 0.7 * v).sin();
                V(
                    cx + w * a.cos() * b.sin() * wave,
                    cy + w * a.sin() * b.sin() * wave,
                    0.467 - 0.49 * v.powf(1.6) + d * b.cos() * wave,
                )
            };
            let (l, a, b, r) = (section(i.saturating_sub(1)), section(i), section(i + 1), section((i + 2).min(8)));
            a + ((b - l) + ((l * 2. - a * 5. + b * 4. - r) + (-l + a * 3. - b * 3. + r) * t) * t) * (0.5 * t)
        });
        self.plush(Mat(WHITE.0, 200, 0, 16), 112, 20, -1., |u, v| {
            let a = u * TAU;
            let (s, c) = a.sin_cos();
            let (h, w) = (v * TAU).sin_cos();
            let r = 0.537 + 0.071 * w + 0.006 * (a * 13. + h).sin() + 0.004 * (a * 21. - h * 2.).cos();
            V(r * s, -0.477 + 0.098 * h + 0.022 * s - 0.045 * c, 0.515 - (r + 0.078) * c)
        });
        // Padded underside between the turned cuff and the scalp.
        self.surface(Mat(0xc7b6b2, 190, 0, 3), 96, 8, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let r = 0.358 + 0.179 * v;
            V(r * s, -0.426 + 0.043 * v + 0.022 * s - 0.045 * c, 0.515 - (r + 0.078) * c)
        });
        self.pearl(Mat(WHITE.0, 205, 0, 17), V(0.509, -0.64, -0.026), 0.125);
    }
    fn straw(&mut self) {
        let pos = |a: f32, r: f32| V(r * a.sin(), -1.24 + 0.94 * r - 0.055 * a.cos() * r, 0.422 - r * a.cos());
        self.surface(Mat(0xdebc74, 158, 0, 9), 144, 16, |u, v| pos(u * TAU, 0.953 * v));
        for k in 1..=14 {
            let r = 0.953 * k as f32 / 14.;
            self.hoop(Mat(0xb48545, 154, 0, 2), if k == 14 { 0.014 } else { 0.0045 }, |a| pos(a, r));
        }
        for side in [-1., 1.] {
            self.surface(Mat(0xbe1239, 107, 0, 2), 32, 16, |u, v| {
                V(
                    side * (0.604 - 0.065 * v + 0.019 * (v * 6.).sin() + 0.051 * (u - 0.5) * (0.81 + 0.19 * (v * 6.).cos())),
                    -1.24 + 0.94 * (0.604 + 0.051 * (u - 0.5)) + 0.003 + 1.08 * v,
                    0.426 - 0.245 * v + 0.074 * (u - 0.5) * (v * 6.).sin(),
                )
            })
        }
    }
    fn petal(&mut self, m: Mat, p: V, dx: V, dy: V, w: f32) {
        let z = dx.cross(dy).unit();
        self.surface(m, 12, 10, |u, v| {
            let s = (u * TAU).sin();
            let c = (u * TAU).cos();
            let r = (PI * v).sin().max(0.00001).sqrt();
            p + dx * v + dy * (s * r * w) + z * (w * (0.24 * c * r - 0.48 * s * s * r - 0.39 * v * v))
        });
    }
    fn flowers(&mut self) {
        for i in -4..=4 {
            let a = i as f32 * 0.332;
            let d = V(a.cos(), 0.54 * a.sin(), 0.52 * a.sin()).unit();
            let n = V(a.sin() * 0.56, -0.27, -a.cos()).unit();
            let y = d.cross(n).unit();
            let p = V(0.555 * a.sin(), -0.179 - 0.389 * a.cos(), 0.244 - 0.316 * a.cos());
            for k in [-1., 1.] {
                let l = (d * k + y * (if i % 2 == 0 { -0.88 } else { 0.85 })).unit();
                self.petal(LEAF, p + n * (-0.032), l * 0.192, l.cross(n), 0.041);
            }
            for k in 0..5 {
                let (s, c) = (TAU * k as f32 / 5. + a * 3.).sin_cos();
                let dir = d * s - y * c;
                self.petal(
                    Mat(if (k + i) % 2 == 0 { 0xff90b2 } else { 0xffbdd0 }, 129, 0, 10),
                    p,
                    (dir + n * 0.18) * if i % 2 == 0 { 0.119 } else { 0.102 },
                    d * c + y * s,
                    0.061,
                );
            }
            self.pearl(GOLD, p + n * 0.035, 0.029);
            for k in 0..7 {
                let (s, c) = (TAU * k as f32 / 7.).sin_cos();
                self.pearl(Mat(0xffdc65, 107, 0, 1), p + (d * s + y * c) * 0.037 + n * 0.042, 0.009);
            }
        }
    }
    fn ears(&mut self, id: &str) {
        let bunny = id == "bunny-ears";
        let bear = id == "bear-ears";
        let outer = if bunny {
            WHITE
        } else if bear {
            Mat(0xb17545, 192, 0, 3)
        } else {
            Mat(0x302835, 198, 0, 3)
        };
        let inner = if bear { Mat(0xffcea1, 188, 0, 3) } else { Mat(0xff94ae, 184, 0, 3) };
        self.band(outer);
        for s in [-1., 1.] {
            let map = |x: f32, y: f32, z: f32| {
                if bear {
                    V(s * (0.437 + 0.209 * x - 0.068 * y), -0.702 + 0.196 * y, 0.385 + 0.143 * z + 0.063 * x - 0.045 * y * y)
                } else if bunny {
                    V(
                        s * (0.29 + 0.146 * x - 0.108 * y),
                        -0.966 + 0.396 * y + 0.034 * x,
                        0.386 + (0.112 + 0.033 * y) * z - 0.17 * y * y + 0.039 * x - 0.035 * x * y,
                    )
                } else {
                    V(
                        s * (0.424 + 0.22 * x * (0.828 + 0.484 * y) - 0.109 * y),
                        -0.736 + 0.25 * y + 0.028 * x,
                        0.365 + (0.135 + 0.042 * y) * z + 0.061 * x - 0.078 * y * y,
                    )
                }
            };
            // A rolled outer lip, thick padded back and inset, concave lining.
            self.plush(Mat(outer.0, 195, 0, 15), 56, 20, -s, |u, v| {
                let (s, c) = (TAU * u).sin_cos();
                let a = -0.92 + v * (PI * 0.5 + 0.92);
                map(s * a.cos(), c * a.cos(), a.sin())
            });
            self.plush(Mat(inner.0, 192, 0, 18), 56, 10, -s, |u, v| {
                let (s, c) = (TAU * u).sin_cos();
                let r = 0.61 * v;
                map(s * r, c * r, -0.356 - 0.45 * v.powi(3))
            });
            if !bear && (s < 0. || bunny) {
                let p = map(0., 0.55, -1.045);
                for k in [-1., 1.] {
                    self.petal(if bunny { PINK } else { Mat(0xff5888, 83, 0, 2) }, p, V(0.112 * k, -0.026, 0.012), Y, 0.057);
                }
                self.pearl(GOLD, p - Z * 0.014, 0.036);
            }
        }
    }
    fn band(&mut self, mat: Mat) {
        self.tube(Mat(mat.0, mat.1, mat.2, 14), 72, Z, |t| {
            // Over the crown of the skull, tapering and curling behind the ears.
            let a = (t - 0.5) * 3.42;
            let (s, c) = a.sin_cos();
            let wrap = (1. - c).powi(3);
            (V((0.537 - 0.069 * wrap) * s, -0.078 - 0.624 * c, 0.671 - 0.222 * c + 0.092 * wrap), 0.014 + 0.009 * c)
        });
    }
    fn antlers(&mut self) {
        let m = Mat(0x985125, 176, 0, 3);
        self.band(m);
        for s in [-1., 1.] {
            let p = |x: f32, y: f32| V(s * x, -y, 0.429 - 0.14 * y + 0.064 * (x * 14.).sin());
            for (a, b, c, r) in [
                (p(0.306, 0.493), p(0.489, 0.799), p(0.477, 1.111), 0.057),
                (p(0.43, 0.792), p(0.697, 0.815), p(0.675, 0.994), 0.045),
                (p(0.474, 0.91), p(0.313, 0.954), p(0.337, 1.047), 0.037),
                (p(0.37, 0.625), p(0.566, 0.625), p(0.598, 0.73), 0.036),
            ] {
                self.tube(m, 24, Z, |t| (a.mix(b, t).mix(b.mix(c, t), t), r * (1. - 0.36 * t)));
                self.pearl(m, c, r * 0.64);
            }
            let q = p(0.331, 0.553) - Z * 0.077;
            for k in [-1., 1.] {
                self.petal(Mat(0x237747, 142, 0, 2), q, V(0.138 * k, -0.055, 0.016), Y, 0.048);
                self.pearl(RUBY, q + V(0.035 * k, 0., -0.022), 0.043);
            }
            self.pearl(RUBY, q + V(0., -0.05, -0.048), 0.042);
        }
        // Local offset from the measured nose tip (shader material 11).
        self.ball(Mat(0xe1152c, 68, 18, 11), V(0., 0., -0.033), V(0.108, 0.09, 0.088));
    }
    fn halo(&mut self) {
        self.hoop(Mat(0xffd04b, 62, 185, 12), 0.025, |a| V(0.47 * a.sin(), -1.008 + 0.186 * a.cos(), 0.433 - 0.41 * a.cos()));
        for (x, y, r) in [(-0.359, -0.868, 0.068), (0.435, -1.063, 0.044), (0.295, -0.821, 0.034)] {
            for k in [1., -1.] {
                self.ball(Mat(0xfff5cf, 50, 20, 12), V(x, y, 0.024), V(r * (0.57 + 0.43 * k), r * (0.57 - 0.43 * k), 0.009));
            }
        }
    }
    pub fn occluder(hat: bool, band: bool) -> Self {
        let mut m = Self::default();
        m.ball(Mat(0, 0, 0, 13), V(0., -0.005, 0.59), V(0.508, 0.661, 0.551));
        if hat {
            m.ball(Mat(0, 0, 0, 13), V(0., -0.184, 0.548), V(0.537, 0.544, 0.547));
        }
        if band {
            m.ball(Mat(0, 0, 0, 13), V(0., -0.163, 0.554), V(0.549, 0.512, 0.541));
        }
        m.skull = m.i.len() as u32;
        m
    }
    pub fn build(id: &str) -> Self {
        let mut m = Self::occluder(
            matches!(id, "santa-hat" | "non-la" | "princess-crown"),
            matches!(id, "cat-ears" | "bunny-ears" | "bear-ears" | "reindeer-antlers"),
        );
        match id {
            "heart-glasses" | "sunglasses" | "round-glasses" => m.glasses(id),
            "santa-hat" => m.santa(),
            "non-la" => m.straw(),
            "princess-crown" => m.crown(),
            "cat-ears" | "bunny-ears" | "bear-ears" => m.ears(id),
            "blossom-headband" => {
                m.band(LEAF);
                m.flowers()
            }
            "reindeer-antlers" => m.antlers(),
            "angel-halo" => m.halo(),
            _ => {}
        }
        m.fur = m.i.len() as u32;
        m.i.append(&mut m.pile);
        m
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog() {
        let items: serde_json::Value = serde_json::from_str(include_str!("../../../../assets/ar/index.json")).unwrap();
        for entry in items.as_array().unwrap() {
            let id = entry["id"].as_str().unwrap();
            if matches!(id, "heart-blush" | "cat-whiskers") {
                assert!(!super::super::Ar3d::has(id));
                continue;
            }
            assert!(super::super::Ar3d::has(id));
            let m = Mesh::build(id);
            assert!(m.i.len() > m.skull as usize && m.i.iter().all(|&i| (i as usize) < m.v.len()));
            assert!(m.v.iter().all(|v| v.p.len() < 2. && v.n.len().is_finite()), "{id}");
        }
    }
}
