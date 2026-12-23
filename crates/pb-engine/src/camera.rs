//! Camera qua Media Foundation: đọc NV12/YUY2 gốc hoặc giải mã MJPG, chế độ trễ thấp.
use crate::frame::{Frame, FramePool, Mailbox, PixelFormat};
use crate::tuning::{Aim, Aimed, Device, Dials, Tuner, Tuning};
use anyhow::{Context, Result, anyhow, bail};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::{GUID, Interface, PWSTR};

#[derive(Clone, Debug)]
pub struct CameraDevice {
    pub name: String,
    pub link: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CameraMode {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    stream_index: u32,
    subtype: GUID,
}

impl CameraMode {
    /// Chế độ mong muốn (từ cài đặt đã lưu); luồng camera tìm chế độ thật khớp với nó.
    pub fn wanted(width: u32, height: u32, fps: u32) -> Self {
        Self { width, height, fps: fps as f32, ..Default::default() }
    }
    pub fn label(&self) -> String {
        format!("{}×{} · {} fps", self.width, self.height, self.fps.round() as u32)
    }
    /// Ưu tiên: mượt >= 50 fps ở 1080p, rồi 1080p30, rồi độ phân giải gần 1080p nhất.
    pub fn score(&self) -> i64 {
        let px = (self.width * self.height) as i64;
        let target = 1920 * 1080;
        let res = if px <= target { px * 100 / target } else { 100 - ((px - target) * 10 / target).min(40) };
        let fps = match self.fps {
            f if f >= 50.0 => 60,
            f if f >= 24.0 => 30,
            _ => -200,
        };
        res + fps
    }
}

/// Khởi tạo COM + MF cho luồng hiện tại.
struct MfGuard;
impl MfGuard {
    fn new() -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).context("MFStartup")?;
        }
        Ok(Self)
    }
}
impl Drop for MfGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

