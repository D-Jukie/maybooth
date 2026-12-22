//! So model tách nền: matting_probe <root> <thư mục ra> <model.onnx> <luồng> <ảnh...>
use pb_engine::{ai::*, frame::Frame};
use std::{path::Path, time::Instant};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    init_runtime(&Path::new(&a[0]).join("runtime/onnxruntime.dll"))?;
    let before = pb_engine::memory_mb().1;
    let mut m = Matting::new(Path::new(&a[2]), a[3].parse()?)?;
    for p in &a[4..] {
        let f = Frame::open(Path::new(p), 1920)?;
        let r = m.run(&f, false)?;
        let (t, c) = (Instant::now(), pb_engine::cpu_seconds());
        for _ in 0..20 {
            m.run(&f, false)?;
        }
        println!("{} {}x{} {:.1} ms, CPU {:.0} ms, RAM +{:.0} MB", a[2].rsplit(['/', '\\']).next().unwrap(), r.w, r.h, t.elapsed().as_secs_f32() * 50.0, (pb_engine::cpu_seconds() - c) * 50.0, pb_engine::memory_mb().1 - before);
        image::GrayImage::from_raw(r.w as u32, r.h as u32, r.a).unwrap().save(Path::new(&a[1]).join(format!("{}_{}.png", Path::new(p).file_stem().unwrap().to_string_lossy(), Path::new(&a[2]).file_stem().unwrap().to_string_lossy())))?;
    }
    Ok(())
}
