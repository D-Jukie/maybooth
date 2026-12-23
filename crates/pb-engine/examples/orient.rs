//! Chẩn đoán camera bằng số: chế độ gốc, chiều ảnh, hình có đứng yên không. Không lưu, không hiển thị hình.
use pb_engine::{ai::*, camera::*, frame::*};
use std::{collections::HashSet, sync::Arc, time::*};
fn main() -> anyhow::Result<()> {
    let root = std::env::current_dir()?;
    init_runtime(&root.join("runtime/onnxruntime.dll"))?;
    let mut det = Detector::new(&root.join("assets/models/face_yunet.onnx"))?;
    for d in list_devices()? {
        println!("== {}\n{}", d.name, describe(&d.link).unwrap_or_else(|e| format!("{e:#}")));
        let mb = Arc::new(Mailbox::default());
        let _cam = Camera::open(d.link, None, Default::default(), Default::default(), mb.clone(), |e| if let CameraEvent::Failed(m) = e { println!("lỗi: {m}") });
        let (t, mut last, mut n) = (Instant::now(), None::<Arc<Frame>>, 0u32);
        while t.elapsed() < Duration::from_secs(5) {
            let Some(f) = mb.take(Duration::from_millis(100)) else { continue };
            n += 1;
            if n % 30 == 5 {
                let diff = last.as_ref().map(|l| l.data.iter().zip(&f.data).step_by(97).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / (f.data.len() / 97) as f64);
                let colors: HashSet<&[u8]> = f.data.chunks_exact(4).step_by(13).collect();
                println!("{}x{} khác khung trước {diff:?}, {} màu, chiều đúng: {:?}", f.width, f.height, colors.len(), det.upright(&f)?);
                last = Some(f);
            }
        }
        println!("{:.1} fps", n as f64 / t.elapsed().as_secs_f64());
    }
    Ok(())
}