unsafe fn alloc_string(a: &IMFActivate, key: &GUID) -> Option<String> {
    let mut p = PWSTR::null();
    let mut n = 0u32;
    unsafe {
        a.GetAllocatedString(key, &mut p, &mut n).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

unsafe fn activates() -> Result<Vec<IMFActivate>> {
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut n = 0u32;
        MFEnumDeviceSources(&attrs, &mut list, &mut n)?;
        let out = (0..n as usize).filter_map(|i| (*list.add(i)).take()).collect();
        CoTaskMemFree(Some(list as *const _));
        Ok(out)
    }
}

pub fn list_devices() -> Result<Vec<CameraDevice>> {
    let _g = MfGuard::new()?;
    unsafe {
        Ok(activates()?
            .iter()
            .map(|a| CameraDevice {
                name: alloc_string(a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME).unwrap_or_else(|| "Camera".into()),
                link: alloc_string(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK).unwrap_or_default(),
            })
            .collect())
    }
}

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// RGB thô (webcam ảo, điện thoại làm webcam như Iriun, thẻ ghi hình): số byte mỗi điểm.
fn rgb_bytes(g: &GUID) -> Option<usize> {
    match *g {
        g if g == MFVideoFormat_RGB24 => Some(3),
        g if g == MFVideoFormat_RGB32 || g == MFVideoFormat_ARGB32 => Some(4),
        _ => None,
    }
}
/// YUV 4:2:0 ba mặt phẳng: có đảo thứ tự U/V không.
fn planar(g: &GUID) -> Option<bool> {
    match *g {
        g if g == MFVideoFormat_I420 || g == MFVideoFormat_IYUV => Some(false),
        g if g == MFVideoFormat_YV12 => Some(true),
        _ => None,
    }
}

unsafe fn native_modes(reader: &IMFSourceReader) -> Vec<CameraMode> {
    let mut modes: Vec<CameraMode> = Vec::new();
    let rank = |g: &GUID| match *g {
        g if g == MFVideoFormat_NV12 => 0,
        g if g == MFVideoFormat_YUY2 => 1,
        g if planar(&g).is_some() => 2,
        g if rgb_bytes(&g).is_some() => 3,
        g if g == MFVideoFormat_MJPG => 4,
        _ => 5,
    };
    for i in 0.. {
        unsafe {
            let Ok(mt) = reader.GetNativeMediaType(STREAM, i) else { break };
            let (Ok(sub), Ok(size)) = (mt.GetGUID(&MF_MT_SUBTYPE), mt.GetUINT64(&MF_MT_FRAME_SIZE)) else { continue };
            let rate = mt.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
            let (w, h) = ((size >> 32) as u32, size as u32);
            let fps = (rate >> 32) as f32 / (rate as u32).max(1) as f32;
            let known = [MFVideoFormat_NV12, MFVideoFormat_YUY2, MFVideoFormat_MJPG, MFVideoFormat_H264].contains(&sub) || planar(&sub).is_some() || rgb_bytes(&sub).is_some();
            if w < 320 || h < 240 || w % 2 == 1 || h % 2 == 1 || !known {
                continue;
            }
            let m = CameraMode { width: w, height: h, fps, stream_index: i, subtype: sub };
            match modes.iter_mut().find(|o| o.width == w && o.height == h && o.fps.round() == fps.round()) {
                Some(o) if rank(&sub) < rank(&o.subtype) => *o = m,
                Some(_) => {}
                None => modes.push(m),
            }
        }
    }
    modes.sort_by_key(|m| (std::cmp::Reverse(m.width * m.height), std::cmp::Reverse(m.fps.round() as u32)));
    modes
}

#[derive(Clone, Debug)]
pub enum CameraEvent {
    /// Danh sách chế độ và chế độ đang dùng.
    Opened { modes: Vec<CameraMode>, active: usize },
    /// Các núm chỉnh phần cứng sau lần yêu cầu thứ `turn` (0 = lúc mở).
    Tuned { turn: u32, dials: Dials },
    /// Đầu máy đang xoay hoặc vừa dừng.
    Aimed(Aimed),
    Failed(String),
}

/// Một phiên camera; drop = dừng luồng và nhả thiết bị.
pub struct Camera {
    stop: Arc<AtomicBool>,
    tuning: Arc<Mutex<(u32, Tuning)>>,
    aim: Arc<Mutex<Aim>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Camera {
    /// `turns`: số lần xoay hình 90° theo chiều kim đồng hồ, đổi được khi đang chạy.
    pub fn open(link: String, mode: Option<CameraMode>, turns: Arc<AtomicU8>, tuning: Tuning, out: Arc<Mailbox>, on_event: impl Fn(CameraEvent) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let tuning = Arc::new(Mutex::new((0, tuning)));
        let tune = tuning.clone();
        let aim = Arc::new(Mutex::new(Aim::default()));
        let aiming = aim.clone();
        let thread = std::thread::Builder::new()
            .name("camera".into())
            .spawn(move || {
                if let Err(e) = run(&link, mode, &turns, &tune, &aiming, &out, &s, &on_event) {
                    if !s.load(Ordering::Relaxed) {
                        on_event(CameraEvent::Failed(friendly(&e)));
                    }
                }
            })
            .expect("tạo luồng camera");
        Self { stop, tuning, aim, thread: Some(thread) }
    }
    /// Nhấn (một bước rồi xoay tiếp khi còn giữ) hoặc thả ([0, 0]) nút xoay đầu máy: [ngang, dọc].
    pub fn aim(&self, dir: [i32; 2]) {
        let mut a = self.aim.lock().unwrap();
        a.dir = dir;
        (0..2).for_each(|i| a.taps[i] += dir[i]);
    }
    /// Chỉnh phần cứng khi đang chạy; trả về số thứ tự để nhận ra câu trả lời tương ứng.
    pub fn tune(&self, t: Tuning) -> u32 {
        let mut g = self.tuning.lock().unwrap();
        *g = (g.0 + 1, t);
        g.0
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Không join vô hạn: ReadSample có thể kẹt nếu driver treo.
        if let Some(t) = self.thread.take() {
            let t0 = Instant::now();
            while !t.is_finished() && t0.elapsed().as_millis() < 1500 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }
}

fn friendly(e: &anyhow::Error) -> String {
    use crate::lang::tr;
    let code = e.chain().find_map(|c| c.downcast_ref::<windows::core::Error>()).map(|w| w.code().0 as u32);
    match code {
        Some(0xC00D3704) | Some(0xC00D3EA3) | Some(0x80070020) => tr("Camera đang được ứng dụng khác sử dụng. Hãy đóng ứng dụng đó rồi thử lại.").into(),
        Some(0x80070005) => tr("Windows đang chặn quyền camera. Mở Cài đặt > Quyền riêng tư > Camera và cho phép ứng dụng.").into(),
        Some(0xC00D3EA2) | Some(0x800710DF) | Some(0x8007001F) => tr("Camera đã bị ngắt kết nối. Hãy cắm lại camera.").into(),
        _ => crate::lang::trf("Không mở được camera: {}", &[&crate::lang::error(e)]),
    }
}

fn run(link: &str, want: Option<CameraMode>, turns: &AtomicU8, tuning: &Mutex<(u32, Tuning)>, aim: &Mutex<Aim>, out: &Mailbox, stop: &AtomicBool, on_event: &dyn Fn(CameraEvent)) -> Result<()> {
    let _g = MfGuard::new()?;
    unsafe {
        let act = activates()?
            .into_iter()
            .find(|a| alloc_string(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK).as_deref() == Some(link))
            .ok_or_else(|| anyhow!("không tìm thấy thiết bị"))?;
        let source: IMFMediaSource = act.ActivateObject()?;
        struct Shut(IMFMediaSource);
        impl Drop for Shut {
            fn drop(&mut self) {
                unsafe {
                    let _ = self.0.Shutdown();
                }
            }
        }
        let _shut = Shut(source.clone());

        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 3)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_LOW_LATENCY, 1)?;
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, &attrs)?;

        let modes = native_modes(&reader);
        if modes.is_empty() {
            bail!("camera không có định dạng hình phù hợp");
        }
        let active = want
            .and_then(|w| modes.iter().position(|m| m.width == w.width && m.height == w.height && m.fps.round() == w.fps.round()))
            .unwrap_or_else(|| (0..modes.len()).max_by_key(|&i| modes[i].score()).unwrap());
        let mode = modes[active].clone();

        let native = reader.GetNativeMediaType(STREAM, mode.stream_index)?;
        reader.SetCurrentMediaType(STREAM, None, &native).context("đặt chế độ camera")?;
        let yuy2 = mode.subtype == MFVideoFormat_YUY2;
        let (rgb, yuv3) = (rgb_bytes(&mode.subtype), planar(&mode.subtype));
        // RGB trên Windows mặc định xếp từ dưới lên, nhưng nhiều webcam ảo (Iriun...) không khai báo gì mà gửi từ
        // trên xuống: hỏi thẳng bộ đệm (dấu của pitch), chỉ khi nó không biết mới theo mặc định.
        // Đoán sai thì "ngược đầu" nghĩa là sai thứ tự hàng: lật hàng chứ không xoay (xoay sẽ đảo trái phải).
        let stride = native.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok().map(|s| s as i32);
        let mut bottom_up = stride.is_none_or(|s| s < 0);
        let ambiguous = rgb.is_some() && stride.is_none();
        if !yuy2 && rgb.is_none() && yuv3.is_none() && mode.subtype != MFVideoFormat_NV12 {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            reader.SetCurrentMediaType(STREAM, None, &t).context("bộ giải mã MJPG")?;
        }
        on_event(CameraEvent::Opened { modes, active });

        let mut pool = FramePool::default();
        let mut raw = Frame::empty();
        let mut seq = 0u64;
        // Nằm sau `_shut` nên trả máy ảnh về như cũ trước khi tắt nó.
        let mut tuner: Option<(u32, Tuner<Device>)> = None;
        let mut before = Instant::now();
        let (mut w, mut h) = (mode.width as usize, mode.height as usize);
        while !stop.load(Ordering::Relaxed) {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            reader.ReadSample(STREAM, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                bail!("luồng hình bị ngắt, hãy kiểm tra dây cắm camera");
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                let size = reader.GetCurrentMediaType(STREAM)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
                (w, h) = ((size >> 32) as usize, size as u32 as usize);
            }
            let Some(sample) = sample else { continue };
            let arrived = Instant::now();
            // Đợi có hình rồi mới chỉnh: nhiều webcam tự đặt lại mọi thứ khi bắt đầu phát.
            let (turn, want) = *tuning.lock().unwrap();
            if tuner.as_ref().is_none_or(|t| t.0 != turn) {
                let dials = match &mut tuner {
                    Some(t) => {
                        t.0 = turn;
                        t.1.apply(&want)
                    }
                    None => {
                        let (t, d) = Tuner::open(Device::new(&source), &want);
                        tuner = Some((turn, t));
                        d
                    }
                };
                on_event(CameraEvent::Tuned { turn, dials });
            }
            let push = {
                let mut a = aim.lock().unwrap();
                let now = *a;
                a.taps = [0; 2];
                now
            };
            let dt = arrived.duration_since(before).as_secs_f32().min(0.1);
            before = arrived;
            if let Some(a) = tuner.as_mut().and_then(|t| t.1.drive(push, dt)) {
                on_event(CameraEvent::Aimed(a));
            }
            if ambiguous && seq == 0 {
                if let Some(p) = buffer_pitch(&sample) {
                    bottom_up = p < 0;
                }
            }
            let buf: IMFMediaBuffer = sample.ConvertToContiguousBuffer()?;
            let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
            buf.Lock(&mut p, None, Some(&mut len))?;
            let src = std::slice::from_raw_parts(p, len as usize);
            seq += 1;
            let pitch = rgb.map_or(0, |n| (w * n).next_multiple_of(4));
            let ok = src.len() >= if rgb.is_some() { pitch * h } else if yuy2 { w * h * 2 } else { w * h * 3 / 2 };
            if ok {
                let k = turns.load(Ordering::Relaxed) % 4;
                let flip = ambiguous && k == 2;
                let turn = k > 0 && !flip;
                let fill = |f: &mut Frame| {
                    f.width = w as u32;
                    f.height = h as u32;
                    f.format = if rgb.is_some() { PixelFormat::Rgba } else { PixelFormat::Nv12 };
                    f.arrived = arrived;
                    f.seq = seq;
                    f.data.resize(if rgb.is_some() { w * h * 4 } else { w * h * 3 / 2 }, 0);
                    match (rgb, yuv3) {
                        (Some(n), _) => bgr_to_rgba(src, w, n, pitch, bottom_up != flip, &mut f.data),
                        (_, Some(swap)) => planar_to_nv12(src, w, h, swap, &mut f.data),
                        _ if yuy2 => yuy2_to_nv12(src, w, h, &mut f.data),
                        _ => copy_nv12(src, w, h, &mut f.data),
                    }
                };
                if turn {
                    fill(&mut raw);
                }
                let f = pool.fill(|f| {
                    if turn { raw.rotate_into(k, f) } else { fill(f) }
                    f.turns = k;
                });
                out.put(f);
            }
            let _ = buf.Unlock();
        }
        Ok(())
    }
}

