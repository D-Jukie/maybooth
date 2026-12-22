//! Tiếng bíp đếm ngược và tiếng màn trập, tự tổng hợp nên không cần tệp âm thanh.
use std::f32::consts::TAU;
use std::sync::OnceLock;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

const RATE: usize = 44100;

#[derive(Clone, Copy)]
pub enum Sound {
    Tick,
    /// Giây cuối trước khi chụp: cao hơn một chút.
    Last,
    Shutter,
}

/// Phát rồi trả về ngay; máy không có loa thì im lặng bỏ qua.
pub fn play(s: Sound) {
    static WAVES: OnceLock<[Vec<u8>; 3]> = OnceLock::new();
    let _ = std::thread::Builder::new().name("sound".into()).spawn(move || {
        let w = WAVES.get_or_init(|| [wav(&bell(880.0)), wav(&bell(1318.5)), wav(&shutter())]);
        emit(&w[s as usize]);
    });
}
/// Windows đọc tiếp dữ liệu trong lúc phát nền nên nó phải sống mãi.
fn emit(w: &'static [u8]) -> bool {
    unsafe { PlaySoundW(PCWSTR(w.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) }.as_bool()
}

fn bell(f: f32) -> Vec<f32> {
    (0..RATE * 16 / 100)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let env = (t / 0.004).min(1.0) * (-t * 26.0).exp();
            env * 0.32 * ((TAU * f * t).sin() + 0.25 * (TAU * f * 2.0 * t).sin())
        })
        .collect()
}

/// Hai tiếng lách cách ngắn: màn trập mở rồi đóng.
fn shutter() -> Vec<f32> {
    let (mut seed, mut low, mut band) = (0x2545_f491u32, 0.0f32, 0.0f32);
    (0..RATE * 20 / 100)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            low += (noise - low) * 0.45;
            band += (low - band) * 0.08;
            let hit = |at: f32, decay: f32| if t < at { 0.0 } else { ((t - at) / 0.0008).min(1.0) * (-(t - at) * decay).exp() };
            let thud = (TAU * 170.0 * t).sin() * hit(0.0, 70.0) * 0.18;
            ((low - band) * (hit(0.0, 110.0) * 0.75 + hit(0.075, 75.0) * 0.6) + thud).clamp(-0.9, 0.9)
        })
        .collect()
}

fn wav(v: &[f32]) -> Vec<u8> {
    let n = (v.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + n as usize);
    o.extend(b"RIFF");
    o.extend((36 + n).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend([1, 0, 1, 0]); // PCM, một kênh
    o.extend((RATE as u32).to_le_bytes());
    o.extend((RATE as u32 * 2).to_le_bytes());
    o.extend([2, 0, 16, 0]);
    o.extend(b"data");
    o.extend(n.to_le_bytes());
    v.iter().for_each(|x| o.extend(((x * 32767.0) as i16).to_le_bytes()));
    o
}

#[cfg(test)]
mod tests {
    #[test]
    fn sóng_hợp_lệ() {
        for v in [super::bell(880.0), super::shutter()] {
            let peak = v.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!((0.15..0.95).contains(&peak), "đỉnh {peak}");
            assert!(v.last().unwrap().abs() < 0.01, "hết tiếng phải về 0, không lụp bụp");
            assert_eq!(super::wav(&v).len(), 44 + v.len() * 2);
        }
        // Phát thử một đoạn im lặng: Windows chấp nhận định dạng này (máy không có loa thì bỏ qua).
        println!("phát được: {}", super::emit(super::wav(&[0.0; 4410]).leak()));
    }
}
