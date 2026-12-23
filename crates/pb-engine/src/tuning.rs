//! Chỉnh phần cứng máy ảnh: chống nhấp nháy đèn, khoá sáng, khoá nét, zoom và xoay đầu máy. Máy ảnh nào không hỗ trợ thì phần đó là None.
//! Khoá sáng, nét và nhấp nháy được trả lại khi đóng, để ứng dụng khác không nhận một máy ảnh bị khoá.
//! Zoom và hướng thì giữ nguyên: đóng app mà đầu máy tự quay đi là điều không ai muốn.
use serde::{Deserialize, Serialize};
use windows::Win32::Media::DirectShow::{IAMCameraControl, IAMVideoProcAmp};
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::Media::MediaFoundation::IMFMediaSource;
use windows::core::Interface;

/// Mong muốn cho một núm chỉnh.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Want {
    #[default]
    Auto,
    /// Khoá ở đúng mức máy ảnh đang tự chọn.
    Hold,
    At(i32),
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Tuning {
    /// Tần số điện lưới 50 hoặc 60; 0 = để nguyên như máy ảnh.
    pub hz: u8,
    pub exposure: Want,
    pub focus: Want,
    /// Hướng đầu máy (độ) và zoom; None = để nguyên.
    pub pan: Option<i32>,
    pub tilt: Option<i32>,
    pub zoom: Option<i32>,
}

/// Mức đã khoá, zoom và hướng, nhớ theo từng máy ảnh.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Locks {
    pub exposure: Option<i32>,
    pub focus: Option<i32>,
    pub pan: Option<i32>,
    pub tilt: Option<i32>,
    pub zoom: Option<i32>,
}
impl Locks {
    pub fn tuning(&self, hz: u8) -> Tuning {
        let want = |v: Option<i32>| v.map_or(Want::Auto, Want::At);
        Tuning { hz, exposure: want(self.exposure), focus: want(self.focus), pan: self.pan, tilt: self.tilt, zoom: self.zoom }
    }
}

/// Tình trạng thật của một núm, đọc lại từ máy ảnh.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Dial {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub value: i32,
    pub locked: bool,
    /// Mức mặc định của nhà sản xuất.
    pub home: i32,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Dials {
    pub flicker: bool,
    pub exposure: Option<Dial>,
    pub focus: Option<Dial>,
    pub pan: Option<Dial>,
    pub tilt: Option<Dial>,
    pub zoom: Option<Dial>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Knob {
    Flicker,
    Exposure,
    Focus,
    Pan,
    Tilt,
    Zoom,
}
/// Những núm được trả lại như cũ khi đóng.
const KNOBS: [Knob; 3] = [Knob::Flicker, Knob::Exposure, Knob::Focus];
/// Bấm nhanh một cái thì xoay từng này độ; giữ thì xoay từng này độ mỗi giây sau quãng chờ. Zoom gần thì chậm lại tương ứng.
const NUDGE: f32 = 3.0;
const SPEED: f32 = 25.0;
const HOLD: f32 = 0.3;

/// Lệnh xoay từ giao diện: hướng đang giữ và số lần bấm chưa làm. [ngang, dọc], theo chiều dương của máy ảnh.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Aim {
    pub dir: [i32; 2],
    pub taps: [i32; 2],
}
/// Đầu máy đang tới đâu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Aimed {
    pub pan: Option<Dial>,
    pub tilt: Option<Dial>,
    /// Đã thả nút.
    pub done: bool,
}
#[derive(Default)]
struct Drive {
    pos: [f32; 2],
    sent: [Option<i32>; 2],
    held: f32,
    active: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    /// Có cả tự động lẫn chỉnh tay.
    pub both: bool,
    pub manual: bool,
    pub home: i32,
}

/// Phần nói chuyện với máy ảnh, tách riêng để kiểm thử không cần webcam thật.
pub trait Knobs {
    fn range(&self, k: Knob) -> Option<Range>;
    /// (giá trị, đang chỉnh tay)
    fn get(&self, k: Knob) -> Option<(i32, bool)>;
    fn set(&self, k: Knob, v: i32, manual: bool) -> bool;
}

