//! Kiểm tra camera thật: liệt kê chế độ, đo tốc độ và tìm mặt. Không lưu, không hiển thị hình nào.
use pb_engine::{ai::*, camera::*, frame::Mailbox};
use std::{path::Path, sync::Arc, time::*};
fn main() -> anyhow::Result<()> {
    let root = std::env::args().nth(1).unwrap_or(".".into());
    let root = Path::new(&root);
    init_runtime(&root.join("runtime/onnxruntime.dll"))?;
    let mut det = Detector::new(&root.join("assets/models/face_yunet.onnx"))?;
    for d in list_devices()? {
        println!("== {}", d.name);
        let mb = Arc::new(Mailbox::default());
        let _c = Camera::open(d.link, None, Default::default(), Default::default(), mb.clone(), |e| match e {
            CameraEvent::Opened { modes, active } => println!("chế độ: {:?}, dùng {}", modes.iter().map(|m| m.label()).collect::<Vec<_>>(), modes[active].label()),
            CameraEvent::Tuned { dials, .. } => println!("chỉnh được: {dials:?}"),
            CameraEvent::Aimed(_) => {}
            CameraEvent::Failed(m) => println!("LỖI: {m}"),
        });
        let (t, mut n, mut last) = (Instant::now(), 0, None);
        while t.elapsed() < Duration::from_secs(5) {
            if let Some(f) = mb.take(Duration::from_millis(100)) {
                n += 1;
                last = Some(f);
            }
        }
        if let Some(f) = last {
            let mean = (0..400).map(|i| f.sample((i % 20) as f32 * f.width as f32 / 20.0, (i / 20) as f32 * f.height as f32 / 20.0)[1]).sum::<f32>() / 400.0;
            println!("{n} khung / 5 giây, {}×{}, độ sáng TB {mean:.2}, thấy {} mặt", f.width, f.height, det.detect(&f)?.len());
            // Hồ sơ sáng theo hàng, để đối chiếu chiều ảnh với công cụ khác.
            let rows: Vec<i32> = (0..12).map(|r| ((0..160).map(|x| { let c = f.sample((x as f32 + 0.5) * f.width as f32 / 160.0, (r as f32 + 0.5) * f.height as f32 / 12.0); 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] }).sum::<f32>() / 160.0 * 255.0) as i32).collect();
            println!("hàng trên->dưới: {rows:?}");
        } else {
            println!("không nhận được khung nào");
        }
    }
    Ok(())
}
