//! Thư viện hiệu ứng: bộ lọc, phụ kiện AR và dáng tải thêm từ GitHub, không cần cài lại app.
//!
//! Danh sách `library/library.json` trong kho mã có dạng `{"data": "<chuỗi JSON>", "sig": "<hex>"}`, ký cùng khoá với
//! tệp phiên bản (xem `update`). `data` chứa sẵn thông số của mọi hiệu ứng và mã SHA-256 của từng tệp hình, nên chỉ cần
//! chữ ký đúng là mọi thứ tải về sau đó đều kiểm được. Tệp hình nằm ở `library/<loại>/<id>/<tệp>`.
//! `scripts\library.ps1` tạo và ký danh sách. Đồ đã tải nằm ở `<thư mục máy>/<loại>/<id>.<mã nội dung>/`.
use crate::engine::ArDef;
use crate::filters::{self, Look};
use crate::pose::Pose;
use crate::update::{self, Sha, Signed};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const URL: &str = "https://raw.githubusercontent.com/D-Jukie/maybooth/main/library/library.json";
/// Mức hỗ trợ của bản app này. Hiệu ứng có `needs` cao hơn thì hiện nhưng không tải được.
pub const LEVEL: u32 = 1;
const MAX_LIST: u64 = 4 << 20;
pub const MAX_FILE: u64 = 2 << 20;
const MAX_FILES: usize = 12;
const NONE: &str = "Thư viện chưa có gì";
const BAD: &str = "Danh sách hiệu ứng không đọc được";
/// GitHub cập nhật từng tệp cách nhau vài phút sau mỗi lần push.
const SKEW: &str = "Hiệu ứng này vừa được sửa trên thư viện. Hãy thử lại sau vài phút.";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Filters,
    Ar,
    Poses,
}
impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Filters, Kind::Ar, Kind::Poses];
    /// Tên thư mục.
    pub fn dir(self) -> &'static str {
        ["filters", "ar", "poses"][self as usize]
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub id: String,
    /// 12 ký tự đầu của SHA-256 trên toàn bộ nội dung: khác nhau là có bản sửa.
    pub hash: String,
    /// Lúc đưa vào thư viện lần đầu (giây từ 1970), để xếp mới nhất trước.
    pub added: u64,
    #[serde(default = "one")]
    pub needs: u32,
    /// Nội dung item.json của tác giả.
    pub spec: Value,
    #[serde(default)]
    pub files: Vec<Asset>,
}
fn one() -> u32 {
    1
}

#[derive(Clone, Default, Debug)]
pub struct Catalog {
    /// Lúc ký (giây từ 1970): danh sách cũ hơn cái đang có thì bỏ qua.
    pub rev: u64,
    pub items: Vec<Item>,
}

/// Hiệu ứng đã dựng xong, sẵn sàng dùng.
pub enum Effect {
    Filter(&'static Look),
    Ar(Box<ArDef>),
    Pose(Box<Pose>),
}

fn safe(s: &str, dot: bool) -> bool {
    (1..=48).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || dot && b == b'.') && !s.starts_with(['.', '-']) && !s.contains("..")
}

/// Kiểm chữ ký rồi đọc danh sách. Loại hiệu ứng mà bản app này chưa biết thì bỏ qua.
pub fn open(bytes: &[u8], key: &str) -> Result<Catalog> {
    #[derive(Deserialize)]
    struct List {
        kind: String,
        rev: u64,
        items: Vec<Value>,
    }
    let s: Signed = serde_json::from_slice(bytes).map_err(|_| anyhow!(BAD))?;
    ensure!(update::verify(s.data.as_bytes(), &s.sig, key), "Danh sách hiệu ứng sai chữ ký nên đã bị từ chối");
    let l: List = serde_json::from_str(&s.data).map_err(|_| anyhow!(BAD))?;
    // Cùng khoá với tệp phiên bản: không để tệp này đóng giả tệp kia.
    ensure!(l.kind == "library", BAD);
    let mut items: Vec<Item> = l.items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).filter(Item::sound).collect();
    items.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.id.cmp(&b.id)));
    Ok(Catalog { rev: l.rev, items })
}

