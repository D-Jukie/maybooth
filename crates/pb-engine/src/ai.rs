//! AI trên CPU: phát hiện mặt (YuNet), 478 điểm mốc (MediaPipe), tách người/tóc/da.
//! Khung camera vốn nằm ở RAM nên suy luận tại CPU tránh được vòng copy CPU->GPU->CPU.
//! Việc chạy nền chuyển sang NPU được (`use_npu`); điểm mốc luôn ở CPU vì phải xong trong từng khung hình.
use crate::frame::Frame;
use anyhow::{Context, Result, anyhow};
use ort::environment::Environment;
use ort::memory::DeviceType;
use ort::session::{Session, builder::{AutoDevicePolicy, GraphOptimizationLevel}};
use ort::value::TensorRef;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const N_PTS: usize = 478;
pub const MAX_FACES: usize = 6;
pub const SEG: usize = 256;

pub type Pts = Box<[[f32; 2]; N_PTS]>;
/// Độ sâu từng điểm mốc, cùng đơn vị điểm ảnh với x/y; nhỏ hơn = gần camera hơn, gốc ở tâm đầu.
pub type Depth = Box<[f32; N_PTS]>;

static ENV: std::sync::OnceLock<Environment> = std::sync::OnceLock::new();

pub fn session(path: &Path, threads: usize) -> Result<Session> {
    let e = |e: ort::Error<_>| anyhow!("{e}");
    let env = ENV.get().ok_or_else(|| anyhow!("chưa khởi tạo ONNX Runtime"))?;
    Session::builder(env)
        .map_err(|e| anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(e)?
        // Có thư viện NPU trong tiến trình thì ONNX Runtime tự chọn NPU cho mọi phiên: phải nói rõ là CPU.
        .with_auto_device(AutoDevicePolicy::PreferCPU)
        .map_err(e)?
        .with_intra_threads(threads)
        .map_err(e)?
        // Không quay vòng chờ: nhường CPU/điện giữa các khung.
        .with_intra_op_spinning(false)
        .map_err(e)?
        .with_memory_pattern(false)
        .map_err(e)?
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
        .map_err(e)?
        .commit_from_file(path)
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("nạp model {}", path.display()))
}

/// Đang ưu tiên NPU cho những việc chạy nền (tìm mặt, tách nền, tách da và tóc).
static NPU: AtomicBool = AtomicBool::new(false);
const OPENVINO: &str = "OpenVINOExecutionProvider";

/// Thư viện nối ONNX Runtime với NPU của Intel, nằm cạnh `onnxruntime.dll`.
pub fn npu_library(runtime: &Path) -> PathBuf {
    runtime.join("openvino").join("onnxruntime_providers_openvino_plugin.dll")
}

/// Bật/tắt NPU cho các phiên mở SAU lúc gọi. Thư viện chỉ nạp ở lần bật đầu tiên.
pub fn use_npu(library: &Path, on: bool) -> Result<()> {
    static LOADED: Mutex<bool> = Mutex::new(false);
    NPU.store(false, Relaxed);
    if !on {
        return Ok(());
    }
    let env = ENV.get().context("chưa khởi tạo ONNX Runtime")?;
    let mut loaded = LOADED.lock().unwrap();
    if !*loaded {
        env.register_ep_library(OPENVINO, library).map_err(|e| anyhow!("{e}"))?;
        *loaded = true;
    }
    anyhow::ensure!(npu(env).is_some(), "không thấy NPU");
    NPU.store(true, Relaxed);
    Ok(())
}

fn npu(env: &Environment) -> Option<ort::device::Device<'_>> {
    env.devices().find(|d| d.hardware_device().ty() == DeviceType::NPU && d.ep().is_ok_and(|n| n == OPENVINO))
}

/// Phiên cho việc chạy nền: trên NPU nếu đang bật, model nào NPU không nhận thì chạy CPU như thường.
fn background_session(path: &Path, threads: usize) -> Result<Session> {
    if NPU.load(Relaxed) {
        match npu_session(path) {
            Ok(s) => return Ok(s),
            Err(e) => eprintln!("NPU không chạy được {}: {e}", path.display()),
        }
    }
    session(path, threads)
}