pub struct Tuner<K: Knobs> {
    knobs: K,
    /// Giá trị trước khi app đụng vào.
    before: [Option<(i32, bool)>; 3],
    /// Hướng và zoom đã đặt lần gần nhất [ngang, dọc, zoom]: chỉ gửi khi khác, để không kéo ngược đầu máy mà người dùng vừa xoay tay.
    placed: [Option<i32>; 3],
    drive: Drive,
}

impl<K: Knobs> Tuner<K> {
    /// Lúc vừa mở, núm nào người dùng chưa khoá thì để nguyên (hãng máy ảnh có thể đã chỉnh sẵn).
    pub fn open(knobs: K, t: &Tuning) -> (Self, Dials) {
        let mut me = Self { knobs, before: [None; 3], placed: [None; 3], drive: Drive::default() };
        let d = me.turn(t, true);
        (me, d)
    }
    pub fn apply(&mut self, t: &Tuning) -> Dials {
        self.turn(t, false)
    }
    fn turn(&mut self, t: &Tuning, opening: bool) -> Dials {
        Dials {
            flicker: self.flicker(t.hz),
            exposure: self.dial(Knob::Exposure, t.exposure, opening),
            focus: self.dial(Knob::Focus, t.focus, opening),
            pan: self.place(Knob::Pan, t.pan),
            tilt: self.place(Knob::Tilt, t.tilt),
            zoom: self.place(Knob::Zoom, t.zoom),
        }
    }
    fn set(&mut self, k: Knob, now: (i32, bool), v: i32, manual: bool) {
        if now != (v, manual) && self.knobs.set(k, v, manual) {
            self.before[k as usize].get_or_insert(now);
        }
    }
    fn flicker(&mut self, hz: u8) -> bool {
        let Some(now) = self.knobs.get(Knob::Flicker) else { return false };
        match hz {
            50 => self.set(Knob::Flicker, (now.0, true), 1, true),
            60 => self.set(Knob::Flicker, (now.0, true), 2, true),
            _ => {}
        }
        true
    }
    fn dial(&mut self, k: Knob, want: Want, opening: bool) -> Option<Dial> {
        let r = self.knobs.range(k).filter(|r| r.both && r.max > r.min)?;
        let step = r.step.max(1);
        let now = self.knobs.get(k)?;
        let fit = |v: i32| r.min + (v.clamp(r.min, r.max) - r.min + step / 2) / step * step;
        match want {
            Want::At(v) => self.set(k, now, fit(v).min(r.max), true),
            Want::Hold => self.set(k, now, now.0.clamp(r.min, r.max), true),
            Want::Auto if now.1 && !opening => self.set(k, now, now.0, false),
            Want::Auto => {}
        }
        let (value, locked) = self.knobs.get(k)?;
        Some(Dial { min: r.min, max: r.max, step, value: value.clamp(r.min, r.max), locked, home: r.home })
    }
    /// Hướng hoặc zoom. Máy cần thời gian để tới nơi nên báo mức đã đặt, không đọc lại ngay.
    fn place(&mut self, k: Knob, want: Option<i32>) -> Option<Dial> {
        let r = self.knobs.range(k).filter(|r| r.manual && r.max > r.min)?;
        let last = &mut self.placed[k as usize - Knob::Pan as usize];
        let want = want.map(|v| v.clamp(r.min, r.max));
        let mut value = None;
        if want.is_some() && want != *last && self.knobs.set(k, want?, true) {
            (*last, value) = (want, want);
        }
        let value = match value {
            Some(v) => v,
            None => self.knobs.get(k)?.0.clamp(r.min, r.max),
        };
        Some(Dial { min: r.min, max: r.max, step: r.step.max(1), value, locked: true, home: r.home })
    }
    /// Gọi mỗi khung hình, `dt` giây một lần. Trả về khi đầu máy vừa được ra lệnh hoặc vừa dừng.
    pub fn drive(&mut self, aim: Aim, dt: f32) -> Option<Aimed> {
        if aim == Aim::default() && !self.drive.active {
            return None;
        }
        let pads = [Knob::Pan, Knob::Tilt];
        let range = pads.map(|k| self.knobs.range(k).filter(|r| r.manual && r.max > r.min));
        if !self.drive.active {
            // Đọc hướng thật: người dùng có thể vừa xoay bằng tay hoặc bằng cần trên máy.
            self.drive = Drive { pos: pads.map(|k| self.knobs.get(k).map_or(0.0, |v| v.0 as f32)), active: true, ..Drive::default() };
        } else if aim.dir != [0; 2] {
            self.drive.held += dt;
        }
        let zoom = self.knobs.range(Knob::Zoom).filter(|r| r.min > 0).and_then(|r| Some(r.min as f32 / self.knobs.get(Knob::Zoom)?.0.max(r.min) as f32)).unwrap_or(1.0);
        let mut out = [None; 2];
        let mut moved = false;
        for i in 0..2 {
            let Some(r) = range[i] else { continue };
            let turn = if self.drive.held > HOLD { aim.dir[i] as f32 * SPEED * zoom * dt } else { 0.0 };
            let pos = &mut self.drive.pos[i];
            *pos = (*pos + aim.taps[i] as f32 * (NUDGE * zoom).max(1.0) + turn).clamp(r.min as f32, r.max as f32);
            let to = pos.round() as i32;
            if (aim.taps[i] != 0 || turn != 0.0) && self.drive.sent[i] != Some(to) && self.knobs.set(pads[i], to, true) {
                (self.placed[i], self.drive.sent[i]) = (Some(to), Some(to));
                moved = true;
            }
            out[i] = Some(Dial { min: r.min, max: r.max, step: r.step.max(1), value: to, locked: true, home: r.home });
        }
        let done = aim.dir == [0; 2];
        self.drive.active = !done;
        (moved || done).then_some(Aimed { pan: out[0], tilt: out[1], done })
    }
}

