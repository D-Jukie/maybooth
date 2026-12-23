//! cargo run --release -p pb-engine --example library -- <thư mục gốc> [<tệp ra> [khoá công khai]]
//! Không có <tệp ra> thì chỉ kiểm tra: ai cũng chạy được, không cần khoá ký (dùng cho pull request).
//! Kiểm tra mọi hiệu ứng trong `library/` rồi ghi danh sách CHƯA KÝ ra <tệp ra>. `scripts\library.ps1` gọi và ký.
//! Không có gì đổi so với library.json hiện tại thì không ghi tệp.
use anyhow::{Context, Result, ensure};
use pb_engine::compose::Composer;
use pb_engine::effects::{self, Effect, Item, Kind};
use pb_engine::{engine, filters, pose, update};
use std::path::Path;

fn check(i: &Item, dir: &Path, c: &Composer) -> Result<()> {
    match i.build(dir)? {
        Effect::Filter(l) => l.check().map_err(anyhow::Error::msg)?,
        Effect::Ar(d) => {
            if d.load_model()?.is_some() {
                ensure!(i.files.iter().any(|f| f.name == "thumb.webp"), "AR 3D cần thumb.webp");
            }
        }
        Effect::Pose(p) => ensure!(!p.tip.is_empty() && !p.tip_en.is_empty(), "thiếu tip hoặc tip_en"),
    }
    for f in &i.files {
        let p = dir.join(&f.name);
        if f.name.ends_with(".svg") {
            ensure!(f.size < 60 << 10, "{}: quá 60 KB", f.name);
            let text = std::fs::read_to_string(&p)?;
            ensure!(!["<text", "<image", "<script", "<foreignObject", "<filter"].iter().any(|t| text.contains(t)), "{}: có thẻ không cho phép", f.name);
            let pm = c.raster(&p, 128).with_context(|| format!("{}: không vẽ được", f.name))?;
            ensure!(pm.data().iter().skip(3).step_by(4).any(|a| *a > 100), "{}: hình trống", f.name);
        } else if f.name.ends_with(".webp") {
            ensure!(f.size < 60 << 10, "{}: quá 60 KB", f.name);
            let m = image::open(&p)?.to_rgba8();
            ensure!(m.width() == m.height() && m.width() >= 256 && m.get_pixel(0, 0).0[3] == 0, "{}: cần ảnh vuông từ 256 px, nền trong suốt", f.name);
        } else {
            ensure!(f.name.ends_with(".glb"), "{}: loại tệp không dùng tới", f.name);
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    ensure!((1..=3).contains(&a.len()), "library <thư mục gốc> [<tệp ra> [khoá công khai]]");
    // Đường dẫn tương đối thì Composer hiểu là nằm trong assets/.
    let root = &std::path::absolute(&a[0])?;
    let lib = root.join("library");
    let c = Composer::load(&root.join("assets"))?;
    let old = match std::fs::read(lib.join("library.json")) {
        Ok(b) => effects::open(&b, a.get(2).map_or(update::KEY, String::as_str)).context("library.json hiện tại")?,
        Err(_) => Default::default(),
    };
    let taken: Vec<String> = filters::LOOKS.iter().map(|l| format!("filters/{}", l.id))
        .chain(engine::load_ar(&root.join("assets")).iter().map(|d| format!("ar/{}", d.id)))
        .chain(pose::load(&root.join("assets")).iter().map(|p| format!("poses/{}", p.id)))
        .collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let (mut items, mut bad) = (Vec::new(), 0);
    for kind in Kind::ALL {
        let mut dirs: Vec<_> = std::fs::read_dir(lib.join(kind.dir())).into_iter().flatten().flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let name = format!("{}/{}", kind.dir(), dir.file_name().unwrap_or_default().to_string_lossy());
            let made = effects::author(&dir, kind).and_then(|i| {
                ensure!(!taken.contains(&i.key()), "trùng với hiệu ứng có sẵn trong app");
                check(&i, &dir, &c)?;
                Ok(i)
            });
            match made {
                Ok(mut i) => {
                    let was = old.items.iter().find(|o| o.kind == i.kind && o.id == i.id);
                    i.added = was.map_or(now, |o| o.added);
                    let by = if i.by().is_empty() { String::new() } else { format!("  bởi {}", i.by()) };
                    println!("{} {name}  {} KB{by}", match was { None => "MỚI ", Some(o) if o.hash != i.hash => "SỬA ", _ => "    " }, i.size().div_ceil(1024));
                    items.push(i);
                }
                Err(e) => {
                    bad += 1;
                    println!("LỖI  {name}: {e:#}");
                }
            }
        }
    }
    ensure!(bad == 0, "{bad} hiệu ứng bị lỗi, chưa ghi danh sách");
    for o in old.items.iter().filter(|o| !items.iter().any(|i| i.kind == o.kind && i.id == o.id)) {
        println!("BỎ   {}", o.key());
    }
    let same = old.items.len() == items.len() && items.iter().all(|i| old.items.contains(i));
    if same && !items.is_empty() {
        println!("Không có gì thay đổi.");
        return Ok(());
    }
    let Some(out) = a.get(1) else {
        println!("Đạt. Các thay đổi trên chưa được ký nên app chưa thấy: người giữ khoá chạy scripts\\library.ps1.");
        return Ok(());
    };
    let data = serde_json::json!({"kind": "library", "rev": now.max(old.rev + 1), "items": items}).to_string();
    std::fs::write(out, data)?;
    println!("{} hiệu ứng", items.len());
    Ok(())
}
