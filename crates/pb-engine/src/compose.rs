//! Ghép ảnh vào khung: bố cục, theme (assets/frames), chân trang, sticker. Chạy trên CPU bằng tiny-skia/resvg.
use anyhow::{Context, Result};
use image::RgbaImage;
pub use resvg::tiny_skia::Pixmap;
use resvg::tiny_skia::*;
use resvg::usvg;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Layout {
    pub id: &'static str,
    pub name: &'static str,
    pub cols: u32,
    pub rows: u32,
    pub w: f32,
    pub h: f32,
    margin: f32,
}

pub const LAYOUTS: &[Layout] = &[
    Layout { id: "strip4", name: "1×4", cols: 1, rows: 4, w: 600.0, h: 1800.0, margin: 0.05 },
    Layout { id: "strip3", name: "1×3", cols: 1, rows: 3, w: 600.0, h: 1800.0, margin: 0.05 },
    Layout { id: "grid4", name: "2×2", cols: 2, rows: 2, w: 1200.0, h: 1800.0, margin: 0.04 },
    Layout { id: "grid6", name: "2×3", cols: 2, rows: 3, w: 1200.0, h: 1800.0, margin: 0.04 },
    Layout { id: "single", name: "Đơn", cols: 1, rows: 1, w: 1200.0, h: 1500.0, margin: 0.04 },
];

/// Độ phân giải xuất: gấp đôi thiết kế = in 4×6 inch ở 600 dpi.
pub const EXPORT_SCALE: f32 = 2.0;

pub fn layout(id: &str) -> &'static Layout {
    LAYOUTS.iter().find(|l| l.id == id).unwrap_or(&LAYOUTS[0])
}