impl<K: Knobs> Drop for Tuner<K> {
    fn drop(&mut self) {
        for k in KNOBS {
            if let Some((v, manual)) = self.before[k as usize] {
                self.knobs.set(k, v, manual);
            }
        }
    }
}

/// Máy ảnh thật. Cùng một ý nghĩa cờ cho mọi giao diện: 1 = tự động, 2 = chỉnh tay.
pub struct Device {
    camera: Option<IAMCameraControl>,
    amp: Option<IAMVideoProcAmp>,
    ks: Option<IKsControl>,
}
const AUTO: i32 = 1;
const MANUAL: i32 = 2;
/// CameraControl_Pan, _Tilt, _Zoom, _Exposure, _Focus.
const PAN: i32 = 0;
const TILT: i32 = 1;
const ZOOM: i32 = 3;
const EXPOSURE: i32 = 4;
const FOCUS: i32 = 6;
/// Tần số điện lưới không có tên trong IAMVideoProcAmp nhưng dùng chung số với trình điều khiển.
const POWERLINE: i32 = KSPROPERTY_VIDEOPROCAMP_POWERLINE_FREQUENCY.0;

fn camera_id(k: Knob) -> Option<i32> {
    Some(match k {
        Knob::Exposure => EXPOSURE,
        Knob::Focus => FOCUS,
        Knob::Pan => PAN,
        Knob::Tilt => TILT,
        Knob::Zoom => ZOOM,
        Knob::Flicker => return None,
    })
}

impl Device {
    pub fn new(s: &IMFMediaSource) -> Self {
        Self { camera: s.cast().ok(), amp: s.cast().ok(), ks: s.cast().ok() }
    }
    /// Hỏi thẳng trình điều khiển, cho máy ảnh mà IAMVideoProcAmp không nhận mã tần số điện.
    fn powerline(&self, kind: u32, value: i32) -> Option<i32> {
        let ks = self.ks.as_ref()?;
        let id = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: PROPSETID_VIDCAP_VIDEOPROCAMP, Id: POWERLINE as u32, Flags: kind } } };
        let mut p = KSPROPERTY_VIDEOPROCAMP_S { Property: id, Value: value, Flags: MANUAL as u32, Capabilities: 0 };
        let size = std::mem::size_of_val(&p) as u32;
        let mut n = 0;
        let at = &raw mut p;
        unsafe { ks.KsProperty(at.cast(), size, at.cast(), size, &mut n).ok()? };
        Some(p.Value)
    }
}