impl Item {
    fn sound(&self) -> bool {
        safe(&self.id, false) && safe(&self.hash, false) && self.files.len() <= MAX_FILES
            && self.files.iter().all(|f| safe(&f.name, true) && f.name != "item.json" && f.size > 0 && f.size <= MAX_FILE && update::unhex(&f.sha256).is_some_and(|h| h.len() == 32))
    }
    fn text(&self, key: &str) -> &str {
        self.spec.get(key).and_then(Value::as_str).unwrap_or_default()
    }
    pub fn label(&self) -> &str {
        crate::lang::pick(self.text("name"), self.text("name_en"))
    }
    /// Tên người đóng góp ghi trong item.json ("author"); rỗng = không ghi.
    pub fn by(&self) -> &str {
        self.text("author")
    }
    /// "ar/mu-noi": duy nhất trong cả thư viện.
    pub fn key(&self) -> String {
        format!("{}/{}", self.kind.dir(), self.id)
    }
    pub fn supported(&self) -> bool {
        self.needs <= LEVEL
    }
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
    pub fn solid(&self) -> bool {
        self.spec.get("model").is_some_and(Value::is_string)
    }
    pub fn people(&self) -> u64 {
        self.spec.get("people").and_then(Value::as_u64).unwrap_or(1)
    }
    /// Hình xem trước; bộ lọc không có (app tự vẽ).
    pub fn thumb(&self) -> Option<&Asset> {
        let find = |n: &str| self.files.iter().find(|f| f.name == n);
        let part = || self.spec.get("parts")?.get(0)?.get("svg")?.as_str().and_then(find);
        find("thumb.webp").or_else(|| find("thumb.svg")).or_else(part)
    }
    /// Thư mục của đúng phiên bản này trên máy.
    pub fn home(&self, root: &Path) -> PathBuf {
        root.join(self.kind.dir()).join(format!("{}.{}", self.id, self.hash))
    }
    /// Đọc thông số và nối với các tệp trong `dir`.
    pub fn build(&self, dir: &Path) -> Result<Effect> {
        let need = |n: &str| -> Result<()> {
            ensure!(self.files.iter().any(|f| f.name == n), "thiếu tệp {n}");
            Ok(())
        };
        Ok(match self.kind {
            Kind::Filters => Effect::Filter(filters::parse(&self.id, self.text("name"), self.text("name_en"), &self.spec)?),
            Kind::Ar => {
                let d = ArDef::from_spec(&self.id, &self.spec, dir)?;
                d.files().try_for_each(need)?;
                Effect::Ar(Box::new(d))
            }
            Kind::Poses => {
                let mut v = self.spec.clone();
                v.as_object_mut().context(BAD)?.insert("id".into(), self.id.clone().into());
                let p = Pose { dir: Some(dir.to_owned()), ..serde_json::from_value(v)? };
                ensure!(p.valid(), "số người hoặc vị trí đầu không hợp lệ");
                need("guide.svg")?;
                need("thumb.svg")?;
                Effect::Pose(Box::new(p))
            }
        })
    }
}

/// Nơi lấy thư viện. `local`: nhận thêm http://127.0.0.1 (chỉ khi kiểm thử).
#[derive(Clone)]
pub struct Source {
    pub url: String,
    pub key: String,
    pub local: bool,
}

