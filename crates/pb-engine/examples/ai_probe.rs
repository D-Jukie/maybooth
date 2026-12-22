//! Đo tốc độ và kiểm tra AI trên ảnh: ai_probe <root> <ảnh...>
use pb_engine::{ai::*, frame::Frame};
use std::{path::Path, time::Instant};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(&a[0]);
    init_runtime(&root.join("runtime/onnxruntime.dll"))?;
    let m = |n: &str| root.join("assets/models").join(n);
    let mut det = Detector::new(&m("face_yunet.onnx"))?;
    let mut tr = Tracker::new(&m("face_landmarks.onnx"))?;
    let mut seg = Segmenter::new(&m("selfie_multiclass.onnx"))?;
    for p in &a[1..] {
        let f = Frame::open(Path::new(p), 1920)?;
        let t = Instant::now();
        let rois = det.detect(&f)?;
        let td = t.elapsed();
        let faces = analyze_still(&mut det, &mut tr, &f)?;
        tr.add_detections(&f, &rois)?;
        tr.update(&f)?;
        let n = 60;
        let t = Instant::now();
        for _ in 0..n { tr.update(&f)?; }
        let tl = t.elapsed() / n;
        seg.reset();
        seg.run(&f, false)?;
        let t = Instant::now();
        let mut mask = vec![];
        for _ in 0..15 { mask = seg.run(&f, true)?; }
        let ts = t.elapsed() / 15;
        let avg = |k: usize| mask.iter().skip(k).step_by(4).map(|v| *v as f32).sum::<f32>() / 65536.0 / 255.0;
        println!("{} {}x{} faces={} det={:.1?} lm={:.2?} seg={:.1?} skin={:.2} hair={:.2} person={:.2} roi={:?}",
            Path::new(p).file_name().unwrap().to_string_lossy(), f.width, f.height, faces.len(), td, tl, ts, avg(0), avg(1), avg(2), rois.first());
    }
    Ok(())
}
