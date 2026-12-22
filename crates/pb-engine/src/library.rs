//! Thư viện ảnh đã chụp: đọc thư mục lưu ảnh, sắp xếp, chia nhóm, tải ảnh nhỏ và ảnh xem lớn.
use crate::lang::{english, tr, trf};
use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    /// Rộng × cao; 0 nếu tệp hỏng.
    pub size: [u32; 2],
    /// Lúc chụp, giờ địa phương: năm, tháng, ngày, giờ, phút, giây.
    pub when: [u16; 6],
    pub modified: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Date,
    TimeOfDay,
    Bytes,
    Pixels,
    Name,
}
impl Sort {
    pub const ALL: [(Self, &str); 5] = [
        (Self::Date, "Ngày chụp"),
        (Self::TimeOfDay, "Giờ trong ngày"),
        (Self::Bytes, "Dung lượng"),
        (Self::Pixels, "Kích thước"),
        (Self::Name, "Tên"),
    ];
    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).map_or(Self::Date, |s| s.0)
    }
}

/// Đọc danh sách ảnh trong thư mục (không vào thư mục con). Chưa có thư mục = chưa có ảnh.
pub fn scan(dir: &Path) -> Vec<Photo> {
    let Ok(list) = std::fs::read_dir(dir) else { return Vec::new() };
    list.flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            let meta = e.metadata().ok()?;
            if !meta.is_file() || !["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext.as_str()) {
                return None;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let when = stamp(&name).unwrap_or_else(|| {
                let t = crate::local_time_of(modified);
                [t[0], t[1], t[2], t[3], t[4], t[5]]
            });
            Some(Photo { size: dimensions(&path).unwrap_or_default(), bytes: meta.len(), name, when, modified, path })
        })
        .collect()
}

