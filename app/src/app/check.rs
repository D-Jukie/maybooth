//! Đánh giá cấu hình: đo thật trên máy (pb_engine::bench), xếp mức từng phần và gợi ý chỉnh cho mượt.
use super::*;
use crate::store::Check;
use pb_engine::bench::{self, Speed, Step};
use pb_engine::{library::size_text, sysinfo};

const GB: u64 = 1 << 30;

#[derive(Default)]
pub struct Checking {
    /// Lượt đang chạy; bật cờ này lên để dừng.
    stop: Option<Arc<AtomicBool>>,
    /// Đang đo CPU/GPU: hình trực tiếp phải nghỉ để không tranh máy.
    pub measuring: bool,
    /// Số hình máy ảnh thật sự gửi mỗi giây lúc đo.
    camera_fps: Option<f32>,
}

pub fn wire(c: &Config) {
    c.on_start_check(|| with_app(|a| a.start_check()));
    c.on_cancel_check(|| with_app(|a| a.cancel_check()));
    c.on_apply_tip(|id| with_app(|a| a.apply_tip(&id)));
}

fn number(v: f32) -> String {
    let s = if v >= 9.95 { format!("{v:.0}") } else { format!("{v:.1}") };
    if lang::english() { s } else { s.replace('.', ",") }
}
/// Mức của máy ảnh theo hình nó gửi.
fn camera_level(m: &CameraMode) -> i32 {
    match (m.width.max(m.height), m.fps) {
        (w, f) if w >= 1920 && f >= 50.0 => 3,
        (w, f) if w >= 1280 && f >= 24.0 => 2,
        _ => 1,
    }
}
fn levels(v: u64, steps: [u64; 3]) -> i32 {
    steps.iter().filter(|s| v >= **s).count() as i32
}
/// Chế độ máy ảnh nên đổi sang: máy khoẻ thì nét và mượt hơn, máy yếu thì nhẹ hơn.
fn better_mode(modes: &[CameraMode], now: usize, level: i32) -> Option<usize> {
    let cur = modes.get(now)?;
    let px = |m: &CameraMode| m.width * m.height;
    let pick = |ok: &dyn Fn(&CameraMode) -> bool| modes.iter().enumerate().filter(|(_, m)| ok(m)).max_by_key(|(_, m)| m.score()).map(|(i, _)| i);
    if level >= 2 {
        pick(&|_| true).filter(|i| modes[*i].score() > cur.score() && (modes[*i].fps > cur.fps + 5.0 || px(&modes[*i]) > px(cur)))
    } else if px(cur) > 1280 * 720 {
        pick(&|m| px(m) <= 1280 * 720 && (24.0..=31.0).contains(&m.fps))
    } else {
        None
    }
}

struct Tip {
    id: &'static str,
    text: String,
    action: &'static str,
}

