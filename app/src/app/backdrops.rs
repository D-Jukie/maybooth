//! Ảnh nền người dùng tải lên. App giữ bản sao đã thu gọn trong thư mục dữ liệu nên
//! xoá, đổi tên ảnh gốc hay rút USB đều không mất; xoá ở đây cũng không đụng tới ảnh gốc.
use super::*;

/// Đủ nét cho khung hình lớn nhất mà không tốn bộ nhớ card đồ hoạ.
const MAX_SIDE: u32 = 2560;
const THUMB: [u32; 2] = [240, 150];

#[derive(Default)]
pub struct Backdrops {
    items: Vec<(String, Image)>,
    /// Lần chọn gần nhất: ảnh nạp xong muộn hơn lựa chọn mới thì bỏ.
    turn: u64,
    adding: bool,
}

fn dir() -> PathBuf {
    crate::store::data_dir().join("backgrounds")
}
fn file(id: &str) -> PathBuf {
    dir().join(format!("{id}.jpg"))
}
fn thumb_file(id: &str) -> PathBuf {
    dir().join(format!("{id}.thumb"))
}

/// Mở ảnh đúng chiều, thu gọn, bỏ phần trong suốt (đặt trên nền trắng).
fn open(path: &Path) -> Result<RgbaImage> {
    let f = Frame::open(path, MAX_SIDE).map_err(|_| anyhow::anyhow!("tệp hỏng hoặc không phải ảnh"))?;
    let mut img = RgbaImage::from_raw(f.width, f.height, f.data).context("tệp hỏng hoặc không phải ảnh")?;
    for p in img.pixels_mut().filter(|p| p.0[3] < 255) {
        let a = p.0[3] as u32;
        (0..3).for_each(|i| p.0[i] = ((p.0[i] as u32 * a + 255 * (255 - a)) / 255) as u8);
        p.0[3] = 255;
    }
    Ok(img)
}
fn small(i: &RgbaImage) -> RgbaImage {
    let [w, h] = THUMB;
    let k = (i.width() as f32 / w as f32).min(i.height() as f32 / h as f32);
    let (cw, ch) = (((w as f32 * k) as u32).clamp(1, i.width()), ((h as f32 * k) as u32).clamp(1, i.height()));
    image::imageops::thumbnail(&*image::imageops::crop_imm(i, (i.width() - cw) / 2, (i.height() - ch) / 2, cw, ch), w, h)
}
fn store(path: &Path, id: &str) -> Result<RgbaImage> {
    let img = open(path)?;
    let t = small(&img);
    std::fs::create_dir_all(dir()).context("không tạo được thư mục lưu")?;
    let rgb = |i: &RgbaImage| image::DynamicImage::ImageRgba8(i.clone()).into_rgb8();
    compose::save_rgb(&rgb(&t), &thumb_file(id), Some(88))?;
    compose::save_rgb(&rgb(&img), &file(id), Some(93))?;
    Ok(t)
}
/// Ảnh nhỏ của các ảnh nền đã có, mới nhất trước.
fn load_all() -> Vec<(String, RgbaImage)> {
    let mut ids: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jpg"))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.into_iter()
        .filter_map(|id| {
            let saved = std::fs::read(thumb_file(&id)).ok().and_then(|d| image::load_from_memory(&d).ok()).map(|i| i.to_rgba8());
            let t = saved.or_else(|| open(&file(&id)).ok().map(|i| small(&i)))?;
            Some((id, t))
        })
        .collect()
}
fn picture(t: &RgbaImage) -> Image {
    Image::from_rgba8(pixels(t, t.width(), t.height()))
}

pub fn wire(b: &Booth) {
    b.on_add_backdrops(|| with_app(|a| a.pick_backdrops()));
    b.on_select_backdrop(|id| with_app(|a| a.select_backdrop(&id)));
    b.on_remove_backdrop(|id| with_app(|a| a.remove_backdrop(&id)));
}

