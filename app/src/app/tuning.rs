//! Chỉnh phần cứng máy ảnh: chống nhấp nháy, khoá sáng, khoá nét (màn Cài đặt), zoom và xoay đầu máy (màn chụp).
use super::*;
use pb_engine::sysinfo;
use pb_engine::tuning::{Aimed, Dial, Dials, Tuning, Want, exposure_time};

#[derive(Default)]
pub struct Tune {
    want: Tuning,
    /// Số thứ tự của yêu cầu gần nhất: câu trả lời cũ hơn thì bỏ, để thanh đang kéo không giật lùi.
    turn: u32,
    /// Máy ảnh trả lời gì; None = chưa trả lời.
    dials: Option<Dials>,
}

pub fn wire(c: &Config) {
    c.on_select_flicker(|i| with_app(|a| {
        a.store.flicker = i.clamp(0, 2) as usize;
        a.dirty = true;
        a.tune();
    }));
    c.on_toggle_exposure_lock(|| with_app(|a| {
        let on = a.tune.dials.and_then(|d| d.exposure).is_some_and(|d| d.locked);
        a.tune.want.exposure = if on { Want::Auto } else { Want::Hold };
        a.tune_by_hand();
    }));
    c.on_toggle_focus_lock(|| with_app(|a| {
        let on = a.tune.dials.and_then(|d| d.focus).is_some_and(|d| d.locked);
        a.tune.want.focus = if on { Want::Auto } else { Want::Hold };
        a.tune_by_hand();
    }));
    c.on_set_exposure(|v| with_app(|a| {
        a.tune.want.exposure = Want::At(v.round() as i32);
        if let Some(d) = a.tune.dials.as_mut().and_then(|d| d.exposure.as_mut()) {
            d.value = v.round() as i32;
        }
        a.tune_by_hand();
    }));
    c.on_set_focus(|v| with_app(|a| {
        a.tune.want.focus = Want::At(v.round() as i32);
        if let Some(d) = a.tune.dials.as_mut().and_then(|d| d.focus.as_mut()) {
            d.value = v.round() as i32;
        }
        a.tune_by_hand();
    }));
}

pub fn wire_aim(b: &Booth) {
    b.on_aim_start(|x, y| with_app(|a| {
        let dir = a.to_camera([x, y]);
        if let Some(c) = &a.camera {
            c.aim(dir);
        }
    }));
    b.on_aim_stop(|| with_app(|a| if let Some(c) = &a.camera { c.aim([0; 2]) }));
    b.on_aim_center(|| with_app(|a| {
        let Some(d) = a.tune.dials.as_mut() else { return };
        for (dial, want) in [(&mut d.pan, &mut a.tune.want.pan), (&mut d.tilt, &mut a.tune.want.tilt)] {
            if let Some(d) = dial {
                d.value = d.home;
                *want = Some(d.home);
            }
        }
        a.tune_by_hand();
    }));
    b.on_set_zoom(|v| with_app(|a| {
        let Some(z) = a.tune.dials.as_mut().and_then(|d| d.zoom.as_mut()) else { return };
        z.value = z.min + (v.clamp(0.0, 1.0) * (z.max - z.min) as f32).round() as i32;
        a.tune.want.zoom = Some(z.value);
        a.tune_by_hand();
    }));
}

/// Hướng trên màn [phải, lên] -> chiều dương của máy ảnh [ngang, dọc]: gỡ lật gương trước, rồi gỡ góc xoay hình.
fn to_camera([x, y]: [i32; 2], mirror: bool, turns: u8) -> [i32; 2] {
    let mut v = [if mirror { -x } else { x }, -y];
    for _ in 0..turns % 4 {
        v = [v[1], -v[0]];
    }
    [v[0], -v[1]]
}

