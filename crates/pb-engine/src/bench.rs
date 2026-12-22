//! Đo sức máy: chạy thử đúng những việc app làm khi xem trực tiếp và khi chụp, trên một hình 1080p tự tạo.
use crate::ai::*;
use crate::filters;
use crate::frame::{Frame, PixelFormat};
use crate::geom::FaceGeom;
use crate::gpu::{Gpu, Job, Pipeline, wgpu};
use crate::params::Params;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;

/// Thời gian từng việc, mili giây.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Speed {
    /// Vẽ trọn một hình 1080p: làm đẹp 2 mặt, xoá phông, màu phim.
    pub gpu: f32,
    /// Bám 478 điểm của một khuôn mặt.
    pub face: f32,
    /// Tách nền khi xem trực tiếp.
    pub matte: f32,
    /// Xử lý xong một ảnh chụp.
    pub photo: f32,
    /// Windows không có driver card đồ hoạ, phải vẽ bằng CPU.
    pub software: bool,
}

/// Mức: 3 rất tốt, 2 tốt, 1 dùng được, 0 chưa đủ. `max` là ngưỡng của ba mức trên.
fn grade(v: f32, max: [f32; 3]) -> i32 {
    max.iter().filter(|m| v <= **m).count() as i32
}
impl Speed {
    /// Số hình mỗi giây làm nổi khi bật mọi hiệu ứng (hai mặt được bám song song).
    pub fn fps(&self) -> f32 {
        1000.0 / (self.gpu + self.face * 1.25 + 1.0)
    }
    pub fn gpu_level(&self) -> i32 {
        if self.software { 0 } else { grade(self.gpu, [24.0, 10.0, 5.0]) }
    }
    pub fn cpu_level(&self) -> i32 {
        grade(self.face, [28.0, 14.0, 8.0]).min(grade(self.matte, [160.0, 75.0, 40.0]))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Gpu,
    Cpu,
    Photo,
}

/// Trung vị thời gian một lần chạy: ít nhất `least` lần và đủ `ms` mili giây. None = bị dừng.
fn time(ms: u128, least: usize, stop: &AtomicBool, mut f: impl FnMut() -> Result<()>) -> Result<Option<f32>> {
    f()?; // lần đầu còn cấp bộ nhớ
    let began = Instant::now();
    let mut v = Vec::new();
    while v.len() < least || began.elapsed().as_millis() < ms {
        if stop.load(Relaxed) {
            return Ok(None);
        }
        let t = Instant::now();
        f()?;
        v.push(t.elapsed().as_secs_f32() * 1e3);
    }
    v.sort_by(f32::total_cmp);
    Ok(Some(v[v.len() / 2]))
}

/// Hình NV12 như camera gửi: nền chuyển sắc có hạt.
fn picture() -> Frame {
    let (w, h) = (1920usize, 1080usize);
    let mut seed = 7u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 28) as usize
    };
    let mut data: Vec<u8> = (0..w * h).map(|i| (60 + i % w * 90 / w + i / w * 60 / h + noise()) as u8).collect();
    data.extend((0..w * h / 2).map(|i| if i % 2 == 0 { 116 } else { 142 }));
    Frame { width: w as u32, height: h as u32, format: PixelFormat::Nv12, data, ..Frame::empty() }
}

