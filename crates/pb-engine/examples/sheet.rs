//! Xem mọi khung: sheet <root> <layout> <ra.png> <ảnh...>
use pb_engine::compose::*; use std::{path::Path, sync::Arc};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let c = Composer::load(&Path::new(&a[0]).join("assets"))?; let l = layout(&a[1]);
    let imgs: Vec<_> = a[3..].iter().map(|p| Ok(Some(Arc::new(fit_shot(image::open(p)?.to_rgba8(), l))))).collect::<anyhow::Result<_>>()?;
    let shots: Vec<_> = (0..l.shots()).map(|i| imgs[i % imgs.len()].clone()).collect();
    let k = if l.cols == 1 && l.rows > 1 { 0.36 } else { 0.24 };
    let (w, h) = ((l.w * k).round() as u32, (l.h * k).round() as u32); let cols = if w < 250 { 9 } else { 7 };
    let n = c.themes.len() as u32; let mut out = image::RgbaImage::from_pixel(cols * (w + 8), n.div_ceil(cols) * (h + 8), image::Rgba([40, 40, 44, 255]));
    let t0 = std::time::Instant::now();
    for (i, t) in c.themes.iter().enumerate() {
        let pm = c.compose(&ComposeInput { layout: l, theme: t, shots: &shots, caption: "", date: Some("22.12.2026"), stickers: &[], scale: k })?;
        let im = image::RgbaImage::from_raw(pm.width(), pm.height(), pm.data().to_vec()).unwrap();
        image::imageops::overlay(&mut out, &im, ((i as u32 % cols) * (w + 8)) as i64, ((i as u32 / cols) * (h + 8)) as i64);
    }
    println!("{} khung, {:.1?}", n, t0.elapsed()); let t0 = std::time::Instant::now();
    let pm = c.compose(&ComposeInput { layout: l, theme: &c.themes[6], shots: &shots, caption: "", date: Some("22.12.2026"), stickers: &[], scale: EXPORT_SCALE })?;
    println!("xuất {}x{} {:.1?}", pm.width(), pm.height(), t0.elapsed()); let t0 = std::time::Instant::now();
    save_png(&pm, Path::new(&format!("{}.full.png", a[2])))?; println!("ghi PNG {:.1?}", t0.elapsed());
    out.save(&a[2])?; Ok(())
}
