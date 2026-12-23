//! cargo run -p pb-engine --example ar3d_preview -- . group.jpg out.png [id] [--mirror] [--bench]
//! For GLB pass a library/ar/<id> directory as id, or use --thumb library/ar/<id>.
//! Use --portrait for headroom on a single tightly cropped synthetic portrait.
//! Pass the synthetic faces directory instead of a file to vary the portrait per item.
//! Without an id, make a 4x3 contact sheet. Bench times only the AR commands.
use image::{RgbaImage, imageops};
use pb_engine::{
    ai::*,
    ar3d::{Ar3d, Fit, Head, Input, Model3d, thumbnail},
    frame::Frame,
    geom::FaceGeom,
    gpu::{Ar3dJob, Gpu, Job, Pipeline},
    params::Params,
};
use std::path::Path;
use wgpu::*;
const ITEMS: [&str; 12] = [
    "heart-glasses",
    "sunglasses",
    "round-glasses",
    "princess-crown",
    "santa-hat",
    "reindeer-antlers",
    "blossom-headband",
    "non-la",
    "angel-halo",
    "cat-ears",
    "bunny-ears",
    "bear-ears",
];

fn bench(d: &Device, q: &Queue, ar: &mut Ar3d, input: &Input, to: &TextureView) -> anyhow::Result<()> {
    const N: u32 = 64;
    let qs = d.create_query_set(&QuerySetDescriptor { label: None, ty: QueryType::Timestamp, count: N * 2 });
    let size = N as u64 * 16;
    let buf = |usage| d.create_buffer(&BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let resolve = buf(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC);
    let read = buf(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let mut e = d.create_command_encoder(&Default::default());
    for i in 0..N {
        e.write_timestamp(&qs, i * 2);
        ar.render(d, q, &mut e, input, to);
        e.write_timestamp(&qs, i * 2 + 1);
    }
    e.resolve_query_set(&qs, 0..N * 2, &resolve, 0);
    e.copy_buffer_to_buffer(&resolve, 0, &read, 0, size);
    q.submit([e.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read.slice(..).map_async(MapMode::Read, move |v| {
        let _ = tx.send(v);
    });
    d.poll(PollType::wait_indefinitely())?;
    rx.recv()??;
    let data = read.slice(..).get_mapped_range()?;
    let mut ms: Vec<_> = bytemuck::cast_slice::<u8, u64>(&data)
        .chunks_exact(2)
        .skip(8)
        .map(|t| (t[1] - t[0]) as f64 * q.get_timestamp_period() as f64 / 1e6)
        .collect();
    ms.sort_by(f64::total_cmp);
    println!("{:20} median {:0.3} ms   p95 {:0.3} ms", input.item, ms[ms.len() / 2], ms[ms.len() * 95 / 100]);
    Ok(())
}
// The synthetic portraits are tight square crops. Give tall items headroom
// by stretching the background at the boundary, before detection/rendering.
fn portrait(path: &Path) -> anyhow::Result<Frame> {
    let src = image::open(path)?.to_rgba8();
    let (w, h) = src.dimensions();
    let top = h * 38 / 100;
    let pad = w / 20;
    let canvas = RgbaImage::from_fn(w + 2 * pad, h + top, |x, y| {
        let sx = if x < pad {
            pad - x
        } else if x >= pad + w {
            2 * w + pad - 1 - x
        } else {
            x - pad
        };
        if y >= top {
            return *src.get_pixel(sx, y - top);
        }
        let t = ((top - y) as f32 / (h as f32 * 0.096)).min(1.);
        let u = sx as f32 / w as f32;
        let a = src.get_pixel(w / 24, 0);
        let b = src.get_pixel(w - w / 24 - 1, 0);
        let rx = ((u - 0.5) / (1. - 0.92 * t * t) + 0.5).clamp(0.01, 0.99);
        let p = src.get_pixel((rx * w as f32) as u32, (top - y) / 3);
        let fade = t * t * (3. - 2. * t);
        image::Rgba(std::array::from_fn(|k| ((1. - fade) * p[k] as f32 + fade * (a[k] as f32 * (1. - u) + b[k] as f32 * u)) as u8))
    });
    Ok(Frame::from_image(canvas.into(), 2560))
}
use std::{fs, sync::Arc};
fn load(path: &Path) -> anyhow::Result<Arc<Model3d>> {
    #[derive(serde::Deserialize)]
    struct Item {
        fit: Fit,
        model: String,
    }
    let item: Item = serde_json::from_slice(&fs::read(path.join("item.json"))?)?;
    anyhow::ensure!(item.model == "model.glb", "expected model.glb");
    let data = fs::read(path.join(item.model))?;
    Ok(Arc::new(Model3d::load(&data, item.fit)?))
}
fn thumb(path: &Path) -> anyhow::Result<()> {
    let model = load(path)?;
    let gpu = Gpu::new()?;
    let (d, q) = (&gpu.device, &gpu.queue);
    let pl = Pipeline::new(d, q, 1);
    let size = 960;
    let out = d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut enc = d.create_command_encoder(&Default::default());
    thumbnail(d, q, &mut enc, &model, &out.create_view(&Default::default()), size);
    q.submit([enc.finish()]);
    let mut img = imageops::resize(&pl.read_back(&out)?, 320, 320, imageops::FilterType::Lanczos3);
    for px in img.pixels_mut() {
        let a = px[3] as u32;
        for c in &mut px.0[..3] {
            *c = if a < 2 { 0 } else { ((*c as u32 * 255 + a / 2) / a).min(255) as u8 };
        }
    }
    // The image crate's WebP encoder is lossless. Reduce low bits only when
    // necessary to keep heavily textured thumbnails under the library limit.
    for bits in 0..=6 {
        let mut data = Vec::new();
        let reduced = RgbaImage::from_fn(320, 320, |x, y| {
            let mut p = *img.get_pixel(x, y);
            for c in &mut p.0[..3] {
                let levels = 255 >> bits;
                *c = (((*c as u32 * levels + 127) / 255) * 255 / levels) as u8;
            }
            p
        });
        image::codecs::webp::WebPEncoder::new_lossless(&mut data).encode(&reduced, 320, 320, image::ExtendedColorType::Rgba8)?;
        if data.len() < 60_000 {
            println!("{}: {} bytes", path.display(), data.len());
            fs::write(path.join("thumb.webp"), data)?;
            return Ok(());
        }
    }
    anyhow::bail!("thumbnail exceeds 60 KB")
}
fn main() -> anyhow::Result<()> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a.len() == 2 && a[0] == "--thumb" {
        return thumb(Path::new(&a[1]));
    }
    anyhow::ensure!(a.len() >= 3, "ar3d_preview <root> <image> <out.png> [id] [--mirror] [--bench]");
    let mirror = a.iter().any(|s| s == "--mirror");
    let measure = a.iter().any(|s| s == "--bench");
    let single = a[3..].iter().find(|s| !s.starts_with("--"));
    let imported = single.filter(|s| !Ar3d::has(s)).map(|s| load(Path::new(s))).transpose()?;
    let model = imported.as_ref();
    let root = Path::new(&a[0]);
    init_runtime(&root.join("runtime/onnxruntime.dll"))?;
    let m = |n: &str| root.join("assets/models").join(n);
    let (mut det, mut tr, mut seg) = (
        Detector::new(&m("face_yunet.onnx"))?,
        Tracker::new(&m("face_landmarks.onnx"))?,
        Segmenter::new(&m("selfie_multiclass.onnx"))?,
    );
    let gpu = Gpu::new()?;
    let extra = if measure {
        Some(pollster::block_on(gpu.adapter.request_device(&DeviceDescriptor {
            required_features: Features::TIMESTAMP_QUERY | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
            required_limits: gpu.adapter.limits(),
            ..Default::default()
        }))?)
    } else {
        None
    };
    let (d, q) = extra.as_ref().map_or((&gpu.device, &gpu.queue), |(d, q)| (d, q));
    let mut pl = Pipeline::new(d, q, 1);
    let source = Path::new(&a[1]);
    let gallery = source.is_dir();
    let mut sheet = RgbaImage::from_pixel(4 * 420 + 5 * 6, 3 * 540 + 4 * 6, image::Rgba([25, 23, 26, 255]));
    let mut ar = Ar3d::new(d, q);
    let portraits = [2005, 605, 205, 2005, 1605, 1405, 2005, 5, 605, 2005, 1405, 1605];
    let items = if model.is_some() { vec![single.unwrap().as_str()] } else { ITEMS.to_vec() };
    for n in 0..if gallery { items.len() } else { 1 } {
        if gallery && single.is_some_and(|s| s != items[n]) {
            continue;
        }
        let f = if gallery {
            portrait(&source.join(format!("s{}.jpg", portraits[n])))?
        } else if a.iter().any(|v| v == "--portrait") {
            portrait(source)?
        } else {
            Frame::open(source, 2560)?
        };
        let mut faces: Vec<_> =
            analyze_still(&mut det, &mut tr, &f)?.iter().map(|face| FaceGeom::new(face, f.width as f32, mirror)).collect();
        anyhow::ensure!(!faces.is_empty(), "No faces");
        faces.sort_by(|a, b| a.center()[0].total_cmp(&b.center()[0]));
        let seg = seg.run(&f, false)?;
        pl.set_seg(&seg);
        let params = Params::neutral();
        let focus = vec![1.; faces.len()];
        let job = |ar3d| Job { focus: &focus, mirror, seg: true, ar3d, ..Job::new(&f, &faces, &params) };
        let heads: Vec<_> = faces
            .iter()
            .enumerate()
            .map(|(i, h)| Head { id: i as u32, pts: &h.pts, z: &h.z, fade: 1., mirrored: mirror })
            .collect();
        println!("{}x{} {} faces {}", f.width, f.height, heads.len(), gpu.adapter.get_info().name);
        let targets = measure.then(|| {
            let texture = |width, height, usage| {
                d.create_texture(&TextureDescriptor {
                    label: None,
                    size: Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: TextureFormat::Rgba8Unorm,
                    usage: usage | TextureUsages::COPY_DST,
                    view_formats: &[],
                })
            };
            let mut mask = RgbaImage::from_raw(256, 256, seg).unwrap();
            if mirror {
                imageops::flip_horizontal_in_place(&mut mask);
            }
            let mask = imageops::resize(&mask, f.width / 2, f.height / 2, imageops::FilterType::Triangle);
            let mt = texture(mask.width(), mask.height(), TextureUsages::TEXTURE_BINDING);
            q.write_texture(
                mt.as_image_copy(),
                &mask,
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(mask.width() * 4), rows_per_image: None },
                mt.size(),
            );
            let out = texture(f.width, f.height, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC);
            (mt, out)
        });

        for (i, item) in items.iter().copied().enumerate() {
            if gallery && i != n || single.is_some_and(|s| s != item) {
                continue;
            }
            let rendered = pl.render(&job(Some(Ar3dJob { item, model, heads: &heads, time: 1. })));
            let img = pl.read_back(&rendered)?;
            if single.is_some() {
                img.save(&a[2])?;
            } else {
                let j = [0, 1, 2, 0, 2, 3, 0, 0, 1, 0, 2, 3][i] % heads.len();
                let [cx, cy] = heads[j].pts[168];
                let cw = (f.width / heads.len() as u32).min(f.height * 7 / 9)
                    * if i < 3 {
                        72
                    } else if gallery && !matches!(i, 4 | 7 | 10) {
                        83
                    } else {
                        100
                    }
                    / 100;
                let ch = cw * 9 / 7;
                let x = if gallery {
                    (f.width - cw) / 2
                } else if heads.len() == 4 && i >= 3 {
                    cw * j as u32
                } else {
                    ((cx as u32).saturating_sub(cw / 2)).min(f.width - cw)
                };
                let y = ((cy as u32).saturating_sub(
                    ch * if i < 3 {
                        44
                    } else if gallery {
                        if matches!(i, 3 | 6 | 9 | 11) { 52 } else { 62 }
                    } else {
                        57
                    } / 100,
                ))
                .min(f.height - ch);
                let tile =
                    imageops::resize(&imageops::crop_imm(&img, x, y, cw, ch).to_image(), 420, 540, imageops::FilterType::Lanczos3);
                imageops::replace(&mut sheet, &tile, 6 + (i % 4) as i64 * 426, 6 + (i / 4) as i64 * 546);
            }
            if let Some((mt, out)) = &targets {
                let view = out.create_view(&Default::default());
                let scene = pl.render(&job(None));
                let input = Input {
                    model,
                    heads: &heads,
                    size: [f.width, f.height],
                    item,
                    scene: &scene.create_view(&Default::default()),
                    mask: &mt.create_view(&Default::default()),
                    time: 1.,
                };
                let mut e = d.create_command_encoder(&Default::default());
                e.copy_texture_to_texture(scene.as_image_copy(), out.as_image_copy(), out.size());
                q.submit([e.finish()]);
                bench(d, q, &mut ar, &input, &view)?;
            }
        }
    }
    if single.is_none() {
        sheet.save(&a[2])?
    }
    ar.release();
    Ok(())
}
