//! So CPU với NPU cho từng model: tốc độ, giờ CPU, RAM và độ lệch kết quả.
//! `cargo run --release -p pb-engine --example npu_probe -- <ảnh có khuôn mặt> [thư mục runtime]`
use anyhow::{Context, Result};
use pb_engine::ai::*;
use pb_engine::frame::{Frame, PixelFormat};
use pb_engine::{cpu_seconds, memory_mb};
use std::path::{Path, PathBuf};
use std::time::Instant;

type Run<'a> = Box<dyn FnMut() -> Result<Vec<f32>> + 'a>;

fn open<'a>(name: &str, models: &Path, f: &'a Frame, face: Roi) -> Result<Run<'a>> {
    let p = models.join(format!("{name}.onnx"));
    let bytes = |v: Vec<u8>| v.into_iter().map(f32::from).collect();
    Ok(match name {
        "face_yunet" => { let mut m = Detector::new(&p)?; Box::new(move || Ok(m.detect(f)?.iter().flat_map(|r| [r.cx, r.cy, r.side]).collect())) }
        "face_landmarks" => { let mut m = Landmarker::new(&p)?; Box::new(move || Ok(m.run(f, &face)?.0.iter().flatten().copied().collect())) }
        "selfie_multiclass" => { let mut m = Segmenter::new(&p)?; Box::new(move || Ok(bytes(m.run(f, false)?))) }
        _ => { let mut m = Matting::new(&p, if name == "matting_large" { 4 } else { 2 })?; Box::new(move || Ok(bytes(m.run(f, false)?.a))) }
    })
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut args = std::env::args().skip(1);
    let img = image::open(args.next().context("thiếu đường dẫn ảnh")?)?.resize_to_fill(1920, 1080, image::imageops::FilterType::Triangle).to_rgba8();
    let runtime = args.next().map_or_else(|| root.join("runtime"), PathBuf::from);
    let models = root.join("assets/models");
    init_runtime(&runtime.join("onnxruntime.dll"))?;
    let f = Frame { width: 1920, height: 1080, format: PixelFormat::Rgba, data: img.into_raw(), ..Frame::empty() };
    let face = *Detector::new(&models.join("face_yunet.onnx"))?.detect(&f)?.first().context("ảnh không có khuôn mặt")?;

    let names = ["face_yunet", "face_landmarks", "selfie_multiclass", "matting_medium", "matting_large"];
    let mut cpu: Vec<Vec<f32>> = Vec::new();
    for npu in [false, true] {
        let ram = memory_mb().1;
        use_npu(&npu_library(&runtime), npu)?;
        println!("{} (thư viện +{:.0} MB)", if npu { "NPU" } else { "CPU" }, memory_mb().1 - ram);
        for (i, name) in names.iter().enumerate() {
            let (ram, t) = (memory_mb().1, Instant::now());
            let mut run = open(name, &models, &f, face)?;
            let load = t.elapsed().as_millis();
            let out = run()?;
            let (busy, mut ms) = (cpu_seconds(), Vec::new());
            for _ in 0..60 {
                let t = Instant::now();
                run()?;
                ms.push(t.elapsed().as_secs_f32() * 1e3);
            }
            let busy = (cpu_seconds() - busy) * 1e3 / 60.0;
            ms.sort_by(f32::total_cmp);
            print!("  {name:18} {:5.1} ms, tốn {busy:5.1} ms CPU, RAM +{:.0} MB, mở {load} ms", ms[30], memory_mb().1 - ram);
            if npu {
                let d: Vec<f32> = cpu[i].iter().zip(&out).map(|(a, b)| (a - b).abs()).collect();
                print!(", lệch trung bình {:.3}, lớn nhất {:.1}", d.iter().sum::<f32>() / d.len().max(1) as f32, d.iter().copied().fold(0.0, f32::max));
            } else {
                cpu.push(out);
            }
            println!();
        }
    }
    Ok(())
}