fn npu_session(path: &Path) -> Result<Session> {
    let e = |e: ort::Error<_>| anyhow!("{e}");
    let env = ENV.get().context("chưa khởi tạo ONNX Runtime")?;
    Session::builder(env)
        .map_err(|e| anyhow!("{e}"))?
        .with_intra_threads(1)
        .map_err(e)?
        .with_intra_op_spinning(false)
        .map_err(e)?
        .with_devices(npu(env), None)
        .map_err(e)?
        // Chạy trọn trên NPU hoặc không dùng: chia đôi với CPU thì chậm hơn cả hai.
        .with_config_entry("session.disable_cpu_ep_fallback", "1")
        .map_err(e)?
        .commit_from_file(path)
        .map_err(|e| anyhow!("{e}"))
}

pub fn init_runtime(dll: &Path) -> Result<()> {
    if ENV.get().is_none() {
        let env = ort::init_from(dll).map_err(|e| anyhow!("{e}"))?.with_telemetry(false).build().map_err(|e| anyhow!("{e}"))?;
        let _ = ENV.set(env);
    }
    Ok(())
}

/// Vùng vuông xoay quanh mặt, đơn vị điểm ảnh.
#[derive(Clone, Copy, Debug)]
pub struct Roi {
    pub cx: f32,
    pub cy: f32,
    pub side: f32,
    pub angle: f32,
}

// ---------------------------------------------------------------- phát hiện mặt

pub struct Detector {
    s: Session,
    buf: Vec<f32>,
}

const DET: usize = 640;

impl Detector {
    pub fn new(path: &Path) -> Result<Self> {
        Ok(Self { s: background_session(path, 4)?, buf: Vec::new() })
    }

    pub fn detect(&mut self, f: &Frame) -> Result<Vec<Roi>> {
        Ok(self.detect_scored(f)?.into_iter().map(|d| d.0).collect())
    }

    /// Chiều đúng của hình: thử cả bốn hướng, hướng nào nhìn rõ mặt nhất là hướng đứng thẳng.
    /// (Bộ dò vẫn thấy mặt lộn ngược nhưng kém chắc chắn hơn, còn góc nghiêng nó báo thì không tin được.)
    /// `None` khi không thấy mặt hoặc chưa phân định được.
    pub fn upright(&mut self, f: &Frame) -> Result<Option<u8>> {
        let mut score = [0.0f32; 4];
        let mut turned = Frame::empty();
        for k in 0..4u8 {
            f.rotate_into(k, &mut turned);
            score[k as usize] = self.detect_scored(&turned)?.iter().map(|d| d.1).sum();
        }
        let best = (0..4).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap();
        let next = (0..4).filter(|k| *k != best).map(|k| score[k]).fold(0.0, f32::max);
        Ok((score[best] - next > 0.012).then_some(best as u8))
    }

    /// Kèm độ tin cậy 0..1 của từng mặt.
    pub fn detect_scored(&mut self, f: &Frame) -> Result<Vec<(Roi, f32)>> {
        let scale = f.letterbox_bgr(DET, &mut self.buf);
        let input = TensorRef::from_array_view(([1usize, 3, DET, DET], self.buf.as_slice()))?;
        let out = self.s.run(ort::inputs![input])?;
        let mut cand: Vec<(f32, [f32; 4], [f32; 4])> = Vec::new();
        for stride in [8usize, 16, 32] {
            let get = |n: &str| -> Result<&[f32]> { Ok(out[format!("{n}_{stride}").as_str()].try_extract_tensor::<f32>()?.1) };
            let (cls, obj, bbox, kps) = (get("cls")?, get("obj")?, get("bbox")?, get("kps")?);
            let cols = DET / stride;
            for i in 0..cols * cols {
                let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
                if score < 0.72 {
                    continue;
                }
                let (c, r, s) = ((i % cols) as f32, (i / cols) as f32, stride as f32);
                let b = &bbox[i * 4..i * 4 + 4];
                let k = &kps[i * 10..i * 10 + 10];
                let (w, h) = (b[2].exp() * s, b[3].exp() * s);
                cand.push((
                    score,
                    [(c + b[0]) * s, (r + b[1]) * s, w, h],
                    [(k[0] + c) * s, (k[1] + r) * s, (k[2] + c) * s, (k[3] + r) * s],
                ));
            }
        }
        cand.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut keep: Vec<(f32, [f32; 4], [f32; 4])> = Vec::new();
        for c in cand {
            if keep.iter().all(|k| iou(&k.1, &c.1) < 0.35) {
                keep.push(c);
            }
        }
        // Người đứng gần (mặt to) được ưu tiên khi đông.
        keep.sort_by(|a, b| b.1[2].total_cmp(&a.1[2]));
        Ok(keep
            .into_iter()
            .take(MAX_FACES)
            .map(|(score, b, e)| {
                let angle = (e[3] - e[1]).atan2(e[2] - e[0]);
                (Roi { cx: b[0] / scale, cy: b[1] / scale, side: b[2].max(b[3]) * 1.5 / scale, angle }, score)
            })
            .collect())
    }
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let ov = |ac: f32, aw: f32, bc: f32, bw: f32| ((ac + aw / 2.0).min(bc + bw / 2.0) - (ac - aw / 2.0).max(bc - bw / 2.0)).max(0.0);
    let i = ov(a[0], a[2], b[0], b[2]) * ov(a[1], a[3], b[1], b[3]);
    i / (a[2] * a[3] + b[2] * b[3] - i).max(1e-6)
}

