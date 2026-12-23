//! Rebuild the original procedural GLBs with cargo run -p pb-engine --example ar3d_make.
//! Append -- daisy-bucket cherry-beret to regenerate just those models.
//! Geometry is authored in AR coordinates and exported in standard glTF axes.
use pb_engine::ar3d::{Fit, Model3d, V};
use serde_json::{Value, json};
use std::{
    f32::consts::{PI, TAU},
    fs,
    path::Path,
};
const X: V = V(1., 0., 0.);
const Y: V = V(0., 1., 0.);
const Z: V = V(0., 0., 1.);
#[derive(Copy, Clone, PartialEq)]
struct Mat(u32, u8, u8, &'static str);
const GOLD: Mat = Mat(0xffbf53, 54, 235, "solid");
const PEARL: Mat = Mat(0xfff4e6, 56, 42, "solid");
const STRAW: Mat = Mat(0xffdfa2, 183, 0, "straw");
const RED: Mat = Mat(0xc81839, 189, 0, "wool");
const SILK: Mat = Mat(0xf54e85, 102, 28, "cloth");
#[derive(Default)]
struct Shape {
    parts: Vec<(Mat, Vec<[f32; 6]>, Vec<u16>)>,
}
impl Shape {
    fn patch(&mut self, m: Mat, n: usize, k: usize, f: impl Fn(f32, f32) -> V) {
        let idx = self.parts.iter().position(|p| p.0 == m).unwrap_or_else(|| {
            self.parts.push((m, vec![], vec![]));
            self.parts.len() - 1
        });
        let (_, points, indices) = &mut self.parts[idx];
        for j in 0..=k {
            for i in 0..=n {
                let u = i as f32 / n as f32;
                let v = j as f32 / k as f32;
                let p = f(u, v);
                let t = v.clamp(0.001, 0.999);
                let d = 0.0004;
                let a = (f(u + d, t) - f(u - d, t)).unit();
                let b = (f(u, t + d) - f(u, t - d)).unit();
                let mut norm = a.cross(b).unit();
                if norm.len() < 0.5 {
                    norm = Z;
                }
                let q = points.len() as u16;
                points.push([p.0, -p.1, -p.2, norm.0, -norm.1, -norm.2]);
                if i < n && j < k {
                    let r = q + n as u16 + 1;
                    indices.extend([q, q + 1, r, r, q + 1, r + 1]);
                }
            }
        }
    }
    fn tube(&mut self, m: Mat, n: usize, axis: V, r: f32, path: impl Fn(f32) -> V) {
        self.patch(m, 8, n, |u, v| {
            let d = (path(v + 0.0005) - path(v - 0.0005)).unit();
            let a = d.cross(axis).unit();
            let (s, c) = (u * TAU).sin_cos();
            path(v) + (a * c + d.cross(a) * s) * r
        });
    }
    fn orb(&mut self, m: Mat, p: V, r: V) {
        self.patch(m, 14, 9, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let (y, w) = ((v - 0.5) * PI).sin_cos();
            p + V(s * r.0 * w, y * r.1, c * r.2 * w)
        })
    }
    fn bead(&mut self, m: Mat, p: V, r: f32) {
        self.orb(m, p, V(r, r, r))
    }
    fn leaf(&mut self, m: Mat, p: V, d: V, across: V, r: f32) {
        let z = d.cross(across).unit();
        self.patch(m, 12, 12, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let w = (PI * v).sin().max(0.).powf(0.72) * r;
            p + d * v + across * (s * w) + z * ((0.17 * c - 0.44 * s.abs()) * w - 0.32 * v * v * r)
        })
    }
    fn export(&self, id: &str, name: &str, en: &str, fit: &str) -> anyhow::Result<()> {
        let mut bin: Vec<u8> = vec![];
        let mut views = vec![];
        let mut attrs = vec![];
        let mut materials = vec![];
        let mut primitives = vec![];
        let mut vertices = 0usize;
        for (i, (Mat(rgb, rough, metal, kind), points, indices)) in self.parts.iter().enumerate() {
            vertices += points.len();
            let [_, r, g, b] = rgb.to_be_bytes();
            let lin = |v: u8| {
                let x = v as f32 / 255.;
                if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
            };
            materials.push(json!({"doubleSided":true,"extras":{"kind":kind},"pbrMetallicRoughness":{
                "baseColorFactor":[lin(r),lin(g),lin(b),1.],"roughnessFactor":*rough as f32/255.,"metallicFactor":*metal as f32/255.
            }}));
            let view = views.len();
            views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":points.len()*24,"byteStride":24,"target":34962}));
            bin.extend_from_slice(bytemuck::cast_slice(points));
            views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":indices.len()*2,"target":34963}));
            bin.extend_from_slice(bytemuck::cast_slice(indices));
            let a = attrs.len();
            let mut lo = [2f32; 3];
            let mut hi = [-2f32; 3];
            for p in points {
                for j in 0..3 {
                    lo[j] = lo[j].min(p[j]);
                    hi[j] = hi[j].max(p[j]);
                }
            }
            attrs.push(json!({"bufferView":view,"componentType":5126,"count":points.len(),"type":"VEC3","min":lo,"max":hi}));
            attrs.push(json!({"bufferView":view,"byteOffset":12,"componentType":5126,"count":points.len(),"type":"VEC3"}));
            attrs.push(json!({"bufferView":view+1,"componentType":5123,"count":indices.len(),"type":"SCALAR"}));
            primitives.push(json!({"attributes":{"POSITION":a,"NORMAL":a+1},"indices":a+2,"material":i}));
        }
        let mut doc = serde_json::to_vec(&json!({
            "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
            "meshes":[{"primitives":primitives}],"materials":materials,"accessors":attrs,
            "bufferViews":views,"buffers":[{"byteLength":bin.len()}]
        }))?;
        doc.resize(doc.len().next_multiple_of(4), b' ');
        let mut data = b"glTF\x02\0\0\0".to_vec();
        data.extend(((28 + doc.len() + bin.len()) as u32).to_le_bytes());
        data.extend((doc.len() as u32).to_le_bytes());
        data.extend(b"JSON");
        data.extend(doc);
        data.extend((bin.len() as u32).to_le_bytes());
        data.extend(b"BIN\0");
        data.extend(bin);
        let fit_enum: Fit = serde_json::from_value(Value::from(fit))?;
        Model3d::load(&data, fit_enum)?;
        let dir = Path::new("library/ar").join(id);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("model.glb"), &data)?;
        let item = json!({"name":name,"name_en":en,"model":"model.glb","fit":fit});
        fs::write(dir.join("item.json"), format!("{}\n", serde_json::to_string_pretty(&item)?))?;
        println!("{id}: {vertices} vertices, {} bytes", data.len());
        Ok(())
    }

    fn aviator(&mut self) {
        // Dropped outer edge and a flattened brow, two bridges, separate
        // soldered hinges and a dark sleeve over the curved ear wires.
        let lens = Mat(0x407c73, 30, 0, "glass-dark");
        let black = Mat(0x281819, 70, 24, "solid");
        for s in [-1., 1.] {
            let rim = |u: f32, v: f32| {
                let (a, b) = (u * TAU).sin_cos();
                let r = (a.abs().powf(2.5) + b.abs().powf(2.5)).powf(-0.4);
                let x = v * (a * r * (0.21 + 0.014 * b) - 0.033 * b);
                let y = v * (-0.178 * b * r + 0.037 * a - 0.014 * a * a);
                V(s * (0.252 + x), 0.036 + y, -0.071 + 0.326 * x + 0.625 * (x * x + y * y))
            };
            if s > 0. {
                for (t, bend) in [(0.758, 0.04), (0.914, 0.006)] {
                    let end = rim(t, 1.);
                    self.tube(GOLD, 32, Z, 0.008, |u| {
                        let x = 2. * u - 1.;
                        V(x * end.0, end.1 + bend * (x * x - 1.), end.2 + 0.027 * (x * x - 1.))
                    });
                }
            }
            self.patch(lens, 96, 10, rim);
            self.tube(GOLD, 96, Z, 0.008, |u| rim(u, 1.));
            let p = rim(0.184, 1.);
            let end = V(0.516 * s, -0.027, 0.49);
            self.tube(GOLD, 30, Y, 0.008, |t| p.mix(V(0.541 * s, p.1, 0.072), t).mix(V(0.541 * s, p.1, 0.072).mix(end, t), t));
            self.orb(GOLD, p, V(0.024, 0.012, 0.012));
            self.bead(black, p - Z * 0.011, 0.004);
            self.tube(black, 36, Y, 0.012, |t| end + V(-0.064 * s * t.powi(4), 0.115 * t.powi(4), 0.34 * t));
            self.bead(black, end + V(-0.064 * s, 0.115, 0.34), 0.012);
            let pad = V(0.052 * s, 0.06, -0.073);
            self.orb(Mat(0xc89677, 125, 0, "solid"), pad, V(0.014, 0.036, 0.018));
            self.tube(GOLD, 12, Z, 0.005, |t| pad.mix(rim(0.72, 1.), t));
        }
    }
    fn beret(&mut self) {
        let cuff = Mat(0x820e2e, 183, 0, "cloth");
        let ring = |a: f32, t: f32| {
            let (s, c) = a.sin_cos();
            let r = 0.535 + 0.012 * t;
            V(r * s, -0.398 - 0.108 * t - 0.035 * c + 0.06 * s, 0.493 - (r + 0.08) * c)
        };
        self.patch(cuff, 96, 6, |u, t| ring(u * TAU, t));
        self.tube(RED, 96, Y, 0.014, |u| ring(u * TAU, 0.));
        // Pleats gather at the welt and taper into a soft, slanted crown.
        let cap = |u: f32, v: f32| {
            let a = u * TAU;
            let (s, c) = a.sin_cos();
            let b = v * PI * 0.76 - 0.82;
            let h = (b.sin() + 0.731) / 1.731;
            let fold = 0.017 * (7. * a + v * 3.).sin() + 0.009 * (15. * a - v * 4.).cos();
            let r = 0.724 * b.cos() * (1. + fold * (1. - v));
            let lift = 0.135 * h * h;
            V(r * s + 0.141 * h, -0.47 - 0.405 * h - lift + 0.135 * r * s - 0.036 * c * r + fold * r, 0.482 - r * c * 1.1)
        };
        self.patch(RED, 128, 52, cap);
        self.patch(RED, 128, 5, |u, v| ring(u * TAU, 0.92).mix(cap(u, 0.12), v));
        let top = cap(0., 1.);
        self.tube(RED, 16, Z, 0.024, |t| top + V(0.043 * t * t, -0.083 * t, 0.));
        self.bead(RED, top + V(0.043, -0.083, 0.), 0.024);
        // Cherry brooch
        let p = cap(0.078, 0.24) - Z * 0.061;
        for s in [-1., 1.] {
            let q = p + V(s * 0.053, 0.045, s * 0.022);
            self.bead(GOLD, q, 0.054);
            self.bead(Mat(0xef1237, 45, 69, "gem"), q - Z * 0.015, 0.046);
            self.tube(GOLD, 15, Z, 0.007, |t| q.mix(p - Y * 0.088 - Z * 0.016, t) - X * (s * 0.013 * (PI * t).sin()));
        }
        self.leaf(Mat(0x25725a, 65, 104, "solid"), p - Y * 0.086 - Z * 0.016, V(0.136, -0.018, 0.048), Y, 0.041);
        self.bead(PEARL, p - Y * 0.087 - Z * 0.016, 0.022);
    }
    fn bucket(&mut self) {
        let edging = Mat(0x9c5733, 166, 0, "cloth");
        let ribbon = Mat(0xa24627, 145, 0, "cloth");
        let lift = 0.074;
        let crown = |u: f32, v: f32| {
            let a = TAU * u;
            // Add height and room above the ribbon, leaving its position and the brim fixed.
            let upper = ((v - 0.27).max(0.) / 0.73).powi(2);
            let r = 0.56 - 0.082 * v + 0.006 * upper + 0.006 * (a * 8. + v * 3.).sin();
            V(r * a.sin(), -0.445 - 0.378 * v - lift * upper, 0.475 - (r + 0.067) * a.cos())
        };
        self.patch(STRAW, 112, 24, crown);
        // Roll the shoulder into a shallow domed panel with a stitched seam.
        let center = V(0., crown(0., 1.).1, 0.475);
        let shoulder = |u: f32, v: f32| {
            let side = crown(u, 1.);
            let control = side.mix(center, 0.018) - Y * 0.078;
            let edge = side.mix(center, 0.18) - Y * 0.097;
            side.mix(control, v).mix(control.mix(edge, v), v)
        };
        self.patch(STRAW, 112, 12, shoulder);
        self.patch(STRAW, 112, 14, |u, v| {
            let edge = shoulder(u, 1.);
            edge.mix(center - Y * 0.097, v) - Y * (0.052 * v * (2. - v))
        });
        self.tube(STRAW, 112, Y, 0.008, |u| shoulder(u, 0.74));
        self.patch(ribbon, 112, 6, |u, v| crown(u, 0.025 + 0.237 * v) + V((u * TAU).sin(), 0., -(u * TAU).cos()) * 0.009);
        let brim = |u: f32, v: f32| {
            let a = TAU * u;
            let r = 0.49 + 0.285 * v;
            V(
                r * a.sin(),
                -0.476 + 0.168 * v * v + 0.032 * (a * 3. + 1.).sin() * v - 0.062 * a.cos() * v,
                0.475 - (r + 0.067) * a.cos(),
            )
        };
        self.patch(STRAW, 128, 24, brim);
        for k in 1..=6 {
            self.tube(
                if k == 6 { edging } else { Mat(0xd3a264, 184, 0, "straw") },
                112,
                Y,
                if k == 6 { 0.012 } else { 0.003 },
                |u| brim(u, 0.28 + 0.12 * k as f32),
            );
        }
        for i in -2..=2 {
            let u = i as f32 * 0.073;
            let (s, c) = (u * TAU).sin_cos();
            let n = V(s, 0., -c);
            let p = crown(u, 0.156) + n * 0.021;
            let tangent = V(c, 0., s);
            for j in 0..8 {
                let (a, b) = (j as f32 * PI * 0.25).sin_cos();
                self.leaf(PEARL, p, (tangent * a + Y * b) * 0.062 + n * 0.01, tangent * b - Y * a, 0.019);
            }
            self.bead(GOLD, p + n * 0.012, 0.024);
        }
    }
    fn bow(&mut self) {
        let piping = Mat(0xffb2ca, 77, 24, "solid");
        let band = Mat(0xd52962, 111, 20, "band");
        let knot = V(0.105, -0.749, 0.223);
        let local = |x: f32, y: f32, z: f32| knot + V(x - 0.155 * y, y + 0.155 * x, z);
        self.tube(band, 88, Z, 0.028, |t| {
            let (a, b) = ((t - 0.5) * 3.14).sin_cos();
            V(0.55 * a, -0.108 - 0.6 * b, 0.49 - 0.213 * b)
        });
        for side in [-1., 1.] {
            let looped = |u: f32, v: f32| {
                let (a, b) = (TAU * u).sin_cos();
                let w = 1. - b;
                let y = (v - 0.5) * 2.;
                let pleats = (y * 6. + 0.7 * w).sin() * 0.029 * (1. - w * 0.43);
                local(
                    side * (0.045 + 0.218 * w - 0.018 * y * y),
                    y * (0.088 + 0.068 * w) - 0.042 * w + 0.02 * a,
                    0.112 * a + pleats + 0.013 * w + 0.031 * y * y,
                )
            };
            self.patch(SILK, 76, 26, looped);
            for v in [0., 1.] {
                self.tube(piping, 72, Y, 0.005, |u| looped(u, v));
            }
            let tail = |u: f32, v: f32| {
                let y = u * 2. - 1.;
                let t = v * (1. - 0.23 * (1. - y.abs()));
                local(
                    side * (0.027 + 0.378 * t + y * 0.086 * t),
                    0.036 + 0.209 * t - 0.057 * y,
                    0.055 - 0.082 * t + 0.042 * (y * 3. + v * 4.).sin(),
                )
            };
            self.patch(Mat(0xd62d67, 120, 17, "cloth"), 24, 24, tail);
            self.tube(piping, 24, Z, 0.005, |u| tail(u, 1.));
        }
        self.patch(SILK, 48, 18, |u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let r = 0.114 - 0.008 * (v * 3. * PI).sin();
            local(0.16 * (v - 0.5), s * r, c * r)
        });
        for side in [-1., 1.] {
            self.tube(piping, 48, X, 0.006, |u| local(side * 0.078, 0.114 * (u * TAU).sin(), 0.114 * (u * TAU).cos()));
        }
        self.orb(GOLD, knot - Z * 0.117, V(0.067, 0.083, 0.018));
        self.orb(PEARL, knot - Z * 0.132, V(0.052, 0.069, 0.036));
    }
    fn laurel(&mut self) {
        let champagne = Mat(0xffdb81, 72, 209, "solid");
        for side in [-1., 1.] {
            let stem = |t: f32| {
                let a = 1.57 - 1.41 * t;
                V(0.504 * side * a.sin(), -0.175 - 0.369 * a.cos(), 0.535 - 0.582 * a.cos())
            };
            self.tube(GOLD, 54, Y, 0.014, stem);
            for i in 0..9 {
                let t = i as f32 * 0.111;
                let p = stem(t);
                let d = (stem(t + 0.002) - stem(t - 0.002)).unit();
                let n = V(side * (1. - t), -0.26, -t).unit();
                let y = d.cross(n).unit() * side;
                for k in [-1., 1.] {
                    let v = (d * 0.144 + y * (k * 0.112) + n * 0.034) * (1. - 0.23 * t);
                    let across = n.cross(v).unit();
                    self.leaf(if (i % 2 == 0) == (k > 0.) { GOLD } else { champagne }, p, v, across, 0.047);
                    self.tube(GOLD, 10, n, 0.003, |u| p + v * u + n * (0.005 - 0.007 * u * u));
                }
                self.bead(PEARL, p + n * 0.029, if i % 2 == 0 { 0.024 } else { 0.016 });
            }
        }
        self.tube(GOLD, 24, Z, 0.009, |u| V(0.2 * (u - 0.5), -0.526 + 0.022 * (PI * u).sin(), -0.045));
        self.orb(GOLD, V(0., -0.497, -0.053), V(0.052, 0.074, 0.02));
        self.orb(Mat(0x0c996e, 39, 105, "gem"), V(0., -0.497, -0.07), V(0.041, 0.061, 0.022));
        self.bead(PEARL, V(0., -0.406, -0.055), 0.021);
    }
    fn celestial(&mut self) {
        let glow = Mat(0xffca50, 62, 160, "glow");
        let white = Mat(0xfff5ca, 54, 77, "glow");
        let orbit = |a: f32| V(0.559 * a.sin(), -1.055 + 0.162 * a.cos() - 0.086 * a.sin(), 0.418 - 0.476 * a.cos());
        self.tube(glow, 112, Y, 0.014, |u| orbit(TAU * u));
        self.tube(GOLD, 112, Y, 0.007, |u| orbit(TAU * u) + Y * (0.055 * (TAU * u * 3.).sin()));
        for i in 0..24 {
            let a = i as f32 * TAU / 24.;
            let p = orbit(a);
            if i == 0 {
                // Crescent bounded by two offset arcs meeting at the horns.
                self.patch(glow, 48, 16, |u, v| {
                    let (s, c) = (u * TAU).sin_cos();
                    let a = (v - 0.5) * 4.4;
                    let w = (v * PI).sin().max(0.);
                    let r = 0.104 + 0.044 * w * c;
                    p + V(-r * a.cos() + 0.026, r * a.sin(), 0.038 * s * w - 0.025)
                });
            } else if i % 3 == 0 || i == 1 || i == 23 {
                let r = if i % 3 == 0 { 0.082 } else { 0.045 };
                let q = p + Y * (0.068 * (a * 3.).sin());
                self.tube(GOLD, 6, X, 0.004, |u| p.mix(q, u) - Z * 0.012 * u);
                self.patch(if i % 2 == 0 { glow } else { white }, 10, 8, |u, v| {
                    let a = u * TAU + 0.34;
                    let b = v * PI;
                    let r = r * (0.69 + 0.31 * (u * TAU * 5.).cos()) * b.sin();
                    q + V(r * a.sin(), -r * a.cos(), 0.031 * b.cos() - 0.013)
                });
            } else {
                self.bead(white, p, 0.023);
            }
        }
    }
}
fn main() -> anyhow::Result<()> {
    let catalog: [(_, _, _, _, fn(&mut Shape)); 6] = [
        ("cherry-beret", "Mũ nồi anh đào", "Cherry Beret", "hat", Shape::beret),
        ("daisy-bucket", "Mũ cúc họa mi", "Daisy Bucket", "hat", Shape::bucket),
        ("gold-aviator", "Kính phi công", "Gold Aviators", "glasses", Shape::aviator),
        ("silk-bow", "Nơ lụa hồng", "Pink Silk Bow", "headband", Shape::bow),
        ("gold-laurel", "Nguyệt quế vàng", "Golden Laurel", "headband", Shape::laurel),
        ("moon-halo", "Trăng sao", "Moon & Stars", "halo", Shape::celestial),
    ];
    let selected: Vec<_> = std::env::args().skip(1).collect();
    for id in &selected {
        anyhow::ensure!(catalog.iter().any(|entry| entry.0 == id), "Unknown model {id}");
    }
    for (id, name, en, fit, build) in catalog {
        if !selected.is_empty() && !selected.iter().any(|s| s == id) {
            continue;
        }
        let mut shape = Shape::default();
        build(&mut shape);
        shape.export(id, name, en, fit)?;
    }
    Ok(())
}