impl Layout {
    pub fn shots(&self) -> usize {
        (self.cols * self.rows) as usize
    }
    pub fn aspect(&self) -> f32 {
        self.w / self.h
    }
    fn footer(&self) -> f32 {
        self.h * 0.10
    }
    /// Khung ô thứ i (đơn vị thiết kế): x, y, w, h.
    pub fn slot(&self, i: usize) -> [f32; 4] {
        let (c, r) = (self.cols as f32, self.rows as f32);
        let m = self.margin * self.w;
        let gap = m * 0.8;
        let w = (self.w - 2.0 * m - gap * (c - 1.0)) / c;
        let h = (self.h - m - self.footer() - gap * (r - 1.0)) / r;
        let (cx, cy) = ((i as u32 % self.cols) as f32, (i as u32 / self.cols) as f32);
        [m + cx * (w + gap), m + cy * (h + gap), w, h]
    }
    pub fn slot_aspect(&self) -> f32 {
        let s = self.slot(0);
        s[2] / s[3]
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Background {
    Solid { color: String },
    Gradient { from: String, to: String, #[serde(default)] angle: f32 },
    Tile { svg: String, size: f32, #[serde(default)] color: Option<String> },
    Cover { svg: String },
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Slot {
    radius: f32,
    border_width: f32,
    border_color: String,
    shadow: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
enum Layer {
    Under,
    #[default]
    Over,
}

#[derive(Deserialize, Clone, Debug)]
struct Decoration {
    svg: String,
    anchor: String,
    size: f32,
    #[serde(default)]
    dx: f32,
    #[serde(default)]
    dy: f32,
    #[serde(default)]
    rotation: f32,
    #[serde(default)]
    flip: bool,
    #[serde(default)]
    layer: Layer,
    #[serde(default)]
    slots: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
struct Footer {
    #[serde(default)]
    text: String,
    color: String,
    #[serde(default)]
    font: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Theme {
    pub id: String,
    pub name: String,
    #[serde(default)]
    name_en: String,
    pub category: String,
    background: Background,
    #[serde(default)]
    slot: Slot,
    #[serde(default)]
    decorations: Vec<Decoration>,
    footer: Footer,
    #[serde(skip)]
    dir: PathBuf,
}

#[derive(Deserialize, Clone, Debug)]
pub struct StickerDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    name_en: String,
    pub category: String,
    pub file: String,
}

impl Theme {
    pub fn label(&self) -> &str {
        crate::lang::pick(&self.name, &self.name_en)
    }
}
impl StickerDef {
    pub fn label(&self) -> &str {
        crate::lang::pick(&self.name, &self.name_en)
    }
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub sticker: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub rotation: f32,
}

pub struct ComposeInput<'a> {
    pub layout: &'a Layout,
    pub theme: &'a Theme,
    /// None = ô chưa chụp (vẽ nền xám nhạt).
    pub shots: &'a [Option<Arc<RgbaImage>>],
    pub caption: &'a str,
    pub date: Option<&'a str>,
    pub stickers: &'a [Placed],
    pub scale: f32,
}

pub struct Composer {
    root: PathBuf,
    opt: usvg::Options,
    fonts: usvg::FontdbResolver,
    pub themes: Vec<Theme>,
    pub stickers: Vec<StickerDef>,
    cache: std::sync::Mutex<std::collections::HashMap<PathBuf, Arc<usvg::Tree>>>,
}

fn hex(s: &str) -> Color {
    let s = s.trim_start_matches('#');
    let s = if s.len() == 3 { s.chars().flat_map(|c| [c, c]).collect() } else { s.to_owned() };
    let v = |i: usize| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    match (v(0), v(2), v(4)) {
        (Some(r), Some(g), Some(b)) => Color::from_rgba8(r, g, b, v(6).unwrap_or(255)),
        _ => Color::WHITE,
    }
}

fn paint(c: Color) -> Paint<'static> {
    Paint { shader: Shader::SolidColor(c), anti_alias: true, ..Default::default() }
}

fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path_> {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    if r < 0.1 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    let k = r * 0.5523;
    let (x1, y1) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x1 - r, y);
    p.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    p.line_to(x1, y1 - r);
    p.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    p.line_to(x + r, y1);
    p.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish()
}
use resvg::tiny_skia::Path as Path_;

fn esc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).map(|c| match c {
        '&' => "&amp;".into(),
        '<' => "&lt;".into(),
        '>' => "&gt;".into(),
        '"' => "&quot;".into(),
        c => c.to_string(),
    }).collect()
}

fn render(t: &usvg::Tree, width: u32) -> Option<Pixmap> {
    let k = width as f32 / t.size().width();
    let mut pm = Pixmap::new(width, ((t.size().height() * k).round() as u32).max(1))?;
    resvg::render(t, Transform::from_scale(k, k), &mut pm.as_mut());
    Some(pm)
}

impl Composer {
    pub fn load(assets: &Path) -> Result<Self> {
        // Chỉ nạp font của app (ánh xạ tệp, không chép vào RAM), không quét font hệ thống.
        let mut db = usvg::fontdb::Database::new();
        db.load_fonts_dir(assets.join("fonts"));
        let fonts = usvg::FontdbResolver::new(move || db);
        let opt = usvg::Options::default();
        let mut themes = Vec::new();
        let dirs = std::fs::read_dir(assets.join("frames")).context("thiếu thư mục assets/frames")?;
        for d in dirs.flatten() {
            let p = d.path().join("theme.json");
            let Ok(txt) = std::fs::read_to_string(&p) else { continue };
            // Một theme hỏng (người dùng tự thêm) không được làm sập app.
            match serde_json::from_str::<Theme>(&txt) {
                Ok(mut t) => {
                    t.dir = d.path();
                    themes.push(t);
                }
                Err(e) => eprintln!("bỏ qua {}: {e}", p.display()),
            }
        }
        anyhow::ensure!(!themes.is_empty(), "không có khung nào trong assets/frames");
        let order = ["basic", "tet", "noel", "trungthu", "halloween", "valentine", "birthday", "summer", "cute", "y2k"];
        let rank = |t: &Theme| {
            let first = match t.id.as_str() { "white" => 0, "black" => 1, _ => 2 };
            (order.iter().position(|c| *c == t.category).unwrap_or(99), first, t.id.clone())
        };
        themes.sort_by_key(rank);
        let stickers = serde_json::from_str(&std::fs::read_to_string(assets.join("stickers/index.json"))?).context("stickers/index.json")?;
        Ok(Self { root: assets.to_owned(), opt, fonts, themes, stickers, cache: Default::default() })
    }

    pub fn theme(&self, id: &str) -> &Theme {
        self.themes.iter().find(|t| t.id == id).unwrap_or(&self.themes[0])
    }

    fn res(&self) -> usvg::Resolvers<'_> {
        usvg::Resolvers { font: &self.fonts, ..Default::default() }
    }

    fn tree(&self, p: &Path) -> Option<Arc<usvg::Tree>> {
        if let Some(t) = self.cache.lock().unwrap().get(p) {
            return Some(t.clone());
        }
        let data = std::fs::read(p).ok()?;
        let t = Arc::new(usvg::Tree::from_data(&data, &self.opt, &self.res()).map_err(|e| eprintln!("{}: {e}", p.display())).ok()?);
        self.cache.lock().unwrap().insert(p.to_owned(), t.clone());
        Some(t)
    }

    /// Xoá SVG đã phân tích khỏi RAM (khi rời màn ghép ảnh).
    pub fn trim(&self) {
        self.cache.lock().unwrap().clear();
    }

    /// Vẽ SVG với tâm (cx, cy), bề rộng w, xoay độ.
    fn draw_svg(&self, pm: &mut Pixmap, p: &Path, cx: f32, cy: f32, w: f32, rot: f32, flip: bool) {
        let Some(t) = self.tree(p) else { return };
        let s = t.size();
        let k = w / s.width();
        let ts = Transform::from_translate(-s.width() / 2.0, -s.height() / 2.0)
            .post_scale(if flip { -k } else { k }, k)
            .post_rotate(rot)
            .post_translate(cx, cy);
        resvg::render(&t, ts, &mut pm.as_mut());
    }

    /// Raster một SVG trong assets (hoặc đường dẫn đầy đủ tới nơi khác); trả về RGBA nhân sẵn alpha.
    pub fn raster(&self, rel: impl AsRef<Path>, width: u32) -> Option<Pixmap> {
        render(&*self.tree(&self.root.join(rel))?, width)
    }
    /// Như `raster` nhưng từ nội dung SVG, không giữ lại trong RAM.
    pub fn raster_svg(&self, svg: &[u8], width: u32) -> Option<Pixmap> {
        render(&usvg::Tree::from_data(svg, &self.opt, &self.res()).ok()?, width)
    }

    pub fn sticker_pixmap(&self, id: &str, width: u32) -> Option<Pixmap> {
        let d = self.stickers.iter().find(|s| s.id == id)?;
        self.raster(&format!("stickers/{}", d.file), width)
    }

    pub fn compose(&self, c: &ComposeInput) -> Result<Pixmap> {
        let (l, t, s) = (c.layout, c.theme, c.scale);
        let (w, h) = (l.w * s, l.h * s);
        let mut pm = Pixmap::new(w.round() as u32, h.round() as u32).context("cỡ khung không hợp lệ")?;
        self.background(&mut pm, t, w, h);
        let rects: Vec<[f32; 4]> = (0..l.shots()).map(|i| l.slot(i).map(|v| v * s)).collect();
        self.decorate(&mut pm, t, Layer::Under, w, h, &rects);
        for (i, r) in rects.iter().enumerate() {
            let [x, y, rw, rh] = *r;
            let rad = t.slot.radius * l.w * s;
            if t.slot.shadow > 0.0 {
                let n = 8;
                for k in (1..=n).rev() {
                    let g = k as f32 * 0.0022 * l.w * s;
                    let a = t.slot.shadow * 0.55 / n as f32;
                    if let Some(p) = round_rect(x - g, y - g + g * 0.7, rw + 2.0 * g, rh + 2.0 * g, rad + g) {
                        pm.fill_path(&p, &paint(Color::from_rgba(0.0, 0.0, 0.0, a.min(1.0)).unwrap()), FillRule::Winding, Transform::identity(), None);
                    }
                }
            }
            let b = t.slot.border_width * l.w * s;
            if b > 0.0 {
                if let Some(p) = round_rect(x - b, y - b, rw + 2.0 * b, rh + 2.0 * b, rad + b) {
                    pm.fill_path(&p, &paint(hex(&t.slot.border_color)), FillRule::Winding, Transform::identity(), None);
                }
            }
            let Some(p) = round_rect(x, y, rw, rh, rad) else { continue };
            match c.shots.get(i).and_then(|s| s.as_ref()) {
                Some(img) => {
                    // Cắt giữa theo tỉ lệ ô.
                    let (iw, ih) = (img.width() as f32, img.height() as f32);
                    let k = (rw / iw).max(rh / ih);
                    // Thu nhỏ nhiều thì lọc trước để không răng cưa.
                    let small;
                    let (src, k) = if k < 0.6 {
                        small = image::imageops::resize(&**img, ((iw * k) as u32).max(1), ((ih * k) as u32).max(1), image::imageops::FilterType::Triangle);
                        (&small, (rw / small.width() as f32).max(rh / small.height() as f32))
                    } else {
                        (&**img, k)
                    };
                    let (iw, ih) = (src.width(), src.height());
                    let px = PixmapRef::from_bytes(src.as_raw(), iw, ih).context("ảnh chụp lỗi")?;
                    let ts = Transform::from_scale(k, k).post_translate(x + (rw - iw as f32 * k) / 2.0, y + (rh - ih as f32 * k) / 2.0);
                    let q = if (k - 1.0).abs() < 1e-3 { FilterQuality::Bilinear } else { FilterQuality::Bicubic };
                    let pt = Paint { shader: Pattern::new(px, SpreadMode::Pad, q, 1.0, ts), anti_alias: true, ..Default::default() };
                    pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                }
                None => pm.fill_path(&p, &paint(Color::from_rgba8(128, 128, 132, 70)), FillRule::Winding, Transform::identity(), None),
            }
        }
        self.decorate(&mut pm, t, Layer::Over, w, h, &rects);
        self.footer(&mut pm, c, w, h);
        for st in c.stickers {
            if let Some(d) = self.stickers.iter().find(|d| d.id == st.sticker) {
                self.draw_svg(&mut pm, &self.root.join("stickers").join(&d.file), st.x * w, st.y * h, st.size * w, st.rotation, false);
            }
        }
        Ok(pm)
    }

    fn background(&self, pm: &mut Pixmap, t: &Theme, w: f32, h: f32) {
        match &t.background {
            Background::Solid { color } => pm.fill(hex(color)),
            Background::Gradient { from, to, angle } => {
                // Góc kiểu CSS: 0 = lên trên, 90 = sang phải, 180 = xuống dưới.
                let a = angle.to_radians();
                let (dx, dy) = (a.sin(), -a.cos());
                let len = (w * dx.abs() + h * dy.abs()) / 2.0;
                let p = |s: f32| Point::from_xy(w / 2.0 + dx * len * s, h / 2.0 + dy * len * s);
                let stops = vec![GradientStop::new(0.0, hex(from)), GradientStop::new(1.0, hex(to))];
                match LinearGradient::new(p(-1.0), p(1.0), stops, SpreadMode::Pad, Transform::identity()) {
                    Some(shader) => pm.fill_rect(Rect::from_xywh(0.0, 0.0, w, h).unwrap(), &Paint { shader, ..Default::default() }, Transform::identity(), None),
                    None => pm.fill(hex(from)),
                }
            }
            Background::Tile { svg, size, color } => {
                pm.fill(color.as_deref().map(hex).unwrap_or(Color::WHITE));
                let Some(tr) = self.tree(&t.dir.join(svg)) else { return };
                let tw = (size.clamp(0.01, 1.0) * w).round().max(2.0);
                let k = tw / tr.size().width();
                let th = (tr.size().height() * k).round().max(2.0);
                let Some(mut tile) = Pixmap::new(tw as u32, th as u32) else { return };
                resvg::render(&tr, Transform::from_scale(k, th / tr.size().height()), &mut tile.as_mut());
                let shader = Pattern::new(tile.as_ref(), SpreadMode::Repeat, FilterQuality::Nearest, 1.0, Transform::identity());
                pm.fill_rect(Rect::from_xywh(0.0, 0.0, w, h).unwrap(), &Paint { shader, ..Default::default() }, Transform::identity(), None);
            }
            Background::Cover { svg } => {
                pm.fill(Color::WHITE);
                if let Some(tr) = self.tree(&t.dir.join(svg)) {
                    let (sw, sh) = (tr.size().width(), tr.size().height());
                    let k = (w / sw).max(h / sh);
                    resvg::render(&tr, Transform::from_scale(k, k).post_translate((w - sw * k) / 2.0, (h - sh * k) / 2.0), &mut pm.as_mut());
                }
            }
        }
    }

    fn decorate(&self, pm: &mut Pixmap, t: &Theme, layer: Layer, w: f32, h: f32, rects: &[[f32; 4]]) {
        for d in t.decorations.iter().filter(|d| d.layer == layer) {
            let Some((scope, pos)) = d.anchor.split_once('-') else { continue };
            let Some((v, hz)) = pos.split_once('-') else { continue };
            let f = |s: &str| match s { "top" | "left" => 0.0, "center" => 0.5, _ => 1.0 };
            let (fx, fy) = (f(hz), f(v));
            let all = [[0.0, 0.0, w, h]];
            let boxes: &[[f32; 4]] = if scope == "slot" { rects } else { &all };
            for (i, b) in boxes.iter().enumerate() {
                let keep = scope != "slot" || match d.slots.as_deref().unwrap_or("all") {
                    "first" => i == 0,
                    "last" => i + 1 == boxes.len(),
                    "odd" => i % 2 == 0,
                    "even" => i % 2 == 1,
                    _ => true,
                };
                if keep {
                    let (cx, cy) = (b[0] + b[2] * (fx + d.dx), b[1] + b[3] * fy + b[2] * d.dy);
                    self.draw_svg(pm, &t.dir.join(&d.svg), cx, cy, d.size * b[2], d.rotation, d.flip);
                }
            }
        }
    }

    fn footer(&self, pm: &mut Pixmap, c: &ComposeInput, w: f32, h: f32) {
        let l = c.layout;
        let text = if c.caption.trim().is_empty() { c.theme.footer.text.trim() } else { c.caption.trim() };
        let fh = l.footer() * c.scale;
        let family = match c.theme.footer.font.as_str() {
            "display" => "Yeseva One",
            "script" => "Pacifico",
            _ => "Be Vietnam Pro",
        };
        let color = hex(&c.theme.footer.color).to_color_u8();
        let color = format!("#{:02x}{:02x}{:02x}", color.red(), color.green(), color.blue());
        let mut line = |txt: &str, family: &str, weight: u32, size: f32, cy: f32, op: f32, sp: f32| {
            if txt.is_empty() {
                return;
            }
            let svg = |size: f32| format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><text x="{}" y="{}" text-anchor="middle" font-family="{family}" font-weight="{weight}" font-size="{size}" letter-spacing="{}" fill="{color}" fill-opacity="{op}">{}</text></svg>"#,
                w / 2.0, cy + size * 0.35, size * sp, esc(txt));
            let Ok(mut t) = usvg::Tree::from_str(&svg(size), &self.opt, &self.res()) else { return };
            let bw = t.root().abs_bounding_box().map_or(0.0, |b| b.width());
            // Chừa hai góc dưới cho hoạ tiết của khung.
            let max = w * 0.70;
            if bw > max {
                match usvg::Tree::from_str(&svg(size * max / bw), &self.opt, &self.res()) {
                    Ok(n) => t = n,
                    Err(_) => return,
                }
            }
            resvg::render(&t, Transform::identity(), &mut pm.as_mut());
        };
        let top = h - fh;
        let unit = fh.min(w * 0.30);
        match c.date {
            Some(d) if !text.is_empty() => {
                line(text, family, 600, unit * 0.27, top + fh * 0.42, 1.0, 0.0);
                line(d, "Be Vietnam Pro", 500, unit * 0.115, top + fh * 0.72, 0.85, 0.14);
            }
            Some(d) => line(d, "Be Vietnam Pro", 500, unit * 0.15, top + fh * 0.5, 0.9, 0.14),
            None => line(text, family, 600, unit * 0.30, top + fh * 0.5, 1.0, 0.0),
        }
    }
}

