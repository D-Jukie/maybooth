//! Chọn cỡ hình xem trước vừa sức card đồ hoạ. Ảnh chụp không đi qua đây nên luôn đủ độ nét.
//!
//! Chỉ hạ khi card thật sự vẽ không kịp camera, và chỉ nâng lại khi chắc chắn kịp, nên hình không đổi cỡ qua lại.

/// Cạnh ngắn của các cỡ được dùng.
const SHORT: [u32; 4] = [1080, 720, 540, 360];
/// Đủ cho 40 hình/giây thì không đánh đổi độ nét để lấy mượt hơn nữa.
const ENOUGH_MS: f32 = 25.0;

pub struct Fit {
    /// Cạnh ngắn tối đa; u32::MAX = giữ nguyên cỡ camera.
    short: u32,
    ms: f32,
    samples: u32,
    over: f32,
    under: f32,
}

pub fn size([w, h]: [u32; 2], short: u32) -> [u32; 2] {
    let m = w.min(h);
    if short >= m {
        return [w, h];
    }
    [w, h].map(|v| ((v as u64 * short as u64 / m as u64) as u32 + 1) & !1)
}
fn area(s: [u32; 2]) -> f32 {
    s[0] as f32 * s[1] as f32
}

impl Fit {
    /// Máy không có card đồ hoạ (vẽ bằng CPU) thì bắt đầu ngay từ cỡ nhỏ nhất.
    pub fn new(software: bool) -> Self {
        Self { short: if software { SHORT[3] } else { u32::MAX }, ms: 0.0, samples: 0, over: 0.0, under: 0.0 }
    }
    pub fn size(&self, frame: [u32; 2]) -> [u32; 2] {
        size(frame, self.short)
    }
    fn go(&mut self, short: u32) {
        *self = Self { short, ..Self::new(false) };
    }
    /// Một lần đo mới: card mất `ms` để vẽ một khung ở cỡ hiện tại. `every` = camera gửi hình cách nhau bao lâu,
    /// `dt` = thời gian từ lần đo trước (giây).
    pub fn measured(&mut self, ms: f32, every: f32, dt: f32, frame: [u32; 2]) {
        self.samples += 1;
        // Khung đầu sau khi đổi cỡ còn cấp bộ nhớ: bỏ qua.
        if self.samples == 1 {
            return;
        }
        self.ms = if self.samples == 2 { ms } else { self.ms + (ms - self.ms) * 0.2 };
        let budget = every.max(ENOUGH_MS);
        let now = area(self.size(frame));
        let steps: Vec<u32> = std::iter::once(u32::MAX).chain(SHORT.into_iter().filter(|s| *s < frame[0].min(frame[1]))).collect();
        let at = steps.iter().position(|s| size(frame, *s) == self.size(frame)).unwrap_or(0);
        let guess = |s: u32| self.ms * area(size(frame, s)) / now;
        self.over = if self.ms > budget * 0.85 { self.over + dt } else { 0.0 };
        let up = at > 0 && guess(steps[at - 1]) < budget * 0.6;
        self.under = if up { self.under + dt } else { 0.0 };
        if self.over >= 1.0 && at + 1 < steps.len() {
            let lower = &steps[at + 1..];
            self.go(*lower.iter().find(|s| guess(**s) < budget * 0.7).unwrap_or(&lower[lower.len() - 1]));
        } else if self.under >= 4.0 {
            self.go(steps[at - 1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HD: [u32; 2] = [1920, 1080];

    /// Chạy `secs` giây trên card vẽ 1080p hết `full` ms (một phần tư là chi phí cố định): mọi cỡ đã dùng.
    fn play(f: &mut Fit, full: f32, every: f32, secs: f32) -> Vec<u32> {
        let mut seen = vec![f.size(HD)[1]];
        let mut t = 0.0;
        while t < secs {
            let ms = full * (0.25 + 0.75 * area(f.size(HD)) / area(HD));
            let dt = ms.max(every) / 1e3;
            f.measured(ms, every, dt, HD);
            t += dt;
            if *seen.last().unwrap() != f.size(HD)[1] {
                seen.push(f.size(HD)[1]);
            }
        }
        seen
    }

    #[test]
    fn sizes() {
        assert_eq!([720, 540, 360].map(|s| size(HD, s)), [[1280, 720], [960, 540], [640, 360]]);
        assert_eq!(size([1080, 1920], 720), [720, 1280]); // máy ảnh xoay dọc
        assert_eq!(size([640, 480], 720), [640, 480]);
        assert!(size([1366, 768], 540).iter().all(|v| v % 2 == 0));
    }
    #[test]
    fn strong_machines_keep_full_detail() {
        assert_eq!(play(&mut Fit::new(false), 1.2, 33.3, 30.0), [1080]);
        assert_eq!(play(&mut Fit::new(false), 11.0, 33.3, 30.0), [1080]); // card Intel tích hợp
        assert_eq!(play(&mut Fit::new(false), 18.0, 16.7, 30.0), [1080]); // camera 60 hình/giây, máy đạt 50
    }
    #[test]
    fn weak_machines_step_down_once_and_stay() {
        assert_eq!(play(&mut Fit::new(false), 40.0, 33.3, 60.0), [1080, 720]);
        assert_eq!(play(&mut Fit::new(false), 1200.0, 33.3, 60.0), [1080, 360]);
        assert_eq!(play(&mut Fit::new(true), 1200.0, 33.3, 60.0), [360]);
        for full in (5..300).step_by(5) {
            let seen = play(&mut Fit::new(false), full as f32, 33.3, 120.0);
            assert!(seen.windows(2).all(|w| w[1] < w[0]), "đổi cỡ qua lại ở {full} ms: {seen:?}");
        }
    }
    #[test]
    fn climbs_back_when_the_load_is_gone() {
        let mut f = Fit::new(false);
        play(&mut f, 80.0, 33.3, 20.0);
        assert!(f.size(HD)[1] < 1080);
        assert_eq!(*play(&mut f, 8.0, 33.3, 30.0).last().unwrap(), 1080);
    }
    #[test]
    fn one_slow_moment_changes_nothing() {
        let mut f = Fit::new(false);
        play(&mut f, 10.0, 33.3, 3.0);
        for _ in 0..5 {
            f.measured(90.0, 33.3, 0.033, HD);
        }
        assert_eq!(play(&mut f, 10.0, 33.3, 5.0), [1080]);
    }
}
