use pb_engine::{ai::*, frame::Frame}; use std::{path::Path, time::Instant};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let root = Path::new(&a[0]);
    init_runtime(&std::path::PathBuf::from(std::env::var("PB_ORT").unwrap_or("runtime/onnxruntime.dll".into())))?;
    let mut lm = Landmarker::new(&root.join("assets/models/face_landmarks.onnx"))?;
    let mut sg = Segmenter::new(&root.join("assets/models/selfie_multiclass.onnx"))?;
    let f = Frame::open(Path::new(&a[1]), 1920)?; let w = f.width as f32;
    let r = Roi{cx:w*0.12,cy:f.height as f32*0.52,side:w*0.27,angle:0.02};
    let time = |n: u32, g: &mut dyn FnMut()| { g(); g(); let t = Instant::now(); for _ in 0..n { g() } t.elapsed().as_secs_f64()*1e3 / n as f64 };
    let mut b = vec![];
    println!("crop {:.2} stretch {:.2} lm {:.2} seg {:.2} ms",
        time(40, &mut || f.crop_rotated(r.cx, r.cy, r.side, r.angle, 256, &mut b)),
        time(40, &mut || f.stretch([256, 256], &mut vec![])),
        time(80, &mut || { lm.run(&f, &r).unwrap(); }), time(15, &mut || { sg.run(&f, true).unwrap(); }));
    let (ws, pv) = pb_engine::memory_mb();
    println!("  RAM: working set {ws:.0} MB, private {pv:.0} MB");
    Ok(())
}