/// Ghi PNG không mất chất lượng, nén nhanh.
pub fn save_png(pm: &Pixmap, path: &Path) -> Result<()> {
    save_rgb(&opaque_rgb(pm), path, None)
}
/// `jpg` = Some(chất lượng 1..100) để ghi JPG, None = PNG. Ghi hỏng giữa chừng thì xoá phần dở dang.
pub fn save_rgb(img: &image::RgbImage, path: &Path, jpg: Option<u8>) -> Result<()> {
    let write = || -> Result<()> {
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        let (px, w, h, kind) = (img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8);
        match jpg {
            Some(q) => image::ImageEncoder::write_image(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q.clamp(1, 100)), px, w, h, kind)?,
            None => {
                use image::codecs::png::{CompressionType, FilterType, PngEncoder};
                image::ImageEncoder::write_image(PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive), px, w, h, kind)?
            }
        }
        Ok(std::io::Write::flush(&mut out)?)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}

pub fn opaque_rgb(pm: &Pixmap) -> image::RgbImage {
    let px = pm.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    image::RgbImage::from_raw(pm.width(), pm.height(), px).unwrap()
}

/// Cắt giữa theo tỉ lệ rồi thu về đúng cỡ ô khi xuất, để không giữ ảnh thừa trong RAM.
pub fn fit_shot(img: RgbaImage, l: &Layout) -> RgbaImage {
    let s = l.slot(0);
    let a = s[2] / s[3];
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (cw, ch) = if w / h > a { (h * a, h) } else { (w, w / a) };
    let crop = image::imageops::crop_imm(&img, ((w - cw) / 2.0) as u32, ((h - ch) / 2.0) as u32, cw as u32, ch as u32).to_image();
    let tw = (s[2] * EXPORT_SCALE).round();
    if (cw as f32) > tw * 1.15 {
        image::imageops::resize(&crop, tw as u32, (tw / a).round() as u32, image::imageops::FilterType::CatmullRom)
    } else {
        crop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    #[test]
    fn slots_inside_canvas() {
        for l in LAYOUTS {
            for i in 0..l.shots() {
                let [x, y, w, h] = l.slot(i);
                assert!(x > 0.0 && y > 0.0 && w > 50.0 && h > 50.0 && x + w < l.w && y + h <= l.h - l.footer() + 0.5, "{} {i}", l.id);
            }
        }
    }

    /// Mọi tài nguyên phải đọc được bằng chính bộ render của app.
    #[test]
    fn all_assets_render() {
        let c = Composer::load(&assets()).unwrap();
        for t in &c.themes {
            for d in &t.decorations {
                assert!(c.tree(&t.dir.join(&d.svg)).is_some(), "{}/{}", t.id, d.svg);
                assert!(d.anchor.starts_with("canvas-") || d.anchor.starts_with("slot-"), "{}: {}", t.id, d.anchor);
            }
            let l = layout("grid4");
            let pm = c.compose(&ComposeInput { layout: l, theme: t, shots: &[], caption: "", date: Some("22.12.2026"), stickers: &[], scale: 0.1 }).unwrap();
            assert!(pm.data().chunks_exact(4).all(|p| p[3] == 255), "{} có nền trong suốt", t.id);
        }
        for s in &c.stickers {
            let pm = c.sticker_pixmap(&s.id, 64).unwrap_or_else(|| panic!("sticker {}", s.id));
            assert!(pm.data().chunks_exact(4).any(|p| p[3] > 200), "sticker {} rỗng", s.id);
        }
    }

    #[test]
    fn hostile_caption_is_escaped() {
        let c = Composer::load(&assets()).unwrap();
        let i = ComposeInput { layout: layout("single"), theme: c.theme("white"), shots: &[], caption: "</text><b>&\" Tết ♥", date: None, stickers: &[], scale: 0.2 };
        c.compose(&i).unwrap();
    }
}