impl Source {
    /// Lấy danh sách mới: (bản gốc để cất lại, danh sách).
    pub fn catalog(&self) -> Result<(Vec<u8>, Catalog)> {
        let mut v = Vec::new();
        // Đổi địa chỉ mỗi phút để không nhận bản cũ còn trong bộ đệm của GitHub.
        let minute = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 60);
        update::fetch(&format!("{}?{minute}", self.url), self.local, MAX_LIST, NONE, &mut |b| {
            v.extend_from_slice(b);
            Ok(true)
        })?;
        let c = open(&v, &self.key)?;
        Ok((v, c))
    }

    /// Tải một tệp của hiệu ứng và kiểm mã. Nội dung khác danh sách đã ký thì báo lỗi, không trả về gì.
    fn asset(&self, i: &Item, f: &Asset) -> Result<Vec<u8>> {
        let base = self.url.rsplit_once('/').context(BAD)?.0;
        let mut v = Vec::with_capacity(f.size as usize);
        let got = update::fetch(&format!("{base}/{}/{}/{}?{}", i.kind.dir(), i.id, f.name, &f.sha256[..12]), self.local, f.size, SKEW, &mut |b| {
            v.extend_from_slice(b);
            Ok(true)
        });
        // Dài hơn đã ký: `fetch` tự dừng. Đó cũng là dấu hiệu tệp trên mạng đã đổi.
        if let Err(e) = got {
            if v.is_empty() { return Err(e) } else { bail!(SKEW) }
        }
        ensure!(matches(&v, f)?, SKEW);
        Ok(v)
    }

    /// Hình xem trước, cất ở `<root>/.cache` để lần sau không phải tải.
    pub fn thumb(&self, i: &Item, root: &Path) -> Result<Vec<u8>> {
        let f = i.thumb().context(BAD)?;
        for p in [i.home(root).join(&f.name), cached(root, f)] {
            if let Some(b) = std::fs::read(p).ok().filter(|b| matches(b, f).unwrap_or(false)) {
                return Ok(b);
            }
        }
        let b = self.asset(i, f)?;
        let p = cached(root, f);
        let _ = std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(p, &b));
        Ok(b)
    }

    /// Tải đủ tệp, dựng thử rồi mới đặt vào chỗ: dở dang hoặc hỏng thì không để lại gì.
    pub fn install(&self, i: &Item, root: &Path) -> Result<()> {
        const DISK: &str = "Không ghi được tệp tải về";
        ensure!(i.supported(), "Hiệu ứng này cần bản app mới hơn");
        let home = i.home(root);
        let part = home.with_file_name(format!("{}.part", i.id));
        let _ = std::fs::remove_dir_all(&part);
        std::fs::create_dir_all(&part).context(DISK)?;
        let done = (|| {
            for f in &i.files {
                let b = std::fs::read(cached(root, f)).ok().filter(|b| matches(b, f).unwrap_or(false)).map_or_else(|| self.asset(i, f), Ok)?;
                std::fs::write(part.join(&f.name), b).context(DISK)?;
            }
            // item.json ghi sau cùng: có nó mới là đã tải đủ.
            std::fs::write(part.join("item.json"), serde_json::to_vec(i)?).context(DISK)?;
            if let Effect::Ar(d) = i.build(&part).context("Hiệu ứng này bị lỗi")? {
                d.load_model().context("Hiệu ứng này bị lỗi")?;
            }
            let _ = std::fs::remove_dir_all(&home);
            std::fs::rename(&part, &home).context(DISK)
        })();
        if done.is_err() {
            let _ = std::fs::remove_dir_all(&part);
            return done;
        }
        others(root, i.kind, &i.id).filter(|p| *p != home).for_each(|p| drop(std::fs::remove_dir_all(p)));
        Ok(())
    }
}

fn cached(root: &Path, f: &Asset) -> PathBuf {
    root.join(".cache").join(&f.sha256[..32])
}
fn matches(b: &[u8], f: &Asset) -> Result<bool> {
    Ok(b.len() as u64 == f.size && sha256(b)? == f.sha256)
}
pub fn sha256(b: &[u8]) -> Result<String> {
    let mut s = Sha::new()?;
    s.add(b)?;
    s.finish()
}
/// Mọi thư mục của một hiệu ứng trên máy (các phiên bản).
fn others(root: &Path, kind: Kind, id: &str) -> impl Iterator<Item = PathBuf> {
    let head = format!("{id}.");
    std::fs::read_dir(root.join(kind.dir())).into_iter().flatten().flatten().filter(move |e| e.file_name().to_string_lossy().starts_with(&head)).map(|e| e.path())
}
pub fn remove(root: &Path, kind: Kind, id: &str) {
    if safe(id, false) {
        others(root, kind, id).for_each(|p| drop(std::fs::remove_dir_all(p)));
    }
}