/// Giờ chụp ghi trong tên tệp `Photobooth_20261222_190126_045.png`: vẫn đúng khi tệp bị chép đi nơi khác.
fn stamp(name: &str) -> Option<[u16; 6]> {
    let mut parts = name.strip_prefix("Photobooth_")?.split(['_', '.']);
    let (d, t) = (parts.next()?, parts.next()?);
    if d.len() != 8 || t.len() != 6 || !d.bytes().chain(t.bytes()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = |s: &str| s.parse::<u16>().unwrap_or(0);
    let w = [n(&d[..4]), n(&d[4..6]), n(&d[6..]), n(&t[..2]), n(&t[2..4]), n(&t[4..])];
    ((1..=12).contains(&w[1]) && (1..=31).contains(&w[2]) && w[3] < 24 && w[4] < 60 && w[5] < 60).then_some(w)
}

pub fn sort(v: &mut [Photo], by: Sort, descending: bool) {
    let area = |p: &Photo| p.size[0] as u64 * p.size[1] as u64;
    v.sort_by(|a, b| {
        let o = match by {
            Sort::Date => a.when.cmp(&b.when),
            Sort::TimeOfDay => a.when[3..].cmp(&b.when[3..]),
            Sort::Bytes => a.bytes.cmp(&b.bytes),
            Sort::Pixels => area(a).cmp(&area(b)),
            Sort::Name => natural(&a.name, &b.name),
        };
        let o = if descending { o.reverse() } else { o };
        // Bằng nhau thì ảnh mới đứng trước, cuối cùng là tên để thứ tự luôn cố định.
        o.then_with(|| b.when.cmp(&a.when)).then_with(|| natural(&a.name, &b.name)).then_with(|| a.name.cmp(&b.name))
    });
}

/// So tên không phân biệt hoa thường, số so theo giá trị: "ảnh 2" trước "ảnh 10".
fn natural(a: &str, b: &str) -> Ordering {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |s: &[char], k: usize| k + s[k..].iter().take_while(|c| c.is_ascii_digit()).count();
            let (ie, je) = (run(&a, i), run(&b, j));
            let trim = |s: &[char]| s.iter().skip_while(|c| **c == '0').collect::<String>();
            let (x, y) = (trim(&a[i..ie]), trim(&b[j..je]));
            let o = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
            if o.is_ne() {
                return o;
            }
            (i, j) = (ie, je);
        } else {
            let o = a[i].cmp(&b[j]);
            if o.is_ne() {
                return o;
            }
            (i, j) = (i + 1, j + 1);
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Tên nhóm khi sắp theo ngày hoặc giờ; các kiểu khác không chia nhóm. `today`: năm, tháng, ngày.
pub fn group(p: &Photo, by: Sort, today: [u16; 3]) -> Option<String> {
    let w = p.when;
    match by {
        Sort::Date => Some(match day_number(today) - day_number([w[0], w[1], w[2]]) {
            0 => tr("Hôm nay").into(),
            1 => tr("Hôm qua").into(),
            _ => date_text(p),
        }),
        Sort::TimeOfDay => Some(trf("{} giờ", &[&w[3]])),
        _ => None,
    }
}
/// Số ngày tính từ một mốc cố định (lịch Gregory).
fn day_number([y, m, d]: [u16; 3]) -> i64 {
    let (y, m, d) = (y as i64 - (m <= 2) as i64, m as i64, d as i64);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d;
    y * 365 + y / 4 - y / 100 + y / 400 + doy
}

pub fn date_text(p: &Photo) -> String {
    format!("{:02}.{:02}.{}", p.when[2], p.when[1], p.when[0])
}
pub fn time_text(p: &Photo) -> String {
    format!("{:02}:{:02}", p.when[3], p.when[4])
}
pub fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1048576.0;
    let comma = |s: String| if english() { s } else { s.replace('.', ",") };
    if mb >= 1048576.0 {
        comma(format!("{:.1} TB", mb / 1048576.0))
    } else if mb >= 1024.0 {
        comma(format!("{:.1} GB", mb / 1024.0))
    } else if mb >= 100.0 {
        format!("{mb:.0} MB")
    } else if mb >= 1.0 {
        comma(format!("{mb:.1} MB"))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

fn dimensions(path: &Path) -> Result<[u32; 2]> {
    let mut d = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let (w, h) = d.dimensions();
    use image::metadata::Orientation::*;
    // Ảnh điện thoại chụp dọc được lưu nằm ngang kèm cờ xoay.
    Ok(if matches!(d.orientation()?, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) { [h, w] } else { [w, h] })
}

/// Mở ảnh đúng chiều, thu nhỏ cho vừa `max` (rộng, cao); ảnh nhỏ hơn thì giữ nguyên.
pub fn open(path: &Path, max: [u32; 2]) -> Result<RgbaImage> {
    let mut d = ImageReader::open(path)?.with_guessed_format()?.into_decoder().context("ảnh hỏng hoặc không đọc được")?;
    let o = d.orientation()?;
    let mut img = DynamicImage::from_decoder(d)?;
    img.apply_orientation(o);
    if img.width() > max[0] || img.height() > max[1] {
        img = img.thumbnail(max[0], max[1]);
    }
    Ok(img.into_rgba8())
}

/// Chuyển các tệp vào Thùng rác trong một lượt. Ổ không có Thùng rác (USB, ổ mạng) thì Windows tự hỏi trước khi xoá hẳn.
/// `Ok(false)`: người dùng từ chối ở hộp thoại đó. Có lỗi hay bị từ chối thì một phần tệp vẫn có thể đã xoá: xem `exists`.
pub fn recycle(paths: &[PathBuf]) -> Result<bool> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::*;
    // Đường dẫn tương đối thì Windows bỏ qua Thùng rác và xoá hẳn.
    let files: Vec<&PathBuf> = paths.iter().filter(|p| p.is_absolute() && p.is_file()).collect();
    anyhow::ensure!(!files.is_empty(), "không còn tệp này");
    // Mỗi đường dẫn kết thúc bằng một số 0, cả danh sách thêm một số 0 nữa.
    let from: Vec<u16> = files.iter().flat_map(|p| p.as_os_str().encode_wide().chain([0])).chain([0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING).0 as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted.as_bool() {
        return Ok(false);
    }
    anyhow::ensure!(code == 0 && !files.iter().any(|p| p.exists()), "tệp đang được dùng hoặc không có quyền xoá");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(name: &str, when: [u16; 6], bytes: u64, size: [u32; 2]) -> Photo {
        Photo { path: name.into(), name: name.into(), bytes, size, when, modified: SystemTime::UNIX_EPOCH }
    }
    fn order(v: &mut [Photo], by: Sort, desc: bool) -> String {
        sort(v, by, desc);
        v.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn sorts_every_way() {
        let mut v = vec![
            photo("a10", [2026, 12, 21, 20, 5, 0], 300, [100, 300]),
            photo("A2", [2026, 12, 22, 8, 30, 0], 900, [50, 50]),
            photo("b1", [2025, 1, 3, 12, 0, 0], 300, [400, 400]),
        ];
        assert_eq!(order(&mut v, Sort::Date, true), "A2 a10 b1");
        assert_eq!(order(&mut v, Sort::Date, false), "b1 a10 A2");
        assert_eq!(order(&mut v, Sort::TimeOfDay, false), "A2 b1 a10");
        assert_eq!(order(&mut v, Sort::Bytes, true), "A2 a10 b1"); // cùng dung lượng: mới trước
        assert_eq!(order(&mut v, Sort::Bytes, false), "a10 b1 A2");
        assert_eq!(order(&mut v, Sort::Pixels, true), "b1 a10 A2");
        assert_eq!(order(&mut v, Sort::Name, false), "A2 a10 b1"); // 2 trước 10
    }

    #[test]
    fn groups_by_real_calendar_days() {
        let g = |w: [u16; 3], today| group(&photo("x", [w[0], w[1], w[2], 9, 0, 0], 0, [1, 1]), Sort::Date, today).unwrap();
        assert_eq!(g([2026, 12, 22], [2026, 12, 22]), "Hôm nay");
        assert_eq!(g([2026, 12, 31], [2027, 1, 1]), "Hôm qua");
        assert_eq!(g([2028, 2, 29], [2028, 3, 1]), "Hôm qua");
        assert_eq!(g([2027, 2, 28], [2027, 3, 1]), "Hôm qua");
        assert_eq!(g([2028, 2, 28], [2028, 3, 1]), "28.02.2028");
        assert_eq!(g([2027, 1, 2], [2027, 1, 1]), "02.01.2027"); // đồng hồ máy bị lùi
        assert_eq!(group(&photo("x", [2026, 1, 1, 7, 5, 0], 0, [1, 1]), Sort::TimeOfDay, [2026, 1, 1]).unwrap(), "7 giờ");
        assert_eq!(group(&photo("x", [2026; 6], 0, [1, 1]), Sort::Name, [2026, 1, 1]), None);
    }

    #[test]
    fn reads_names_and_sizes() {
        assert_eq!(stamp("Photobooth_20261222_190126_045.png"), Some([2026, 12, 22, 19, 1, 26]));
        for bad in ["Photobooth_20261322_190126.png", "Photobooth_2026_19.png", "Photobooth_", "IMG_20261222_190126.jpg", "Photobooth_ảảảả_190126.png"] {
            assert_eq!(stamp(bad), None, "{bad}");
        }
        assert_eq!((size_text(1), size_text(850_000), size_text(4_404_019), size_text(3 << 30)), ("1 KB".into(), "831 KB".into(), "4,2 MB".into(), "3,0 GB".into()));
    }

    #[test]
    fn scans_folder_and_survives_broken_files() {
        let dir = std::env::temp_dir().join(format!("maybooth-library-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("con.png")).unwrap(); // thư mục trùng đuôi ảnh
        RgbaImage::from_pixel(300, 900, image::Rgba([200, 90, 80, 255])).save(dir.join("Photobooth_20261222_190126_045.png")).unwrap();
        std::fs::write(dir.join("hỏng.png"), b"khong phai anh").unwrap();
        std::fs::write(dir.join("ghi chú.txt"), b"x").unwrap();
        let mut v = scan(&dir);
        sort(&mut v, Sort::Pixels, true);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].size, v[0].when), ([300, 900], [2026, 12, 22, 19, 1, 26]));
        assert_eq!(v[1].size, [0, 0]);
        assert!(v[1].when[0] >= 2024);
        assert_eq!(open(&v[0].path, [240, 240]).unwrap().dimensions(), (80, 240));
        assert_eq!(open(&v[0].path, [4096, 4096]).unwrap().dimensions(), (300, 900));
        assert!(open(&v[1].path, [240, 240]).is_err());
        // Không bao giờ nhận đường dẫn tương đối, thư mục hay tệp không có.
        assert!(recycle(&["Cargo.toml".into(), dir.clone(), dir.join("mất.png")]).is_err());
        assert!(recycle(&[]).is_err());
        assert!(scan(&dir.join("không có")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