// ---------------------------------------------------------------- điểm mốc

pub struct Landmarker {
    s: Session,
    buf: Vec<f32>,
    pts_out: String,
    score_out: String,
}

impl Landmarker {
    pub fn new(path: &Path) -> Result<Self> {
        let s = session(path, 1)?;
        let len = |o: &ort::value::Outlet| o.dtype().tensor_shape().map(|d| d.iter().map(|v| v.abs()).product::<i64>()).unwrap_or(0);
        let pts_out = s.outputs().iter().find(|o| len(o) == (N_PTS * 3) as i64).ok_or_else(|| anyhow!("model điểm mốc sai định dạng"))?.name().to_owned();
        let score_out = s.outputs().iter().find(|o| len(o) == 1 && o.name() == "Identity_1").ok_or_else(|| anyhow!("model điểm mốc thiếu điểm tin cậy"))?.name().to_owned();
        Ok(Self { s, buf: Vec::new(), pts_out, score_out })
    }

    /// Trả về điểm mốc theo toạ độ khung và độ tin cậy 0..1.
    pub fn run(&mut self, f: &Frame, roi: &Roi) -> Result<(Pts, Depth, f32)> {
        f.crop_rotated(roi.cx, roi.cy, roi.side, roi.angle, 256, &mut self.buf);
        let input = TensorRef::from_array_view(([1usize, 256, 256, 3], self.buf.as_slice()))?;
        let out = self.s.run(ort::inputs![input])?;
        let raw = out[self.pts_out.as_str()].try_extract_tensor::<f32>()?.1;
        let score = out[self.score_out.as_str()].try_extract_tensor::<f32>()?.1[0];
        let score = 1.0 / (1.0 + (-score).exp());
        let (s, c) = roi.angle.sin_cos();
        let k = roi.side / 256.0;
        let mut p: Pts = Box::new([[0.0; 2]; N_PTS]);
        let mut z: Depth = Box::new([0.0; N_PTS]);
        for (i, o) in p.iter_mut().enumerate() {
            z[i] = raw[i * 3 + 2] * k;
            let (x, y) = ((raw[i * 3] - 128.0) * k, (raw[i * 3 + 1] - 128.0) * k);
            *o = [roi.cx + x * c - y * s, roi.cy + x * s + y * c];
        }
        Ok((p, z, score))
    }
}

pub fn roi_from_pts(p: &Pts) -> Roi {
    let angle = (p[263][1] - p[33][1]).atan2(p[263][0] - p[33][0]);
    let (s, c) = angle.sin_cos();
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in p.iter() {
        let r = [q[0] * c + q[1] * s, -q[0] * s + q[1] * c];
        for k in 0..2 {
            lo[k] = lo[k].min(r[k]);
            hi[k] = hi[k].max(r[k]);
        }
    }
    let (mx, my) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    Roi { cx: mx * c - my * s, cy: mx * s + my * c, side: (hi[0] - lo[0]).max(hi[1] - lo[1]) * 1.5, angle }
}

pub fn face_width(p: &Pts) -> f32 {
    (p[454][0] - p[234][0]).hypot(p[454][1] - p[234][1]).max((p[152][0] - p[10][0]).hypot(p[152][1] - p[10][1]) * 0.55).max(1.0)
}

/// Lọc One-Euro: đứng yên thì mượt không rung, cử động nhanh thì bám sát không trễ.
struct Track {
    id: u32,
    pts: Pts,
    z: Depth,
    vel: Pts,
    misses: u32,
    /// Hiện dần / ẩn dần để hiệu ứng không bật tắt đột ngột.
    fade: f32,
}

