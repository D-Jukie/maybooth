//! Procedural shapes only. All example pictures share the same view over a lake.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

fn paint(w: u32, h: u32, sample: impl Fn(f32, f32) -> u32) -> Image {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    for (i, px) in buf.make_mut_bytes().chunks_exact_mut(4).enumerate() {
        let x = (i as u32 % w) as f32 / w as f32;
        let y = (i as u32 / w) as f32 / h as f32;
        px.copy_from_slice(&sample(x, y).to_be_bytes());
    }
    Image::from_rgba8(buf)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let mut rgb = 255;
    for shift in [8, 16, 24] {
        let c = |v: u32| ((v >> shift) & 255) as f32;
        rgb |= ((c(a) * (1. - t) + c(b) * t) as u32) << shift;
    }
    rgb
}
const SKIES: [u32; 6] = [
    0x574780ff, 0x244978ff, 0x923e60ff, 0x216d73ff, 0x6b6296ff, 0xb55035ff,
];
const LIGHT: [u32; 6] = [
    0xffad80ff, 0xffcc97ff, 0xffb6aaff, 0xffdbb3ff, 0xffa291ff, 0xffd17fff,
];
const INK: [u32; 6] = [
    0x28223eff, 0x1b354cff, 0x502338ff, 0x17373aff, 0x282739ff, 0x412332ff,
];

fn scene(x: f32, y: f32, aspect: f32, n: usize) -> u32 {
    let sky = SKIES[n % 6];
    let light = LIGHT[n % 6];
    let ink = INK[n % 6];
    let u = (x - 0.5) * aspect + 0.08 * ((n % 3) as f32 - 1.);
    let v = y - 0.43;
    let dist = (u * u + v * v).sqrt();
    let mut rgb = mix(sky, light, y * 1.6);
    rgb = mix(rgb, 0xffdf94ff, 0.6 - dist);
    if dist < 0.152 {
        rgb = mix(0xfff4caff, 0xffce7fff, v * 3. + 0.5);
    }
    for (sx, sy, r) in [
        (-0.34, 0.24, 0.021),
        (0.41, 0.17, 0.013),
        (0.23, 0.32, 0.01),
        (-0.17, 0.13, 0.008),
        (-0.5, 0.32, 0.008),
    ] {
        if ((u - sx).abs() / r).sqrt() + ((y - sy).abs() / (1.4 * r)).sqrt() < 1. {
            rgb = 0xffebc7ff;
        }
    }
    for i in 0..4 {
        let f = i as f32;
        let edge = 0.53 + 0.055 * f - 0.24 * u.abs()
            + 0.067 * (u * 6. + f * 2.2).cos()
            + 0.021 * (u * 19. + f * 1.5).sin();
        if y > edge {
            rgb = mix(ink, light, 0.72 - 0.18 * f);
        }
    }
    if y > 0.675 {
        let ripple = (y * 730.).sin() * 0.05 + (y * 257.).sin() * 0.025;
        rgb = mix(light, ink, (y - 0.66) * 2.8 + ripple);
        if (u + ripple).abs() < 0.068 && ripple > 0. {
            rgb = mix(0xffebafff, rgb, (y - 0.69) * 3.);
        }
        if y > 0.96 - 0.27 * u.abs() + 0.045 * (u * 11.).sin() {
            rgb = ink;
        }
    }
    rgb
}

pub fn landscape(w: u32, h: u32, n: usize) -> Image {
    paint(w, h, |x, y| scene(x, y, w as f32 / h as f32, n))
}

pub fn strip(w: u32, n: usize) -> Image {
    let paper = [
        0xfff5e6ff, 0x23212cff, 0xf6b8c4ff, 0xc5dcadff, 0xa73f46ff, 0x92bddcff,
    ][n % 6];
    paint(w, w * 3, |x, y| {
        let row = (y - 0.017) * 4.44;
        if (0.05..0.95).contains(&x) && (0.0..4.).contains(&row) && row.fract() < 0.93 {
            return scene(
                (x - 0.05) / 0.9,
                row.fract() / 0.93,
                1.435,
                n + row as usize,
            );
        }
        if y > 0.9 {
            let dx = x - 0.5;
            let dy = 3. * (y - 0.942);
            if (dx.abs() * 11.).sqrt() + (dy.abs() * 10.).sqrt() < 1.
                || (dy.abs() < 0.003 && (0.12..0.36).contains(&dx.abs()))
            {
                return if n % 6 == 0 { 0xeb8792ff } else { 0xfff6dbff };
            }
        }
        paper
    })
}
pub fn flower(n: usize) -> Image {
    paint(152, 152, |x, y| {
        let (a, b) = (x - 0.5, y - 0.5);
        let d = (a * a + b * b).sqrt();
        if d < 0.13 {
            return 0xffb335ff;
        }
        let edge = 0.36 + 0.088 * (b.atan2(a) * (5 + n % 4) as f32).cos();
        if d < edge {
            return [0xff93a6ff, 0xffc976ff, 0x9ce3ceff, 0xb2a9f7ff, 0xff8475ff][n % 5];
        }
        if d < edge + 0.035 {
            return 0xfff8eaff;
        }
        0
    })
}

// Two simple outlines on the same square coordinate system as the live guide.
pub fn pose(n: usize, guide: bool) -> Image {
    let size = if guide { 640 } else { 160 };
    paint(size, size, |x, y| {
        let side = if x < 0.5 { -1.0 } else { 1.0 };
        let gap = [0.143, 0.19, 0.165, 0.174][n % 4];
        let offset = [0., 0.07, -0.05][n % 3];
        let u = x - (0.5 + side * gap);
        let v = y - (0.46 + side * offset);
        let face = (u / 0.123).hypot(v / 0.152);
        let shoulder = (u / 0.205).hypot((v - 0.402) / 0.23);
        if guide {
            return if (face - 1.).abs() < 0.023
                || ((shoulder - 1.).abs() < 0.016 && v < 0.402)
                || (v >= 0.402 && (u.abs() - 0.205).abs() < 0.0035)
            {
                0xffffffff
            } else {
                0
            };
        }
        if face < 1. {
            if (u.abs() - 0.044).hypot(v) < 0.012
                || ((u.hypot(v - 0.028) - 0.034).abs() < 0.006 && v > 0.045)
            {
                return 0x302439ff;
            }
            if v < -0.085 + u * side * 0.4 {
                return 0x51324aff;
            }
            return 0xffdfb7ff;
        }
        if shoulder < 1. || (v > 0.402 && u.abs() < 0.205) {
            return [0xff8d97ff, 0xffc267ff, 0xbda4f7ff, 0x6ad4caff]
                [(n + usize::from(side > 0.)) % 4];
        }
        0
    })
}