impl Knobs for Device {
    fn range(&self, k: Knob) -> Option<Range> {
        let id = camera_id(k)?;
        let (mut min, mut max, mut step, mut default, mut caps) = (0, 0, 0, 0, 0);
        unsafe { self.camera.as_ref()?.GetRange(id, &mut min, &mut max, &mut step, &mut default, &mut caps).ok()? };
        Some(Range { min, max, step, both: caps & (AUTO | MANUAL) == AUTO | MANUAL, manual: caps & MANUAL != 0, home: default })
    }
    fn get(&self, k: Knob) -> Option<(i32, bool)> {
        let (mut v, mut flags) = (0, 0);
        let ok = |r: windows::core::Result<()>| r.is_ok();
        let good = match k {
            Knob::Flicker => {
                if !self.amp.as_ref().is_some_and(|a| ok(unsafe { a.Get(POWERLINE, &mut v, &mut flags) })) {
                    v = self.powerline(KSPROPERTY_TYPE_GET, 0)?;
                }
                flags = MANUAL;
                true
            }
            _ => ok(unsafe { self.camera.as_ref()?.Get(camera_id(k)?, &mut v, &mut flags) }),
        };
        good.then_some((v, flags & MANUAL != 0))
    }
    fn set(&self, k: Knob, v: i32, manual: bool) -> bool {
        let flags = if manual { MANUAL } else { AUTO };
        match k {
            Knob::Flicker => self.amp.as_ref().is_some_and(|a| unsafe { a.Set(POWERLINE, v, MANUAL) }.is_ok()) || self.powerline(KSPROPERTY_TYPE_SET, v).is_some(),
            _ => self.camera.as_ref().zip(camera_id(k)).is_some_and(|(c, id)| unsafe { c.Set(id, v, flags) }.is_ok()),
        }
    }
}