impl App {
    pub fn init_backdrops(&self) {
        spawn("backdrops", || {
            let v = load_all();
            on_ui(move |a| {
                let old = v.iter().map(|(id, t)| (id.clone(), picture(t))).filter(|n| !a.backdrops.items.iter().any(|i| i.0 == n.0)).collect::<Vec<_>>();
                a.backdrops.items.extend(old);
                a.show_backdrops();
            });
        });
    }
    fn show_backdrops(&self) {
        let v: Vec<BackdropInfo> = self.backdrops.items.iter().map(|(id, t)| BackdropInfo { id: id.as_str().into(), thumb: t.clone() }).collect();
        self.booth(|b| b.set_backdrops(ModelRc::new(VecModel::from(v))));
        self.show_backdrop_busy();
    }
    fn show_backdrop_busy(&self) {
        self.booth(|b| b.set_backdrop_busy(self.backdrops.adding));
    }
    fn pick_backdrops(&mut self) {
        if self.backdrops.adding {
            return;
        }
        spawn("pick", || {
            let files = rfd::FileDialog::new().set_title(tr("Chọn ảnh nền")).add_filter(tr("Ảnh"), &["jpg", "jpeg", "png", "webp", "bmp"]).pick_files().unwrap_or_default();
            if !files.is_empty() {
                on_ui(move |a| a.add_backdrops(files));
            }
        });
    }
    pub fn add_backdrops(&mut self, files: Vec<PathBuf>) {
        self.backdrops.adding = true;
        self.show_backdrop_busy();
        spawn("add-backdrops", move || {
            let t = pb_engine::local_time();
            let n = files.len();
            let mut added = Vec::new();
            let mut failed = None;
            for (i, f) in files.iter().enumerate() {
                // Số cuối đếm ngược: lần sau mở app vẫn đúng thứ tự người dùng đã chọn.
                let id = format!("{:04}{:02}{:02}{:02}{:02}{:02}{:03}_{:03}", t[0], t[1], t[2], t[3], t[4], t[5], t[6], n - i);
                match store(f, &id) {
                    Ok(t) => added.push((id, t)),
                    Err(e) => failed = Some(e),
                }
            }
            on_ui(move |a| {
                a.backdrops.adding = false;
                let first = added.first().map(|x| x.0.clone());
                a.backdrops.items.splice(0..0, added.iter().map(|(id, t)| (id.clone(), picture(t))));
                a.show_backdrops();
                if let Some(e) = failed {
                    a.toast(&trf("Không thêm được {} ảnh: {}", &[&(n - added.len()), &lang::error(&e)]), true);
                }
                if let Some(id) = first {
                    a.select_backdrop(&id);
                }
            });
        });
    }
    fn select_backdrop(&mut self, id: &str) {
        let mut now = SharedString::new();
        self.booth(|b| now = b.get_backdrop_id());
        if now == id {
            return self.select_background(0);
        }
        self.backdrops.turn += 1;
        self.booth(|b| {
            b.set_backdrop_id(id.into());
            b.set_background_index(-1);
        });
        let (turn, id, gpu) = (self.backdrops.turn, id.to_owned(), self.engine.gpu.clone());
        spawn("load-backdrop", move || {
            let r = open(&file(&id)).map(|i| Arc::new(gpu.backdrop(id, i)));
            on_ui(move |a| {
                if a.backdrops.turn != turn {
                    return;
                }
                match r {
                    Ok(b) => {
                        a.set(|s| (s.background, s.backdrop) = (0, Some(b)));
                    }
                    Err(e) => {
                        a.select_background(0);
                        a.toast(&trf("Không mở được ảnh: {}", &[&lang::error(&e)]), true);
                    }
                }
            });
        });
    }
    /// Bỏ ảnh nền trên giao diện (phần engine do nơi gọi đổi).
    pub fn forget_backdrop(&mut self) {
        self.backdrops.turn += 1;
        self.booth(|b| b.set_backdrop_id("".into()));
    }
    fn remove_backdrop(&mut self, id: &str) {
        let Some(i) = self.backdrops.items.iter().position(|x| x.0 == id) else { return };
        self.backdrops.items.remove(i);
        let mut used = false;
        self.booth(|b| used = b.get_backdrop_id() == id);
        if used {
            self.select_background(0);
        }
        // `id` nằm trong danh sách do app tự đặt tên nên đường dẫn luôn trong thư mục của app.
        let _ = std::fs::remove_file(file(id));
        let _ = std::fs::remove_file(thumb_file(id));
        self.show_backdrops();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbs_fill_the_tile() {
        for (w, h) in [(2560, 400), (300, 2000), (1, 1), (240, 150)] {
            let t = small(&RgbaImage::from_pixel(w, h, image::Rgba([10, 200, 30, 255])));
            assert_eq!([t.width(), t.height()], THUMB);
            assert!(t.pixels().all(|p| p.0 == [10, 200, 30, 255]));
        }
    }
}
