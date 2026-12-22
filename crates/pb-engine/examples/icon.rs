//! Tạo app/app.ico từ assets/brand/app-icon.svg: icon <thư mục dự án>
use pb_engine::compose::Composer;
fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("thư mục dự án"));
    let c = Composer::load(&root.join("assets")).unwrap();
    let pngs: Vec<(u32, Vec<u8>)> = [16, 24, 32, 48, 64, 256].map(|n| (n, c.raster("brand/app-icon.svg", n).unwrap().encode_png().unwrap())).into();
    let mut ico = vec![0, 0, 1, 0, pngs.len() as u8, 0];
    let mut at = 6 + 16 * pngs.len() as u32;
    for (n, p) in &pngs {
        ico.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]); // 256 ghi là 0
        ico.extend((p.len() as u32).to_le_bytes());
        ico.extend(at.to_le_bytes());
        at += p.len() as u32;
    }
    pngs.iter().for_each(|(_, p)| ico.extend(p));
    std::fs::write(root.join("app/app.ico"), ico).unwrap();
}