#[derive(Clone)]
pub struct Face {
    pub id: u32,
    pub pts: Pts,
    pub z: Depth,
    pub fade: f32,
}
impl Face {
    /// Cùng khuôn mặt trên hình được phóng `k` lần.
    pub fn scaled(&self, k: f32) -> Self {
        let mut f = self.clone();
        f.pts.iter_mut().flatten().for_each(|v| *v *= k);
        f.z.iter_mut().for_each(|v| *v *= k);
        f
    }
}

pub struct Tracker {
    path: std::path::PathBuf,
    /// Mỗi mặt một phiên đơn luồng, tạo khi cần: N mặt chạy song song, tốn gần bằng 1 mặt.
    lms: Vec<Landmarker>,
    tracks: Vec<Track>,
    next_id: u32,
    last: Option<std::time::Instant>,
}

impl Tracker {
    pub fn new(path: &Path) -> Result<Self> {
        Ok(Self { path: path.to_owned(), lms: vec![Landmarker::new(path)?], tracks: Vec::new(), next_id: 0, last: None })
    }
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.last = None;
    }
    pub fn count(&self) -> usize {
        self.tracks.len()
    }

    /// Gộp kết quả phát hiện: chỉ thêm mặt chưa được bám.
    pub fn add_detections(&mut self, f: &Frame, rois: &[Roi]) -> Result<()> {
        for r in rois {
            if self.tracks.len() >= MAX_FACES {
                break;
            }
            let known = self.tracks.iter().any(|t| {
                let q = roi_from_pts(&t.pts);
                (q.cx - r.cx).hypot(q.cy - r.cy) < 0.35 * q.side.max(r.side)
            });
            if known {
                continue;
            }
            let (p, _, _) = self.lms[0].run(f, r)?;
            // Lượt hai với vùng cắt chuẩn theo điểm mốc cho kết quả chính xác hơn.
            let (p, z, score) = self.lms[0].run(f, &roi_from_pts(&p))?;
            if score > 0.5 {
                self.next_id = self.next_id.wrapping_add(1);
                self.tracks.push(Track { id: self.next_id, pts: p, z, vel: Box::new([[0.0; 2]; N_PTS]), misses: 0, fade: 0.0 });
            }
        }
        Ok(())
    }

    pub fn update(&mut self, f: &Frame) -> Result<Vec<Face>> {
        let dt = self.last.map(|l| f.arrived.saturating_duration_since(l).as_secs_f32()).unwrap_or(1.0 / 60.0).clamp(1.0 / 240.0, 0.1);
        self.last = Some(f.arrived);
        while self.lms.len() < self.tracks.len() {
            self.lms.push(Landmarker::new(&self.path)?);
        }
        let rois: Vec<Roi> = self.tracks.iter().map(|t| roi_from_pts(&t.pts)).collect();
        let results: Vec<Result<(Pts, Depth, f32)>> = match rois.len() {
            0 => Vec::new(),
            1 => vec![self.lms[0].run(f, &rois[0])],
            _ => std::thread::scope(|s| {
                let hs: Vec<_> = self.lms.iter_mut().zip(&rois).map(|(lm, r)| s.spawn(move || lm.run(f, r))).collect();
                hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(anyhow!("luồng điểm mốc lỗi")))).collect()
            }),
        };
        for (t, r) in self.tracks.iter_mut().zip(results) {
            let (p, z, score) = r?;
            if score < 0.4 {
                t.misses += 1;
                t.fade = (t.fade - dt * 8.0).max(0.0);
                continue;
            }
            t.misses = 0;
            t.fade = (t.fade + dt * 6.0).min(1.0);
            let w = face_width(&p);
            let alpha = |cut: f32| {
                let r = std::f32::consts::TAU * cut * dt;
                r / (r + 1.0)
            };
            let ad = alpha(2.0);
            for i in 0..N_PTS {
                let mut v = [0.0; 2];
                for k in 0..2 {
                    let raw = (p[i][k] - t.pts[i][k]) / (w * dt);
                    t.vel[i][k] += (raw - t.vel[i][k]) * ad;
                    v[k] = t.vel[i][k];
                }
                let a = alpha(2.2 + 22.0 * v[0].hypot(v[1]));
                t.z[i] += (z[i] - t.z[i]) * a;
                for k in 0..2 {
                    t.pts[i][k] += (p[i][k] - t.pts[i][k]) * a;
                }
            }
        }
        let (w, h) = (f.width as f32, f.height as f32);
        self.tracks.retain(|t| {
            let r = roi_from_pts(&t.pts);
            t.misses < 5 && r.side > 24.0 && r.side.is_finite() && r.cx > -r.side * 0.2 && r.cy > -r.side * 0.2 && r.cx < w + r.side * 0.2 && r.cy < h + r.side * 0.2
        });
        // Hai track dính vào cùng một mặt: bỏ track sau.
        let mut i = 0;
        while i < self.tracks.len() {
            let a = roi_from_pts(&self.tracks[i].pts);
            let dup = self.tracks[..i].iter().any(|t| {
                let b = roi_from_pts(&t.pts);
                (a.cx - b.cx).hypot(a.cy - b.cy) < 0.2 * a.side
            });
            if dup { drop(self.tracks.remove(i)) } else { i += 1 }
        }
        Ok(self.tracks.iter().map(|t| Face { id: t.id, pts: t.pts.clone(), z: t.z.clone(), fade: t.fade }).collect())
    }
}