/// Mức phơi sáng của Windows tính theo luỹ thừa 2 của giây: (là phần mấy của giây, số).
pub fn exposure_time(v: i32) -> (bool, u32) {
    (v < 0, 1u32 << v.unsigned_abs().min(20))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Webcam giả: nhấp nháy 60 Hz, sáng tự chọn -6, nét tự chọn 40.
    #[derive(Clone)]
    struct Fake(Rc<RefCell<[(i32, bool); 6]>>, bool);
    impl Fake {
        fn new() -> Self {
            Self(Rc::new(RefCell::new([(2, true), (-6, false), (40, false), (0, true), (0, true), (100, true)])), true)
        }
        fn now(&self) -> [(i32, bool); 3] {
            self.0.borrow()[..3].try_into().unwrap()
        }
        fn view(&self) -> [i32; 3] {
            std::array::from_fn(|i| self.0.borrow()[i + 3].0)
        }
    }
    impl Knobs for Fake {
        fn range(&self, k: Knob) -> Option<Range> {
            match k {
                Knob::Exposure => Some(Range { min: -11, max: -2, step: 1, both: true, manual: true, home: -6 }),
                Knob::Focus if self.1 => Some(Range { min: 0, max: 250, step: 5, both: true, manual: true, home: 0 }),
                // Như DJI Pocket 4: chỉ có chỉnh tay.
                Knob::Pan => Some(Range { min: -38, max: 215, step: 1, both: false, manual: true, home: 0 }),
                Knob::Tilt => Some(Range { min: -45, max: 94, step: 1, both: false, manual: true, home: 0 }),
                Knob::Zoom => Some(Range { min: 100, max: 400, step: 1, both: false, manual: true, home: 100 }),
                _ => None,
            }
        }
        fn get(&self, k: Knob) -> Option<(i32, bool)> {
            Some(self.0.borrow()[k as usize])
        }
        fn set(&self, k: Knob, v: i32, manual: bool) -> bool {
            self.0.borrow_mut()[k as usize] = (v, manual);
            true
        }
    }

    #[test]
    fn locks_and_gives_back() {
        let f = Fake::new();
        let (mut t, d) = Tuner::open(f.clone(), &Tuning { hz: 50, ..Default::default() });
        assert_eq!(f.now(), [(1, true), (-6, false), (40, false)]);
        assert!(d.flicker && !d.exposure.unwrap().locked);
        // Khoá: giữ đúng mức đang có, không làm hình nhảy sáng.
        let d = t.apply(&Tuning { hz: 50, exposure: Want::Hold, focus: Want::Hold, ..Default::default() });
        assert_eq!((d.exposure.unwrap().value, d.exposure.unwrap().locked, d.focus.unwrap().value), (-6, true, 40));
        // Chỉnh tay: kẹp trong khoảng, đúng nấc.
        let d = t.apply(&Tuning { hz: 60, exposure: Want::At(5), focus: Want::At(63), ..Default::default() });
        assert_eq!((d.exposure.unwrap().value, d.focus.unwrap().value), (-2, 65));
        assert_eq!(f.now()[0], (2, true));
        let d = t.apply(&Tuning { hz: 50, exposure: Want::Auto, focus: Want::At(63), ..Default::default() });
        assert!(!d.exposure.unwrap().locked && d.focus.unwrap().locked);
        drop(t);
        assert_eq!(f.now()[0], (2, true));
        assert!(!f.now()[1].1 && !f.now()[2].1, "đóng app phải trả máy ảnh về tự động");
    }

    #[test]
    fn leaves_untouched_what_the_user_did_not_ask() {
        let f = Fake::new();
        f.set(Knob::Exposure, -4, true); // phần mềm của hãng đã chỉnh tay
        let (mut t, d) = Tuner::open(f.clone(), &Tuning::default());
        assert_eq!(f.now(), [(2, true), (-4, true), (40, false)]);
        assert!(d.exposure.unwrap().locked);
        assert!(!t.apply(&Tuning::default()).exposure.unwrap().locked); // người dùng bấm về tự động
        drop(t);
        assert_eq!(f.now()[1], (-4, true));
        assert_eq!(Tuner::open(Fake(f.0, false), &Tuning::default()).1.focus, None);
    }

    #[test]
    fn aims_and_zooms() {
        let f = Fake::new();
        let (mut t, d) = Tuner::open(f.clone(), &Tuning { zoom: Some(999), ..Default::default() });
        assert_eq!((d.zoom.unwrap().value, f.view()), (400, [0, 0, 400]));
        // Đổi thứ khác không được kéo đầu máy về chỗ cũ sau khi người dùng xoay tay.
        t.apply(&Tuning { pan: Some(20), zoom: Some(100), ..Default::default() });
        f.set(Knob::Pan, 50, true);
        t.apply(&Tuning { pan: Some(20), zoom: Some(200), ..Default::default() });
        assert_eq!(f.view(), [50, 0, 200]);
        // Bấm nhanh, thả trước khi khung hình tới: vẫn nhích một bước, zoom 2 lần thì nửa bước. Tính từ hướng thật.
        let a = t.drive(Aim { dir: [0; 2], taps: [2, 0] }, 0.033).unwrap();
        assert!(a.done && a.pan.unwrap().value == 53 && f.view() == [53, 0, 200]);
        assert_eq!(t.drive(Aim::default(), 0.033), None);
        // Giữ 1 giây: một bước rồi xoay đều, không vượt giới hạn.
        t.apply(&Tuning { zoom: Some(100), ..Default::default() });
        t.drive(Aim { dir: [0, 1], taps: [0, 1] }, 0.033);
        assert_eq!(f.view()[1], 3);
        for _ in 0..30 {
            t.drive(Aim { dir: [0, 1], taps: [0; 2] }, 1.0 / 30.0);
        }
        assert!((18..=22).contains(&f.view()[1]), "{:?}", f.view());
        for _ in 0..300 {
            t.drive(Aim { dir: [0, 1], taps: [0; 2] }, 1.0 / 30.0);
        }
        assert!(t.drive(Aim::default(), 0.033).unwrap().done);
        assert_eq!(f.view(), [53, 94, 100]);
        drop(t);
        assert_eq!(f.view(), [53, 94, 100], "đóng app không được quay đầu máy");
    }

    #[test]
    fn saved_locks_return() {
        let s = serde_json::to_string(&Locks { exposure: Some(-7), zoom: Some(150), ..Default::default() }).unwrap();
        let l: Locks = serde_json::from_str(&s).unwrap();
        assert_eq!(l.tuning(50), Tuning { hz: 50, exposure: Want::At(-7), zoom: Some(150), ..Default::default() });
        assert_eq!((exposure_time(-6), exposure_time(0), exposure_time(1)), ((true, 64), (false, 1), (false, 2)));
    }
}