impl App {
    fn start_check(&mut self) {
        if self.panel.check.stop.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.panel.check = Checking { stop: Some(stop.clone()), ..Checking::default() };
        self.config(|c| {
            c.set_check_state(CheckState::Running);
            c.set_check_step(tr("Đang xem máy ảnh").into());
            c.set_check_progress(0.02);
        });
        // Để máy ảnh chạy một nhịp cho số hình/giây ổn định rồi mới dừng nó lại.
        let live = self.camera.is_some() || self.synthetic;
        later(if live { 1300 } else { 0 }, move |a| if a.checking(&stop) { a.measure(stop) });
    }
    fn checking(&self, stop: &Arc<AtomicBool>) -> bool {
        self.panel.check.stop.as_ref().is_some_and(|s| Arc::ptr_eq(s, stop))
    }
    fn measure(&mut self, stop: Arc<AtomicBool>) {
        let live = (self.camera.is_some() || self.synthetic) && self.stats.fps > 0.0;
        self.panel.check.camera_fps = live.then_some(self.stats.fps);
        self.panel.check.measuring = true;
        self.apply_pause();
        let (gpu, models) = (self.engine.gpu.clone(), self.models.clone());
        spawn("check", move || {
            std::thread::sleep(Duration::from_millis(150)); // việc đang dở của hình trực tiếp xong hẳn
            let mine = stop.clone();
            let r = bench::run(&gpu, &models, &stop, move |step, p| {
                let mine = mine.clone();
                on_ui(move |a| if a.checking(&mine) {
                    a.config(|c| {
                        c.set_check_progress(0.1 + 0.9 * p);
                        c.set_check_step(match step {
                            Step::Gpu => tr("Đang đo card đồ hoạ"),
                            Step::Cpu => tr("Đang đo bộ xử lý"),
                            Step::Photo => tr("Đang thử xử lý ảnh chụp"),
                        }.into());
                    });
                });
            });
            on_ui(move |a| if a.checking(&stop) { a.measured(r) });
        });
    }
    fn measured(&mut self, r: Result<Option<Speed>>) {
        match r {
            Ok(Some(speed)) => {
                let t = pb_engine::local_time();
                let m = &self.machine;
                self.store.check = Some(Check { speed, at: [t[0], t[1], t[2], t[3], t[4]], cpu: m.cpu.clone().unwrap_or_default(), gpu: m.gpu.clone() });
                self.dirty = true;
            }
            Ok(None) => {}
            Err(e) => self.toast(&trf("Không đo được: {}", &[&lang::error(&e)]), true),
        }
        self.end_check();
    }
    pub fn cancel_check(&mut self) {
        if let Some(s) = &self.panel.check.stop {
            s.store(true, Relaxed);
            self.end_check();
        }
    }
    fn end_check(&mut self) {
        self.panel.check.stop = None;
        self.panel.check.measuring = false;
        self.apply_pause();
        self.show_check();
    }

    /// Kết quả đã lưu, chỉ khi vẫn là máy này.
    fn checked(&self) -> Option<&Check> {
        self.store.check.as_ref().filter(|c| c.gpu == self.machine.gpu && Some(&c.cpu) == self.machine.cpu.as_ref().or(Some(&String::new())))
    }
    fn level(&self, s: &Speed) -> i32 {
        s.cpu_level().min(s.gpu_level()).min(self.ram_level())
    }
    fn ram_level(&self) -> i32 {
        self.machine.ram.map_or(2, |g| levels(g, [4, 8, 16]))
    }
    /// Máy ảnh đang mở và chế độ của nó.
    fn camera_mode(&self) -> Option<(usize, &CameraMode)> {
        let mut i = 0;
        self.booth(|b| i = b.get_camera_mode_index().max(0) as usize);
        self.camera.as_ref()?;
        self.modes.get(i).map(|m| (i, m))
    }
    /// Hạ chế độ máy ảnh làm ảnh chụp kém nét, nên chỉ khuyên khi việc tự hạ cỡ xem trước không gánh nổi.
    fn camera_too_much(&self, s: &Speed) -> bool {
        !self.store.preview_auto || s.cpu_level().min(self.ram_level()) <= 1
    }
    /// Máy ảnh gửi ít hơn hẳn mức nó hứa: thường do phòng tối.
    fn camera_slow(&self) -> bool {
        matches!((self.panel.check.camera_fps, self.camera_mode()), (Some(f), Some((_, m))) if f < m.fps * 0.75)
    }