/// Phân tích một ảnh tĩnh: không lọc thời gian, không hiện dần.
pub fn analyze_still(det: &mut Detector, lm: &mut Tracker, f: &Frame) -> Result<Vec<Face>> {
    let rois = det.detect(f)?;
    lm.still(f, &rois)
}

impl Tracker {
    pub fn still(&mut self, f: &Frame, rois: &[Roi]) -> Result<Vec<Face>> {
        self.clear();
        self.add_detections(f, rois)?;
        let faces = self.tracks.iter().map(|t| Face { id: t.id, pts: t.pts.clone(), z: t.z.clone(), fade: 1.0 }).collect();
        self.clear();
        Ok(faces)
    }
}

// ---------------------------------------------------------------- tách lớp

/// RGBA8 256×256: R = da (mặt + người), G = tóc, B = người, A = da mặt.
pub type SegMask = Vec<u8>;

pub struct Segmenter {
    s: Session,
    buf: Vec<f32>,
    prev: Vec<f32>,
}

impl Segmenter {
    pub fn new(path: &Path) -> Result<Self> {
        Ok(Self { s: background_session(path, 4)?, buf: Vec::new(), prev: Vec::new() })
    }
    pub fn reset(&mut self) {
        self.prev.clear();
    }

    pub fn run(&mut self, f: &Frame, temporal: bool) -> Result<SegMask> {
        f.stretch([SEG, SEG], &mut self.buf);
        let input = TensorRef::from_array_view(([1usize, SEG, SEG, 3], self.buf.as_slice()))?;
        let out = self.s.run(ort::inputs![input])?;
        let raw = out[0].try_extract_tensor::<f32>()?.1;
        anyhow::ensure!(raw.len() == SEG * SEG * 6, "model tách lớp sai định dạng");
        let n = SEG * SEG * 4;
        let blend = temporal && self.prev.len() == n;
        if !blend {
            self.prev.clear();
            self.prev.resize(n, 0.0);
        }
        let mut mask = vec![0u8; n];
        for ((px, st), o) in raw.chunks_exact(6).zip(self.prev.chunks_exact_mut(4)).zip(mask.chunks_exact_mut(4)) {
            let m = px.iter().copied().fold(f32::MIN, f32::max);
            let e: [f32; 6] = std::array::from_fn(|i| (px[i] - m).exp());
            let inv = 1.0 / e.iter().sum::<f32>();
            let v = [(e[2] + e[3]) * inv, e[1] * inv, 1.0 - e[0] * inv, e[3] * inv];
            for k in 0..4 {
                // Thay đổi lớn (người di chuyển) theo ngay, dao động nhỏ thì làm mượt.
                let a = if blend { (0.35 + 1.6 * (v[k] - st[k]).abs()).min(1.0) } else { 1.0 };
                st[k] += (v[k] - st[k]) * a;
                o[k] = (st[k] * 255.0 + 0.5) as u8;
            }
        }
        Ok(mask)
    }
}

// ---------------------------------------------------------------- tách nền chất lượng cao

/// Độ phủ (alpha) của người, mịn tới sợi tóc: rộng×cao, 0..255.
#[derive(Clone)]
pub struct Matte {
    pub w: usize,
    pub h: usize,
    pub a: Vec<u8>,
}

pub struct Matting {
    s: Session,
    w: usize,
    h: usize,
    rgb: Vec<f32>,
    chw: Vec<f32>,
    prev: Vec<f32>,
}