fn hz(choice: usize) -> u8 {
    match choice {
        1 => 50,
        2 => 60,
        _ => sysinfo::mains_hz().unwrap_or(0),
    }
}
fn exposure_text(v: i32) -> String {
    let (part, n) = exposure_time(v);
    if part { trf("1/{} giây", &[&n]) } else { trf("{} giây", &[&n]) }
}
fn percent(d: &Dial) -> String {
    format!("{:.0}%", (d.value - d.min) as f32 / (d.max - d.min).max(1) as f32 * 100.0)
}

/// Mức zoom kiểu "1.5×"; máy ảnh đánh số từ 0 thì không biết được mấy lần nên hiện phần trăm.
fn zoom_text(d: &Dial) -> String {
    if d.min > 0 { format!("{:.1}×", d.value as f32 / d.min as f32) } else { percent(d) }
}

impl App {
    #[cfg(feature = "selftest")]
    pub fn aim_now(&self) -> [Option<i32>; 3] {
        let d = self.tune.dials.unwrap_or_default();
        [d.pan, d.tilt, d.zoom].map(|d| d.map(|d| d.value))
    }
    fn to_camera(&self, v: [i32; 2]) -> [i32; 2] {
        to_camera(v, self.engine.settings().mirror, self.turns.load(Relaxed))
    }
    pub fn aimed(&mut self, to: Aimed) {
        let Some(d) = self.tune.dials.as_mut() else { return };
        (d.pan, d.tilt) = (to.pan, to.tilt);
        if to.done {
            self.tune.want.pan = to.pan.map(|d| d.value);
            self.tune.want.tilt = to.tilt.map(|d| d.value);
            self.keep_locks();
        }
        self.show_aim();
    }
    pub fn show_aim(&self) {
        let d = self.tune.dials.unwrap_or_default();
        let free = |v: [i32; 2]| {
            let c = self.to_camera(v);
            [d.pan, d.tilt].iter().zip(c).any(|(d, c)| d.is_some_and(|d| c > 0 && d.value < d.max || c < 0 && d.value > d.min))
        };
        self.booth(|b| {
            b.set_aim_available(d.pan.is_some() || d.tilt.is_some());
            b.set_aim_left(free([-1, 0]));
            b.set_aim_right(free([1, 0]));
            b.set_aim_up(free([0, 1]));
            b.set_aim_down(free([0, -1]));
            b.set_zoom_available(d.zoom.is_some());
            if let Some(z) = d.zoom {
                b.set_zoom((z.value - z.min) as f32 / (z.max - z.min).max(1) as f32);
                b.set_zoom_text(zoom_text(&z).into());
            }
        });
    }
    /// Sắp mở máy ảnh khác: lấy những gì đã khoá cho nó.
    pub fn start_tuning(&mut self) -> Tuning {
        let want = self.store.locks.get(&self.camera_link).copied().unwrap_or_default().tuning(hz(self.store.flicker));
        self.tune = Tune { want, ..Tune::default() };
        self.show_tuning();
        want
    }
    /// Gửi lại theo cài đặt đang lưu (sau khi đổi tần số hoặc khôi phục mặc định).
    pub fn tune(&mut self) {
        self.tune.want = self.store.locks.get(&self.camera_link).copied().unwrap_or_default().tuning(hz(self.store.flicker));
        self.send_tuning();
    }
    fn tune_by_hand(&mut self) {
        self.keep_locks();
        self.send_tuning();
    }
    fn send_tuning(&mut self) {
        if let Some(c) = &self.camera {
            self.tune.turn = c.tune(self.tune.want);
        }
        self.show_tuning();
    }
    /// Lưu mức đã khoá của máy ảnh này. "Khoá" chưa có số thì đợi máy ảnh trả lời.
    fn keep_locks(&mut self) {
        let at = |w: Want| if let Want::At(v) = w { Some(v) } else { None };
        let (w, d) = (self.tune.want, self.tune.dials.unwrap_or_default());
        // Đang ở mức mặc định thì khỏi nhớ.
        let off = |v: Option<i32>, d: Option<Dial>| v.filter(|v| d.is_none_or(|d| d.home != *v));
        let l = pb_engine::tuning::Locks { exposure: at(w.exposure), focus: at(w.focus), pan: off(w.pan, d.pan), tilt: off(w.tilt, d.tilt), zoom: off(w.zoom, d.zoom) };
        if l == Default::default() {
            self.store.locks.remove(&self.camera_link);
        } else {
            self.store.locks.insert(self.camera_link.clone(), l);
        }
        self.dirty = true;
    }
    pub fn tuned(&mut self, turn: u32, dials: Dials) {
        if turn != self.tune.turn {
            return;
        }
        let mut refused = false;
        for (want, dial) in [(&mut self.tune.want.exposure, dials.exposure), (&mut self.tune.want.focus, dials.focus)] {
            if *want == Want::Hold {
                match dial.filter(|d| d.locked) {
                    Some(d) => *want = Want::At(d.value),
                    None => (*want, refused) = (Want::Auto, true),
                }
            }
        }
        self.tune.dials = Some(dials);
        if turn > 0 {
            self.keep_locks();
        }
        self.show_tuning();
        if refused {
            self.toast(tr("Máy ảnh không nhận lệnh này"), true);
        }
    }
    pub fn show_tuning(&self) {
        self.show_aim();
        let d = self.tune.dials.unwrap_or_default();
        let auto = sysinfo::mains_hz().map_or(tr("Tự động").to_owned(), |h| trf("Tự động ({} Hz)", &[&h]));
        let modes = [auto, "50 Hz".into(), "60 Hz".into()];
        self.config(|c| {
            c.set_tune_ready(self.tune.dials.is_some());
            c.set_flicker_available(d.flicker);
            if !c.get_flicker_modes().iter().map(|m| m.to_string()).eq(modes.iter().cloned()) {
                c.set_flicker_modes(strings(modes.iter().cloned()));
            }
            c.set_flicker_mode(self.store.flicker.min(2) as i32);
            c.set_exposure_available(d.exposure.is_some());
            if let Some(e) = d.exposure {
                c.set_exposure_locked(e.locked);
                c.set_exposure_min(e.min as f32);
                c.set_exposure_max(e.max as f32);
                c.set_exposure_step(e.step as f32);
                c.set_exposure_value(e.value as f32);
                c.set_exposure_text(exposure_text(e.value).into());
            }
            c.set_focus_available(d.focus.is_some());
            if let Some(f) = d.focus {
                c.set_focus_locked(f.locked);
                c.set_focus_min(f.min as f32);
                c.set_focus_max(f.max as f32);
                c.set_focus_step(f.step as f32);
                c.set_focus_value(f.value as f32);
                c.set_focus_text(percent(&f).into());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_follow_the_screen() {
        // Không lật, không xoay: đúng chiều máy ảnh. Lật gương: đảo ngang, giữ dọc.
        assert_eq!([to_camera([1, 0], false, 0), to_camera([0, 1], false, 0)], [[1, 0], [0, 1]]);
        assert_eq!([to_camera([1, 0], true, 0), to_camera([0, 1], true, 0)], [[-1, 0], [0, 1]]);
        // Hình xoay 90° theo kim đồng hồ: cạnh phải của máy ảnh nằm ở dưới màn, cạnh trên nằm ở bên phải.
        assert_eq!([to_camera([0, -1], false, 1), to_camera([1, 0], false, 1)], [[1, 0], [0, 1]]);
        assert_eq!([to_camera([1, 0], false, 2), to_camera([0, 1], false, 2)], [[-1, 0], [0, -1]]);
        let z = |min, max, value| zoom_text(&Dial { min, max, value, ..Default::default() });
        assert_eq!((z(100, 400, 150), z(0, 10, 5)), ("1.5×".into(), "50%".into()));
    }
}