/// Pitch thật của bộ đệm hai chiều: âm = hàng dưới cùng nằm trước. `None` nếu bộ đệm không biết.
unsafe fn buffer_pitch(sample: &IMFSample) -> Option<i32> {
    unsafe {
        let b: IMF2DBuffer = sample.GetBufferByIndex(0).ok()?.cast().ok()?;
        let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
        b.Lock2D(&mut p, &mut pitch).ok()?;
        let _ = b.Unlock2D();
        (pitch != 0).then_some(pitch)
    }
}

/// Bộ giải mã có thể đệm chiều cao lên bội số 16 (1080 -> 1088): suy ra từ độ dài.
fn copy_nv12(src: &[u8], w: usize, h: usize, dst: &mut [u8]) {
    let rows = src.len() * 2 / 3 / w;
    let uv_at = if rows > h && rows <= h + 16 && src.len() >= rows * w + w * h / 2 { rows * w } else { w * h };
    dst[..w * h].copy_from_slice(&src[..w * h]);
    dst[w * h..].copy_from_slice(&src[uv_at..uv_at + w * h / 2]);
}

fn bgr_to_rgba(src: &[u8], w: usize, n: usize, pitch: usize, bottom_up: bool, dst: &mut [u8]) {
    let h = dst.len() / (w * 4);
    for (y, out) in dst.chunks_exact_mut(w * 4).enumerate() {
        let row = &src[if bottom_up { h - 1 - y } else { y } * pitch..][..w * n];
        for (d, s) in out.chunks_exact_mut(4).zip(row.chunks_exact(n)) {
            d.copy_from_slice(&[s[2], s[1], s[0], 255]);
        }
    }
}