impl Matting {
    pub fn new(path: &Path, threads: usize) -> Result<Self> {
        let s = background_session(path, threads)?;
        let d: Vec<i64> = s.inputs()[0].dtype().tensor_shape().map(|d| d.iter().copied().collect()).unwrap_or_default();
        anyhow::ensure!(d.len() == 4 && d[2] > 0 && d[3] > 0, "model tách nền sai định dạng");
        Ok(Self { s, w: d[3] as usize, h: d[2] as usize, rgb: Vec::new(), chw: Vec::new(), prev: Vec::new() })
    }
    pub fn reset(&mut self) {
        self.prev.clear();
    }
    pub fn run(&mut self, f: &Frame, temporal: bool) -> Result<Matte> {
        let (w, h, n) = (self.w, self.h, self.w * self.h);
        f.stretch([w, h], &mut self.rgb);
        self.chw.resize(n * 3, 0.0);
        for (i, p) in self.rgb.chunks_exact(3).enumerate() {
            for k in 0..3 {
                self.chw[k * n + i] = p[k];
            }
        }
        let out = self.s.run(ort::inputs![TensorRef::from_array_view(([1usize, 3, h, w], self.chw.as_slice()))?])?;
        let raw = out[0].try_extract_tensor::<f32>()?.1;
        anyhow::ensure!(raw.len() == n, "model tách nền trả sai cỡ");
        let blend = temporal && self.prev.len() == n;
        if !blend {
            self.prev.clear();
            self.prev.extend_from_slice(raw);
        }
        let a = self
            .prev
            .iter_mut()
            .zip(raw)
            .map(|(p, v)| {
                // Thay đổi lớn (người di chuyển) theo ngay, dao động nhỏ ở mép thì làm mượt.
                *p += (v - *p) * (0.4 + 1.8 * (v - *p).abs()).min(1.0);
                (*p * 255.0 + 0.5) as u8
            })
            .collect();
        Ok(Matte { w, h, a })
    }
}

// ---------------------------------------------------------------- kiểu làm đẹp theo từng người

/// Ước lượng nên dùng kiểu làm đẹp nam hay nữ cho một khuôn mặt. Chỉ để chọn mức son phấn/chỉnh dáng mặc định:
/// model có thể sai nên người dùng luôn chọn tay được; kết quả không lưu lại ở đâu.
pub struct Styler {
    s: Session,
    rgb: Vec<f32>,
    chw: Vec<f32>,
}

impl Styler {
    pub fn new(path: &Path) -> Result<Self> {
        Ok(Self { s: session(path, 2)?, rgb: Vec::new(), chw: Vec::new() })
    }
    /// 0 = nữ .. 1 = nam. `zoom` đổi nhẹ khung cắt giữa các lần hỏi để kết quả gộp lại đáng tin hơn.
    pub fn run(&mut self, f: &Frame, r: &Roi, zoom: f32) -> Result<f32> {
        const N: usize = 224;
        f.crop_rotated(r.cx, r.cy, r.side * zoom, r.angle, N, &mut self.rgb);
        self.chw.resize(N * N * 3, 0.0);
        for (i, p) in self.rgb.chunks_exact(3).enumerate() {
            for (k, mean) in [(2usize, 104.0), (1, 117.0), (0, 123.0)] {
                self.chw[(2 - k) * N * N + i] = p[k] * 255.0 - mean;
            }
        }
        let out = self.s.run(ort::inputs![TensorRef::from_array_view(([1usize, 3, N, N], self.chw.as_slice()))?])?;
        let p = out[0].try_extract_tensor::<f32>()?.1;
        anyhow::ensure!(p.len() == 2, "model kiểu làm đẹp sai định dạng");
        Ok((p[0] / (p[0] + p[1]).max(1e-6)).clamp(0.0, 1.0))
    }
}

/// Mặt quay ngang bao nhiêu: 0 = nhìn thẳng, 1 = nghiêng hẳn.
pub fn yaw_amount(p: &Pts) -> f32 {
    let d = |i: usize| (p[1][0] - p[i][0]).hypot(p[1][1] - p[i][1]);
    let (a, b) = (d(234), d(454));
    ((a - b) / (a + b).max(1.0)).abs()
}

/// Độ mở mắt (cao / rộng), lấy mắt khép hơn.
pub fn eye_open(p: &Pts) -> f32 {
    let d = |a: usize, b: usize| (p[a][0] - p[b][0]).hypot(p[a][1] - p[b][1]);
    (d(159, 145) / d(33, 133).max(1.0)).min(d(386, 374) / d(263, 362).max(1.0))
}