/// Hiệu ứng đã tải, mới nhất trước. Thư mục hỏng hoặc tải dở thì bỏ qua.
pub fn installed(root: &Path) -> Vec<(Item, Effect)> {
    let mut v: Vec<(Item, Effect)> = Vec::new();
    for kind in Kind::ALL {
        for e in std::fs::read_dir(root.join(kind.dir())).into_iter().flatten().flatten() {
            let dir = e.path();
            let Some(i) = std::fs::read(dir.join("item.json")).ok().and_then(|b| serde_json::from_slice::<Item>(&b).ok()) else { continue };
            if i.kind != kind || !i.sound() || i.home(root) != dir || !i.files.iter().all(|f| dir.join(&f.name).is_file()) || v.iter().any(|o| o.0.kind == kind && o.0.id == i.id) {
                continue;
            }
            match i.build(&dir) {
                Ok(x) => v.push((i, x)),
                Err(e) => eprintln!("bỏ qua {}: {e:#}", dir.display()),
            }
        }
    }
    v.sort_by(|a, b| b.0.added.cmp(&a.0.added).then_with(|| a.0.id.cmp(&b.0.id)));
    v
}

/// Danh sách của lần kiểm tra trước, để xem được cả khi mất mạng.
pub fn saved(root: &Path, key: &str) -> Option<Catalog> {
    open(&std::fs::read(root.join("library.json")).ok()?, key).ok()
}
/// Cất danh sách mới và dọn hình xem trước không còn dùng.
pub fn save(root: &Path, bytes: &[u8], c: &Catalog) -> Result<()> {
    std::fs::create_dir_all(root)?;
    let tmp = root.join("library.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, root.join("library.json"))?;
    for e in std::fs::read_dir(root.join(".cache")).into_iter().flatten().flatten() {
        if !c.items.iter().filter_map(Item::thumb).any(|f| cached(root, f) == e.path()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    Ok(())
}

/// Đọc thư mục tác giả `library/<loại>/<id>` thành một mục (chưa có `added`), kiểm tra chặt hơn lúc app tải về.
pub fn author(dir: &Path, kind: Kind) -> Result<Item> {
    let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    ensure!(safe(&id, false), "tên thư mục chỉ gồm chữ thường, số và gạch ngang");
    let spec: Value = serde_json::from_slice(&std::fs::read(dir.join("item.json")).context("thiếu item.json")?).context("item.json sai cú pháp")?;
    let needs = spec.get("needs").and_then(Value::as_u64).unwrap_or(1) as u32;
    let mut files = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name != "item.json" {
            ensure!(safe(&name, true) && e.path().is_file(), "tên tệp không hợp lệ: {name}");
            let b = std::fs::read(e.path())?;
            ensure!(!b.is_empty() && b.len() as u64 <= MAX_FILE, "{name}: rỗng hoặc quá 2 MB");
            files.push(Asset { name, size: b.len() as u64, sha256: sha256(&b)? });
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let all = serde_json::to_vec(&(&spec, &files))?;
    let i = Item { kind, id, hash: sha256(&all)?[..12].into(), added: 0, needs, spec, files };
    ensure!(i.files.len() <= MAX_FILES, "quá nhiều tệp");
    for k in ["name", "name_en"] {
        ensure!((1..=24).contains(&i.text(k).chars().count()), "{k}: cần từ 1 đến 24 ký tự");
    }
    if let Some(a) = i.spec.get("author") {
        // Chỉ chữ thường gặp: không để ký tự ẩn hay đổi chiều chữ làm giả tên người khác.
        let ok = |s: &str| (1..=24).contains(&s.chars().count()) && s.trim() == s && s.chars().all(|c| c.is_alphanumeric() || " .-_@'".contains(c));
        ensure!(a.as_str().is_some_and(ok), "author: cần từ 1 đến 24 ký tự, chỉ gồm chữ, số, dấu cách và . - _ @ '");
    }
    Ok(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::tests::{keys, sha, signed};
    use serde_json::json;

    const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#f00"/></svg>"##;

    fn item(kind: &str, id: &str, hash: &str, spec: Value, files: &[(&str, &[u8])]) -> Value {
        json!({"kind": kind, "id": id, "hash": hash, "added": 5, "spec": spec, "files": files.iter().map(|f| json!({"name": f.0, "size": f.1.len(), "sha256": sha(f.1)})).collect::<Vec<_>>()})
    }
    fn list(rev: u64, items: &[Value]) -> String {
        json!({"kind": "library", "rev": rev, "items": items}).to_string()
    }
    fn pose(files: &[(&str, &[u8])], hash: &str) -> Value {
        item("poses", "vay-tay", hash, json!({"name": "Vẫy tay", "name_en": "Wave", "people": 1, "framing": "close", "tip": "", "heads": [[0.5, 0.4, 0.3, 0]]}), files)
    }
    /// Máy chủ trả tệp theo đường dẫn (bỏ phần sau dấu hỏi), 404 nếu không có.
    fn server(files: Vec<(String, Vec<u8>)>) -> String {
        use std::io::{BufRead, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut lines = std::io::BufReader::new(s.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let path = first.split([' ', '?']).nth(1).unwrap();
                let _ = match files.iter().find(|f| f.0 == path) {
                    Some(f) => s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", f.1.len()).as_bytes()).and_then(|_| s.write_all(&f.1)),
                    None => s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            }
        });
        at
    }

    #[test]
    fn danh_sách_phải_đúng_chữ_ký_và_đúng_loại() {
        let ((key, sign), (other, _)) = (keys(), keys());
        let good = item("filters", "kem", "aa", json!({"name": "Kem", "name_en": "Cream", "cat": "korea"}), &[]);
        let d = list(7, &[
            good.clone(),
            item("khung", "sau-nay", "aa", json!({}), &[]), // loại chưa biết: bỏ qua, không hỏng cả danh sách
            item("ar", "../xau", "aa", json!({}), &[]),
            item("ar", "xau", "a/b", json!({}), &[]),
            item("ar", "xau", "aa", json!({}), &[("..\\x.svg", SVG)]),
            item("ar", "xau", "aa", json!({}), &[("item.json", SVG)]),
        ]);
        let c = open(&signed(&d, &sign(&d)), &key).unwrap();
        assert_eq!((c.rev, c.items.len(), c.items[0].key().as_str()), (7, 1, "filters/kem"));
        assert!(open(&signed(&d, &sign(&d)), &other).is_err());
        assert!(open(&signed(&d.replace("Kem", "Kém"), &sign(&d)), &key).is_err());
        // Tệp phiên bản ký cùng khoá không dùng làm danh sách được, và ngược lại.
        let v = json!({"kind": "app", "rev": 1, "items": []}).to_string();
        assert!(open(&signed(&v, &sign(&v)), &key).is_err());
        assert!(update::open(&signed(&d, &sign(&d)), &key).is_err());
    }

    #[test]
    fn tải_cập_nhật_và_xoá() {
        let root = std::env::temp_dir().join(format!("pb-effects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (key, sign) = keys();
        let (a, b): (&[u8], &[u8]) = (SVG, b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>");
        let d = list(1, &[
            pose(&[("guide.svg", a), ("thumb.svg", b)], "v1"),
            item("ar", "tai", "v1", json!({"name": "Tai", "name_en": "Ears", "parts": [{"svg": "tai.svg", "anchor": "head-top", "width": 1.2}]}), &[("tai.svg", a)]),
            item("ar", "hong", "v1", json!({"name": "Hỏng", "name_en": "Bad", "model": "model.glb", "fit": "hat"}), &[("model.glb", b"khong phai glb")]),
            item("ar", "thieu", "v1", json!({"name": "Thiếu", "name_en": "Lost", "parts": [{"svg": "x.svg", "anchor": "nose", "width": 1.0}]}), &[("tai.svg", a)]),
            item("ar", "trao", "v1", json!({"name": "Tráo", "name_en": "Fake", "parts": [{"svg": "tai.svg", "anchor": "nose", "width": 1.0}]}), &[("tai.svg", a)]),
        ]);
        let bytes = signed(&d, &sign(&d));
        let f = |p: &str, b: &[u8]| (format!("/library/{p}"), b.to_vec());
        let at = server(vec![
            f("library.json", &bytes), f("poses/vay-tay/guide.svg", a), f("poses/vay-tay/thumb.svg", b), f("ar/tai/tai.svg", a),
            f("ar/hong/model.glb", b"khong phai glb"), f("ar/thieu/tai.svg", a), f("ar/trao/tai.svg", b),
        ]);
        let src = Source { url: format!("{at}/library/library.json"), key: key.clone(), local: true };
        let (raw, c) = src.catalog().unwrap();
        assert_eq!((raw == bytes, c.items.len()), (true, 5));
        save(&root, &raw, &c).unwrap();
        assert_eq!(saved(&root, &key).unwrap().items, c.items);
        let get = |id: &str| c.items.iter().find(|i| i.id == id).unwrap();
        assert_eq!(src.thumb(get("vay-tay"), &root).unwrap(), b);
        assert!(cached(&root, get("vay-tay").thumb().unwrap()).is_file());
        for id in ["vay-tay", "tai"] {
            src.install(get(id), &root).unwrap();
        }
        // Hỏng, thiếu tệp, bị tráo: báo lỗi và không để lại gì.
        for id in ["hong", "thieu", "trao"] {
            assert!(src.install(get(id), &root).is_err(), "{id}");
        }
        assert_eq!(src.install(get("trao"), &root).unwrap_err().to_string(), SKEW);
        assert_eq!(std::fs::read_dir(root.join("ar")).unwrap().count(), 1);
        let have = |root: &Path| { let mut v: Vec<String> = installed(root).iter().map(|x| format!("{}.{}", x.0.key(), x.0.hash)).collect(); v.sort(); v };
        assert_eq!(have(&root), ["ar/tai.v1", "poses/vay-tay.v1"]);
        // Bản sửa thay bản cũ; mục cần app mới hơn thì từ chối.
        let new: Item = serde_json::from_value(pose(&[("guide.svg", a), ("thumb.svg", b)], "v2")).unwrap();
        src.install(&new, &root).unwrap();
        assert_eq!(have(&root), ["ar/tai.v1", "poses/vay-tay.v2"]);
        assert!(src.install(&Item { needs: LEVEL + 1, ..new.clone() }, &root).is_err());
        // Mất một tệp thì coi như chưa tải.
        std::fs::remove_file(new.home(&root).join("guide.svg")).unwrap();
        assert_eq!(have(&root), ["ar/tai.v1"]);
        remove(&root, Kind::Ar, "tai");
        remove(&root, Kind::Ar, "..");
        assert!(have(&root).is_empty() && root.join("library.json").is_file());
        assert!(src.asset(&new, &Asset { name: "khong-co.svg".into(), size: 5, sha256: sha(b"") }).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn tên_tác_giả() {
        let d = std::env::temp_dir().join(format!("pb-tac-gia-{}", std::process::id())).join("loc-thu");
        std::fs::create_dir_all(&d).unwrap();
        let by = |a: Value| {
            let mut spec = json!({"name": "Thử", "name_en": "Test", "cat": "film"});
            if !a.is_null() {
                spec["author"] = a;
            }
            std::fs::write(d.join("item.json"), spec.to_string()).unwrap();
            author(&d, Kind::Filters).map(|i| i.by().to_owned())
        };
        assert_eq!(by(Value::Null).unwrap(), "");
        for ok in ["Lan Anh", "Đỗ Ngọc-Hà", "@lan_anh.99", "O'Neil", "山田"] {
            assert_eq!(by(json!(ok)).unwrap(), ok);
        }
        for bad in [json!(""), json!(" An"), json!("a".repeat(25)), json!("An\nB"), json!("An\u{202e}B"), json!("<b>An</b>"), json!(5)] {
            assert!(by(bad.clone()).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }

    /// Mọi thứ trong `library/` của kho mã phải đọc được.
    #[test]
    fn thư_viện_trong_kho_mã() {
        let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library");
        for kind in Kind::ALL {
            for e in std::fs::read_dir(lib.join(kind.dir())).into_iter().flatten().flatten() {
                let i = author(&e.path(), kind).and_then(|i| i.build(&e.path()).map(|x| (i, x)));
                if let Err(e2) = i {
                    panic!("{}: {e2:#}", e.path().display());
                }
            }
        }
    }
}