    /// Vẽ lại kết quả theo tình trạng máy lúc này (không đo lại).
    pub fn show_check(&self) {
        if self.panel.check.stop.is_some() {
            return;
        }
        let Some(k) = self.checked() else { return self.config(|c| c.set_check_state(CheckState::None)) };
        let s = &k.speed;
        let level = self.level(s);
        let fps = s.fps();
        let fps = if fps > 240.0 { trf("hơn {}", &[&240]) } else if fps >= 50.0 { format!("{:.0}", (fps / 10.0).round() * 10.0) } else { format!("{fps:.0}") };
        let title = match level {
            3 => tr("Máy của bạn chạy rất mượt"),
            2 => tr("Máy của bạn chạy mượt"),
            1 => tr("Máy của bạn dùng được"),
            _ => tr("Máy của bạn hơi yếu cho ứng dụng này"),
        };
        let detail = trf("Xử lý được khoảng {} hình/giây ở 1080p với 2 người và mọi hiệu ứng. Mỗi ảnh chụp xong sau {} giây.", &[&fps, &number((s.photo / 1000.0).max(0.1))]);
        let when = trf("Đo lúc {}", &[&format!("{:02}:{:02}, {:02}.{:02}.{}", k.at[3], k.at[4], k.at[2], k.at[1], k.at[0])]);
        let items = ModelRc::new(VecModel::from(self.check_items(s)));
        let tips: Vec<CheckTip> = self.tips(s, level).into_iter().map(|t| CheckTip { id: t.id.into(), text: t.text.into(), action: t.action.into() }).collect();
        self.config(|c| {
            c.set_check_level(level);
            c.set_check_title(title.into());
            c.set_check_detail(detail.into());
            c.set_check_when(when.into());
            c.set_check_items(items);
            if !c.get_check_tips().iter().eq(tips.iter().cloned()) {
                c.set_check_tips(ModelRc::new(VecModel::from(tips)));
            }
            c.set_check_state(CheckState::Done);
        });
    }
    fn check_items(&self, s: &Speed) -> Vec<CheckItem> {
        let m = &self.machine;
        let unknown = || tr("Không rõ").to_owned();
        let item = |id: &str, name: &str, value: String, need: &str, note: String, level: i32| CheckItem { id: id.into(), name: name.into(), value: value.into(), need: need.into(), note: note.into(), level };
        let mut v = vec![
            item("cpu", tr("Bộ xử lý"), m.cpu.clone().unwrap_or_else(unknown), tr("Core i5, Ryzen 5 đời 2019 trở lên"), trf("Bám khuôn mặt {} ms, tách nền {} ms", &[&number(s.face), &number(s.matte)]), s.cpu_level()),
            item("gpu", tr("Card đồ hoạ"), m.gpu.clone(), tr("Card rời, Intel Iris Xe hoặc tương đương"), trf("Vẽ xong một hình 1080p trong {} ms", &[&number(s.gpu)]), s.gpu_level()),
            item("ram", tr("Bộ nhớ (RAM)"), m.ram.map(|g| format!("{g} GB")).unwrap_or_else(unknown), tr("8 GB trở lên"), sysinfo::free_ram_gb().map(|g| trf("Đang trống {} GB", &[&number(g)])).unwrap_or_default(), self.ram_level()),
        ];
        // Đang dùng ảnh có sẵn thì máy ảnh tắt, không có gì để chấm.
        if self.stills.is_empty() {
            let name = self.devices.iter().find(|d| d.link == self.camera_link).map(|d| d.name.clone());
            let need = tr("1080p, 30 hình/giây");
            let note = self.panel.check.camera_fps.map(|f| trf("Thực nhận {} hình/giây", &[&f.round()])).unwrap_or_default();
            v.push(match (self.camera_mode(), name) {
                (Some((_, m)), Some(n)) => item("camera", tr("Máy ảnh"), format!("{n} ({})", m.label()), need, note, camera_level(m) - self.camera_slow() as i32),
                (_, Some(n)) => item("camera", tr("Máy ảnh"), n, need, tr("Chưa có hình").into(), 0),
                _ => item("camera", tr("Máy ảnh"), tr("Chưa có camera").into(), need, String::new(), 0),
            });
        }
        if let Some([free, total]) = self.panel.space {
            v.push(item("disk", tr("Ổ lưu ảnh"), trf("Còn trống {}", &[&size_text(free)]), tr("Trống từ 10 GB"), trf("Tổng {}", &[&size_text(total)]), levels(free, [GB / 2, 2 * GB, 10 * GB])));
        }
        v
    }
    fn tips(&self, s: &Speed, level: i32) -> Vec<Tip> {
        let mut v = Vec::new();
        let mut tip = |id, text: String, action| v.push(Tip { id, text, action });
        if sysinfo::on_battery() {
            tip("power", tr("Máy đang chạy bằng pin nên bị giảm tốc. Cắm sạc rồi đo lại.").into(), "");
        }
        if s.software {
            tip("driver", tr("Windows chưa nhận card đồ hoạ. Cài driver mới nhất từ trang của hãng sản xuất.").into(), "");
        } else if s.gpu_level() <= 1 {
            tip("driver", tr("Cập nhật driver card đồ hoạ và đóng các ứng dụng đang dùng nó (trò chơi, quay màn hình).").into(), "");
        }
        if let Some((now, m)) = self.camera_mode() {
            if let Some(i) = better_mode(&self.modes, now, level).filter(|_| level >= 2 || self.camera_too_much(s)) {
                let to = self.modes[i].label();
                tip("camera-mode", if level >= 2 { trf("Máy ảnh đang ở {}. Máy bạn đủ sức chạy {} cho hình đẹp hơn.", &[&m.label(), &to]) } else { trf("Đổi máy ảnh sang {} để máy đỡ nặng.", &[&to]) }, tr("Đổi"));
            }
            if self.camera_slow() {
                tip("light", tr("Máy ảnh gửi ít hình hơn mức đã chọn, thường do thiếu sáng. Hãy bật thêm đèn.").into(), "");
            }
        }
        if self.stills.is_empty() && self.devices.is_empty() {
            tip("camera", tr("Chưa thấy máy ảnh. Cắm webcam vào cổng USB rồi đợi vài giây.").into(), "");
        }
        if level <= 1 {
            let e = self.engine.settings();
            if e.params.get(P::BGBLUR) > 0.0 || e.params.get(P::FOCUS) > 0.0 || e.background > 0 || e.backdrop.is_some() {
                tip("blur", tr("Tắt xoá phông và thay nền khi xem trực tiếp để hình đỡ giật.").into(), tr("Tắt"));
            }
            if self.store.gesture {
                tip("gesture", tr("Tắt chụp bằng dấu tay để bộ xử lý rảnh hơn.").into(), tr("Tắt"));
            }
        }
        if let Some(g) = sysinfo::free_ram_gb().filter(|g| *g < 1.5) {
            tip("memory", trf("Bộ nhớ chỉ còn trống {} GB. Đóng bớt ứng dụng khác khi chụp.", &[&number(g)]), "");
        }
        if self.panel.space.is_some_and(|n| n[0] < 2 * GB) {
            tip("disk", tr("Ổ lưu ảnh sắp đầy. Dọn bớt hoặc chọn thư mục ở ổ khác.").into(), tr("Chọn thư mục"));
        }
        v
    }
    fn apply_tip(&mut self, id: &str) {
        match id {
            "camera-mode" => {
                let level = self.checked().map_or(2, |k| self.level(&k.speed));
                if let Some(i) = self.camera_mode().and_then(|(now, _)| better_mode(&self.modes, now, level)) {
                    self.panel.check.camera_fps = None;
                    self.select_mode(i);
                }
            }
            "blur" => {
                self.set(|s| {
                    s.params.set(DEFS[P::BGBLUR as usize].key, 0.0);
                    s.params.set(DEFS[P::FOCUS as usize].key, 0.0);
                });
                self.select_background(0);
                self.sync_params();
            }
            "gesture" => {
                self.store.gesture = false;
                self.dirty = true;
                self.booth(|b| b.set_gesture_on(false));
                self.engine.watch_gesture(false);
            }
            "disk" => self.pick_photo_dir(),
            _ => {}
        }
        self.show_check();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_mode_advice() {
        let m = |w, h, f| CameraMode::wanted(w, h, f);
        let all = [m(1280, 720, 30), m(1920, 1080, 30), m(1920, 1080, 60), m(3840, 2160, 30), m(640, 480, 30)];
        assert_eq!(better_mode(&all, 1, 3), Some(2)); // máy khoẻ: lên 60 hình/giây
        assert_eq!(better_mode(&all, 2, 3), None);
        assert_eq!(better_mode(&all, 1, 1), Some(0)); // máy yếu: xuống 720p
        assert_eq!(better_mode(&all, 0, 0), None);
        assert_eq!(better_mode(&all[3..4], 0, 1), None); // không có chế độ nào nhẹ hơn
        assert_eq!(better_mode(&[], 0, 3), None);
        assert_eq!(all.each_ref().map(camera_level), [2, 2, 3, 2, 1]);
    }
    #[test]
    fn storage_levels() {
        let l = |g: u64| levels(g * GB, [GB / 2, 2 * GB, 10 * GB]);
        assert_eq!([l(0), l(1), l(2), l(50)], [0, 1, 2, 3]);
    }
}
