//! Đo nhận dạng dấu OK trên ảnh: in từng tệp (-v) hoặc tổng theo thư mục. Không lưu, không hiển thị hình.
use pb_engine::{ai::*, frame::Frame, hand::*};
use std::{path::PathBuf, time::Instant};
fn main() -> anyhow::Result<()> {
    let root = std::env::current_dir()?;
    init_runtime(&root.join("runtime/onnxruntime.dll"))?;
    let models = root.join("assets/models");
    let (mut hf, mut det) = (HandFinder::new(&models)?, Detector::new(&models.join("face_yunet.onnx"))?);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verbose = args.iter().any(|a| a == "-v");
    for a in args.iter().filter(|a| *a != "-v") {
        let p = PathBuf::from(a);
        let files: Vec<PathBuf> = if p.is_dir() { std::fs::read_dir(&p)?.flatten().map(|e| e.path()).collect() } else { vec![p.clone()] };
        let (mut n, mut hand, mut ok, mut ms) = (0, 0, 0, 0.0);
        for x in files {
            let Ok(f) = Frame::open(&x, 1920) else { continue };
            let faces: Vec<[f32; 3]> = det.detect(&f)?.iter().map(|r| [r.cx, r.cy, r.side / 1.5 * 0.8]).collect();
            hf.clear();
            let (mut any, mut yes) = (false, false);
            // Ba lượt như app thật: cả khung, quanh người, rồi bám.
            for _ in 0..3 {
                let t = Instant::now();
                let h = hf.look(&f, &faces)?;
                ms += t.elapsed().as_secs_f64() * 1e3 / 3.0;
                any |= !h.is_empty();
                yes |= h.iter().any(Hand::is_ok);
                if verbose {
                    for h in &h {
                        println!("  {:.2} ok {} {}", h.score, h.is_ok(), explain(h));
                    }
                }
            }
            (n, hand, ok) = (n + 1, hand + any as u32, ok + yes as u32);
            if verbose { println!("{} -> {yes}", x.file_name().unwrap().to_string_lossy()) }
        }
        println!("{:<22} {n:>4} ảnh, thấy tay {hand:>4}, OK {ok:>4}, {:.1} ms/lượt", p.file_name().unwrap().to_string_lossy(), ms / n.max(1) as f64);
    }
    Ok(())
}
fn explain(h: &Hand) -> String {
    let w = &h.world;
    let d = |a: usize, b: usize| (0..3).map(|k| (w[a][k] - w[b][k]).powi(2)).sum::<f32>().sqrt();
    let e = |a: usize, b: usize| (h.pts[a][0] - h.pts[b][0]).hypot(h.pts[a][1] - h.pts[b][1]);
    let (palm, flat) = (d(0, 9).max(d(5, 17) * 1.2), e(0, 9).max(e(5, 17) * 1.2));
    let st = |m: usize| d(m, m + 3) / (d(m, m + 1) + d(m + 1, m + 2) + d(m + 2, m + 3));
    format!("chạm {:.2} {:.2} trỏ thẳng {:.2} hở {:.2} tách giữa {:.2} vươn {:.2} | {:.2} {:.2} {:.2}", d(4, 8) / palm, e(4, 8) / flat, st(5), d(8, 5) / palm, d(8, 12) / palm, d(12, 0) / d(8, 0), st(9), st(13), st(17))
}