/// Chừng 4 giây trên máy khá. `Ok(None)` khi `stop` được bật giữa chừng.
pub fn run(gpu: &Gpu, models: &Path, stop: &AtomicBool, step: impl Fn(Step, f32)) -> Result<Option<Speed>> {
    let frame = picture();
    let rois = [0.32, 0.68].map(|x| Roi { cx: 1920.0 * x, cy: 520.0, side: 620.0, angle: 0.0 });
    let mut speed = Speed { software: gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu, ..Speed::default() };

    step(Step::Cpu, 0.0);
    let mut faces = Vec::new();
    {
        let mut lm = Landmarker::new(&models.join("face_landmarks.onnx"))?;
        for (i, r) in rois.iter().enumerate() {
            let (pts, z, _) = lm.run(&frame, r)?;
            faces.push(FaceGeom::new(&Face { id: i as u32, pts, z, fade: 1.0 }, 1920.0, true));
        }
        let Some(t) = time(500, 8, stop, || lm.run(&frame, &rois[0]).map(|_| ()))? else { return Ok(None) };
        speed.face = t;
    }
    step(Step::Cpu, 0.2);
    let mut quick = Matting::new(&models.join("matting_medium.onnx"), 2)?;
    let Some(t) = time(600, 4, stop, || quick.run(&frame, true).map(|_| ()))? else { return Ok(None) };
    speed.matte = t;
    drop(quick);

    step(Step::Gpu, 0.42);
    {
        let mut pl = Pipeline::new(&gpu.device, &gpu.queue, 1);
        let mut p = Params::auto();
        for (k, v) in [("bg_blur", 60.0), ("glow", 30.0), ("clarity", 20.0)] {
            p.set(k, v);
        }
        let look = filters::LOOKS.iter().find(|l| l.id != "none").unwrap_or(&filters::LOOKS[0]);
        let mut draw = || {
            pl.render(&Job { focus: &[1.0, 1.0], look, look_strength: 0.8, seg: true, temporal: true, mirror: true, ..Job::new(&frame, &faces, &p) });
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            Ok(())
        };
        // Card đồ hoạ đang nghỉ chạy xung thấp: cho nó chạy một lúc rồi mới đo.
        if time(400, 3, stop, &mut draw)?.is_none() {
            return Ok(None);
        }
        step(Step::Gpu, 0.55);
        let Some(t) = time(600, 6, stop, &mut draw)? else { return Ok(None) };
        speed.gpu = t;
    }

    step(Step::Photo, 0.7);
    let mut parts = Segmenter::new(&models.join("selfie_multiclass.onnx"))?;
    let Some(seg) = time(0, 2, stop, || parts.run(&frame, false).map(|_| ()))? else { return Ok(None) };
    drop(parts);
    step(Step::Photo, 0.8);
    let mut fine = Matting::new(&models.join("matting_large.onnx"), 4)?;
    let Some(matte) = time(0, 2, stop, || fine.run(&frame, false).map(|_| ()))? else { return Ok(None) };
    speed.photo = seg + matte + speed.gpu + 15.0; // 15: gộp loạt khung và đọc ảnh về
    step(Step::Photo, 1.0);
    Ok(Some(speed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades() {
        let s = |gpu, face, matte| Speed { gpu, face, matte, ..Speed::default() };
        let fast = s(1.5, 4.0, 20.0);
        assert_eq!((fast.gpu_level(), fast.cpu_level()), (3, 3));
        assert!(fast.fps() > 100.0);
        let slow = s(30.0, 12.0, 200.0);
        assert_eq!((slow.gpu_level(), slow.cpu_level()), (0, 0));
        assert_eq!(s(9.0, 12.0, 60.0).cpu_level(), 2);
        assert_eq!(Speed { software: true, ..fast }.gpu_level(), 0);
    }

    #[test]
    fn measures_this_machine() {
        let Ok(gpu) = Gpu::new() else { return eprintln!("bỏ qua: máy không có GPU") };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        init_runtime(&root.join("runtime/onnxruntime.dll")).unwrap();
        let t = Instant::now();
        let last = std::cell::Cell::new(-1.0);
        let s = run(&gpu, &root.join("assets/models"), &AtomicBool::new(false), |_, p| assert!(p > last.replace(p))).unwrap().unwrap();
        println!("{s:?}, {:.0} hình/giây, mức CPU {} GPU {}, đo hết {:.1} giây", s.fps(), s.cpu_level(), s.gpu_level(), t.elapsed().as_secs_f32());
        assert!(s.gpu > 0.0 && s.face > 0.0 && s.matte > 0.0 && s.photo > s.gpu);
        assert_eq!(last.get(), 1.0);
        assert_eq!(run(&gpu, &root.join("assets/models"), &AtomicBool::new(true), |_, _| ()).unwrap(), None);
    }
}