fn planar_to_nv12(src: &[u8], w: usize, h: usize, swap: bool, dst: &mut [u8]) {
    let (y, uv) = dst.split_at_mut(w * h);
    y.copy_from_slice(&src[..w * h]);
    let q = w * h / 4;
    let (a, b) = src[w * h..w * h + 2 * q].split_at(q);
    let (u, v) = if swap { (b, a) } else { (a, b) };
    for (d, (u, v)) in uv.chunks_exact_mut(2).zip(u.iter().zip(v)) {
        d.copy_from_slice(&[*u, *v]);
    }
}

fn yuy2_to_nv12(src: &[u8], w: usize, h: usize, dst: &mut [u8]) {
    let (yp, uvp) = dst.split_at_mut(w * h);
    for (row, line) in src.chunks_exact(w * 2).take(h).enumerate() {
        for (d, s) in yp[row * w..][..w].iter_mut().zip(line.iter().step_by(2)) {
            *d = *s;
        }
        let uv = &mut uvp[(row / 2) * w..][..w];
        if row % 2 == 0 {
            for (d, s) in uv.iter_mut().zip(line.iter().skip(1).step_by(2)) {
                *d = *s;
            }
        } else {
            for (d, s) in uv.iter_mut().zip(line.iter().skip(1).step_by(2)) {
                *d = ((*d as u16 + *s as u16 + 1) / 2) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yuy2_layout() {
        // 2×2: hàng 0 Y=10,20 U=100 V=200; hàng 1 Y=30,40 U=110 V=210
        let src = [10, 100, 20, 200, 30, 110, 40, 210];
        let mut dst = [0u8; 6];
        yuy2_to_nv12(&src, 2, 2, &mut dst);
        assert_eq!(dst, [10, 20, 30, 40, 105, 205]);
    }

    #[test]
    fn rgb_and_planar_layouts() {
        // 2×2 BGR24, mỗi hàng đệm lên 8 byte; hàng dưới của ảnh nằm trước.
        let src = [1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0];
        let mut d = [0u8; 16];
        bgr_to_rgba(&src, 2, 3, 8, true, &mut d);
        assert_eq!(d, [9, 8, 7, 255, 12, 11, 10, 255, 3, 2, 1, 255, 6, 5, 4, 255]);
        bgr_to_rgba(&src, 2, 3, 8, false, &mut d);
        assert_eq!(d[..4], [3, 2, 1, 255]);
        let mut n = [0u8; 6];
        planar_to_nv12(&[1, 2, 3, 4, 50, 60], 2, 2, false, &mut n);
        assert_eq!(n, [1, 2, 3, 4, 50, 60]);
        planar_to_nv12(&[1, 2, 3, 4, 50, 60], 2, 2, true, &mut n);
        assert_eq!(n[4..], [60, 50]);
    }

    #[test]
    fn nv12_padded_height() {
        let (w, h, pad) = (16usize, 24usize, 8usize);
        let mut src = vec![1u8; w * h];
        src.extend(vec![9u8; w * pad]);
        src.extend(vec![2u8; w * (h + pad) / 2]);
        let mut dst = vec![0u8; w * h * 3 / 2];
        copy_nv12(&src, w, h, &mut dst);
        assert!(dst[..w * h].iter().all(|v| *v == 1) && dst[w * h..].iter().all(|v| *v == 2));
    }

    #[test]
    fn default_mode_prefers_smooth_1080p() {
        let m = |w, h, fps| CameraMode { width: w, height: h, fps, stream_index: 0, subtype: MFVideoFormat_NV12 };
        let best = |v: Vec<CameraMode>| v.into_iter().max_by_key(|m| m.score()).unwrap();
        assert_eq!(best(vec![m(3840, 2160, 30.0), m(1920, 1080, 60.0), m(1280, 720, 60.0)]), m(1920, 1080, 60.0));
        assert_eq!(best(vec![m(1920, 1080, 5.0), m(1280, 720, 30.0)]), m(1280, 720, 30.0));
    }
}

/// Chẩn đoán: mọi thuộc tính của các chế độ gốc (không mở luồng hình nên chạy được cả khi camera đang bận).
pub fn describe(link: &str) -> Result<String> {
    let _g = MfGuard::new()?;
    unsafe {
        let act = activates()?.into_iter().find(|a| alloc_string(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK).as_deref() == Some(link)).ok_or_else(|| anyhow!("không có thiết bị"))?;
        let source: IMFMediaSource = act.ActivateObject()?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, None)?;
        let mut out = String::new();
        for i in 0..40 {
            let Ok(mt) = reader.GetNativeMediaType(STREAM, i) else { break };
            let sub = mt.GetGUID(&MF_MT_SUBTYPE)?;
            let size = mt.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let rate = mt.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
            let stride = mt.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| v as i32).ok();
            out += &format!("{:08x} {}x{} {}/{} stride {stride:?}, {} thuộc tính\n", sub.data1, size >> 32, size as u32, rate >> 32, rate as u32, mt.GetCount()?);
        }
        let _ = source.Shutdown();
        Ok(out)
    }
}
