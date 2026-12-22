//! Màn "Ảnh đã chụp": xem thư mục ảnh ngay trong app. Chỉ tải ảnh nhỏ của các ô đang thấy;
//! rời màn này thì trả hết bộ nhớ.
use super::*;
use pb_engine::library::{self as lib, Photo, Sort};
use std::collections::HashSet;
use std::time::SystemTime;

/// Ảnh nhỏ giữ trong RAM; nhiều hơn thì bỏ ảnh lâu không dùng nhất.
const KEEP: usize = 260;
const THUMB: [u32; 2] = [360, 300];
/// Cạnh dài nhất khi xem lớn (GPU nào cũng nhận được).
const VIEW: [u32; 2] = [4096, 4096];

struct Item {
    uid: i32,
    p: Photo,
}

#[derive(Default)]
pub struct Library {
    from: Option<Screen>,
    items: Vec<Item>,
    next_uid: i32,
    stamp: Option<SystemTime>,
    scanning: bool,
    cols: usize,
    rows: Rc<VecModel<PhotoRow>>,
    cells: Vec<Rc<VecModel<PhotoInfo>>>,
    /// uid -> (thứ tự trong `cells`, cột).
    place: HashMap<i32, (usize, usize)>,
    thumbs: HashMap<i32, (Image, u64)>,
    clock: u64,
    queue: Arc<Mutex<Vec<(i32, PathBuf)>>>,
    workers: Arc<AtomicU64>,
    open: Option<i32>,
    view_gen: u64,
    /// Đang chuyển vào Thùng rác: bỏ qua lệnh xoá lặp lại.
    deleting: HashSet<i32>,

    // Chọn nhiều ảnh
    selecting: bool,
    chosen: HashSet<i32>,
    /// Ảnh vừa bấm: Shift+bấm chọn từ đây.
    anchor: Option<i32>,
    /// Nhóm đang hiện: (hàng tiêu đề trong `rows`, đoạn ảnh trong `items`).
    groups: Vec<(usize, std::ops::Range<usize>)>,
    /// Các ngày có ảnh, mới nhất trước, và danh sách hiện ra tương ứng.
    days: Vec<[u16; 3]>,
    day_rows: Rc<VecModel<PhotoDay>>,
}
fn day(p: &Photo) -> [u16; 3] {
    [p.when[0], p.when[1], p.when[2]]
}

pub fn wire(b: &Booth) {
    b.on_open_library(|| with_app(|a| a.open_library()));
    b.on_close_library(|| with_app(|a| a.close_library()));
    // Hai lệnh này có thể được gọi khi giao diện đang dựng, lúc `App` còn bị mượn: hoãn sang nhịp sau.
    b.on_set_photo_columns(|n| later(0, move |a| a.set_photo_columns(n)));
    b.on_need_photo_thumb(|uid| later(0, move |a| a.need_thumb(uid)));
    b.on_select_photo_sort(|i| with_app(|a| {
        let i = i.max(0) as usize;
        // Tên và giờ đọc từ nhỏ đến lớn mới thuận; ngày, dung lượng thì lớn nhất trước.
        a.sort_photos(i, !matches!(Sort::from_index(i), Sort::Name | Sort::TimeOfDay));
    }));
    b.on_toggle_photo_order(|| with_app(|a| a.sort_photos(a.store.photo_sort, !a.store.photo_descending)));
    b.on_open_photo(|uid| with_app(|a| a.open_photo(uid)));
    b.on_close_photo(|| with_app(|a| a.close_photo()));
    b.on_next_photo(|| with_app(|a| a.step_photo(1)));
    b.on_previous_photo(|| with_app(|a| a.step_photo(-1)));
    b.on_copy_photo(|| with_app(|a| a.copy_photo()));
    b.on_delete_photo(|uid| with_app(|a| a.delete_photos([uid].into())));
    b.on_reveal_photo(|| with_app(|a| a.reveal_photo()));

    b.on_set_photo_selecting(|on| with_app(|a| a.set_selecting(on)));
    b.on_select_photo(|uid| with_app(|a| {
        let on = !a.library.chosen.contains(&uid);
        a.library.anchor = Some(uid);
        a.choose(&[uid], on);
    }));
    b.on_select_photo_range(|uid| with_app(|a| {
        let at = |u: i32| a.library.items.iter().position(|i| i.uid == u);
        let Some(to) = at(uid) else { return };
        let from = a.library.anchor.and_then(at).unwrap_or(to);
        let range = a.uids(from.min(to)..from.max(to) + 1);
        a.library.anchor.get_or_insert(uid);
        a.choose(&range, true);
    }));
    b.on_select_photo_group(|g| with_app(|a| {
        if let Some(r) = a.library.groups.get(g.max(0) as usize).map(|g| g.1.clone()) {
            a.toggle_all(a.uids(r));
        }
    }));
    b.on_select_photo_day(|i| with_app(|a| {
        if let Some(d) = a.library.days.get(i.max(0) as usize).copied() {
            a.toggle_all(a.library.items.iter().filter(|i| day(&i.p) == d).map(|i| i.uid).collect());
        }
    }));
    b.on_select_all_photos(|| with_app(|a| a.toggle_all(a.uids(0..a.library.items.len()))));
    b.on_delete_selected_photos(|| with_app(|a| a.delete_photos(a.library.chosen.clone())));
    b.on_copy_selected_photos(|| with_app(|a| a.copy_selected()));
}

impl App {
    pub fn init_library(&mut self) {
        self.library.cols = 4;
        self.booth(|b| {
            b.set_photo_rows(self.library.rows.clone().into());
            b.set_photo_days(self.library.day_rows.clone().into());
        });
    }
    pub fn show_photo_sorts(&self) {
        self.booth(|b| b.set_photo_sorts(strings(Sort::ALL.iter().map(|s| tr(s.1).to_owned()))));
    }
    fn open_library(&mut self) {
        let mut now = Screen::Library;
        self.booth(|b| now = b.get_screen());
        if self.shoot.is_some() || now == Screen::Library {
            return;
        }
        self.library.from = Some(now);
        self.library.stamp = None;
        self.go(Screen::Library);
        self.scan_library();
    }
    fn close_library(&mut self) {
        let Some(back) = self.library.from.take() else { return };
        self.close_photo();
        self.set_selecting(false);
        let l = &mut self.library;
        l.groups.clear();
        l.days.clear();
        l.day_rows.set_vec(Vec::new());
        l.queue.lock().unwrap().clear();
        l.thumbs.clear();
        l.items.clear();
        l.cells.clear();
        l.place.clear();
        l.rows.set_vec(Vec::new());
        self.booth(|b| b.set_photo_count(0));
        self.go(back);
    }
    /// Gọi theo nhịp 0,5 giây: thư mục có thay đổi (vừa lưu, vừa xoá ở nơi khác) thì đọc lại.
    pub fn watch_library(&mut self) {
        if self.library.from.is_some() && !self.minimized {
            self.scan_library();
        }
    }
    fn scan_library(&mut self) {
        let dir = self.out_dir();
        // Chưa có thư mục thì mốc là UNIX_EPOCH: vẫn quét một lần để hiện trạng thái rỗng.
        let stamp = std::fs::metadata(&dir).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        if self.library.scanning || self.library.stamp == Some(stamp) {
            return;
        }
        self.library.stamp = Some(stamp);
        self.library.scanning = true;
        self.booth(|b| b.set_photo_scanning(true));
        spawn("library-scan", move || {
            let v = lib::scan(&dir);
            on_ui(move |a| a.library_scanned(v));
        });
    }
    fn library_scanned(&mut self, v: Vec<Photo>) {
        self.library.scanning = false;
        self.booth(|b| b.set_photo_scanning(false));
        if self.library.from.is_none() {
            return;
        }
        let l = &mut self.library;
        let before: Vec<(i32, PathBuf)> = l.items.iter().map(|i| (i.uid, i.p.path.clone())).collect();
        // Tệp không đổi thì giữ uid cũ, nhờ vậy ảnh nhỏ đã tải và ảnh đang xem không bị mất.
        let mut old: HashMap<PathBuf, Item> = l.items.drain(..).map(|i| (i.p.path.clone(), i)).collect();
        l.items = v
            .into_iter()
            .map(|p| {
                let uid = old.remove(&p.path).filter(|o| o.p == p).map_or_else(
                    || {
                        l.next_uid += 1;
                        l.next_uid
                    },
                    |o| o.uid,
                );
                Item { uid, p }
            })
            .collect();
        let alive: HashSet<i32> = l.items.iter().map(|i| i.uid).collect();
        l.chosen.retain(|u| alive.contains(u));
        l.thumbs.retain(|u, _| alive.contains(u));
        // Ảnh đang xem vừa mất (nhịp quét có thể chạy trước khi lệnh xoá báo xong): sang ảnh kế.
        // Tệp vẫn còn nhưng đã bị ghi lại thì mở bản mới.
        let gone = l.open.filter(|u| !alive.contains(u));
        let next = gone.and_then(|u| before.iter().position(|b| b.0 == u)).and_then(|n| {
            let same = l.items.iter().find(|i| i.p.path == before[n].1).map(|i| i.uid);
            let near = before[n + 1..].iter().chain(before[..n].iter().rev()).map(|b| b.0);
            same.or_else(|| near.into_iter().find(|u| alive.contains(u)))
        });
        self.summarize();
        self.arrange_photos();
        match (gone, next) {
            (_, Some(uid)) => self.open_photo(uid),
            (Some(_), None) => self.close_photo(),
            _ => {}
        }
    }
    fn summarize(&self) {
        let l = &self.library;
        self.booth(|b| {
            b.set_photo_count(l.items.len() as i32);
            b.set_photo_summary(count_and_size(l.items.iter()).into());
        });
    }
    fn sort_photos(&mut self, by: usize, descending: bool) {
        self.store.photo_sort = by.min(Sort::ALL.len() - 1);
        self.store.photo_descending = descending;
        self.dirty = true;
        self.booth(|b| {
            b.set_photo_sort(self.store.photo_sort as i32);
            b.set_photo_descending(descending);
        });
        self.arrange_photos();
    }
    fn set_photo_columns(&mut self, n: i32) {
        let n = n.clamp(1, 24) as usize;
        if self.library.cols != n {
            self.library.cols = n;
            self.arrange_photos();
        }
    }
    fn info(&self, i: &Item) -> PhotoInfo {
        let [w, h] = i.p.size;
        PhotoInfo {
            uid: i.uid,
            name: i.p.name.as_str().into(),
            date: lib::date_text(&i.p).into(),
            time: lib::time_text(&i.p).into(),
            size: lib::size_text(i.p.bytes).into(),
            pixels: if w == 0 { tr("Không đọc được").into() } else { format!("{w}×{h}").into() },
            aspect: if h == 0 { 1.0 } else { w as f32 / h as f32 },
            thumb: self.library.thumbs.get(&i.uid).map(|t| t.0.clone()).unwrap_or_default(),
            selected: self.library.chosen.contains(&i.uid),
        }
    }
    /// Sắp xếp rồi chia thành hàng, mỗi nhóm có một hàng tiêu đề.
    fn arrange_photos(&mut self) {
        let by = Sort::from_index(self.store.photo_sort);
        let descending = self.store.photo_descending;
        let l = &mut self.library;
        let mut uids: HashMap<PathBuf, i32> = l.items.iter().map(|i| (i.p.path.clone(), i.uid)).collect();
        let mut v: Vec<Photo> = l.items.drain(..).map(|i| i.p).collect();
        lib::sort(&mut v, by, descending);
        l.items = v.into_iter().map(|p| Item { uid: uids.remove(&p.path).unwrap(), p }).collect();

        let t = pb_engine::local_time();
        let today = [t[0], t[1], t[2]];
        let groups: Vec<Option<String>> = self.library.items.iter().map(|i| lib::group(&i.p, by, today)).collect();
        let (mut rows, mut cells, mut place, mut heads) = (Vec::new(), Vec::new(), HashMap::new(), Vec::new());
        let mut at = 0;
        while at < groups.len() {
            let n = groups[at..].iter().take_while(|g| **g == groups[at]).count();
            if let Some(title) = &groups[at] {
                let group = heads.len() as i32;
                heads.push((rows.len(), at..at + n));
                rows.push(PhotoRow { title: title.as_str().into(), count: n as i32, group, ..Default::default() });
            }
            for chunk in self.library.items[at..at + n].chunks(self.library.cols) {
                for (c, i) in chunk.iter().enumerate() {
                    place.insert(i.uid, (cells.len(), c));
                }
                let m = Rc::new(VecModel::from(chunk.iter().map(|i| self.info(i)).collect::<Vec<_>>()));
                rows.push(PhotoRow { title: "".into(), count: chunk.len() as i32, photos: m.clone().into(), group: -1, ..Default::default() });
                cells.push(m);
            }
            at += n;
        }
        self.library.cells = cells;
        self.library.place = place;
        self.library.groups = heads;
        self.library.rows.set_vec(rows);

        let mut days: Vec<(&Photo, i32)> = Vec::new();
        let mut newest: Vec<&Photo> = self.library.items.iter().map(|i| &i.p).collect();
        newest.sort_by_key(|p| std::cmp::Reverse(day(p)));
        for p in newest {
            match days.last_mut().filter(|d| day(d.0) == day(p)) {
                Some(d) => d.1 += 1,
                None => days.push((p, 1)),
            }
        }
        let day_rows: Vec<PhotoDay> = days.iter().map(|(p, n)| PhotoDay { label: lib::group(p, Sort::Date, today).unwrap_or_default().into(), count: *n, selected: 0 }).collect();
        let days = days.iter().map(|d| day(d.0)).collect();
        self.library.days = days;
        self.library.day_rows.set_vec(day_rows);
        self.show_chosen();
        self.show_photo_info();
    }
    fn show_thumb(&self, uid: i32, img: Image) {
        let l = &self.library;
        if let Some((m, c)) = l.place.get(&uid).and_then(|(r, c)| Some((l.cells.get(*r)?, *c))) {
            if let Some(row) = m.row_data(c) {
                m.set_row_data(c, PhotoInfo { thumb: img, ..row });
            }
        }
    }

    // -------------------------------------------------------------- chọn nhiều

    fn uids(&self, r: std::ops::Range<usize>) -> Vec<i32> {
        self.library.items[r].iter().map(|i| i.uid).collect()
    }
    fn set_selecting(&mut self, on: bool) {
        self.library.selecting = on;
        self.library.anchor = None;
        self.booth(|b| b.set_photo_selecting(on));
        if !on {
            self.choose(&self.library.chosen.iter().copied().collect::<Vec<_>>(), false);
        }
    }
    /// Chọn cả nhóm; nhóm đã chọn hết rồi thì bỏ chọn.
    fn toggle_all(&mut self, uids: Vec<i32>) {
        let on = !uids.iter().all(|u| self.library.chosen.contains(u));
        self.choose(&uids, on);
    }
    fn choose(&mut self, uids: &[i32], on: bool) {
        if on && !self.library.selecting {
            let anchor = self.library.anchor;
            self.set_selecting(true);
            self.library.anchor = anchor;
        }
        for u in uids {
            let changed = if on { self.library.chosen.insert(*u) } else { self.library.chosen.remove(u) };
            // Đổi đúng ô đó, danh sách không nhảy vị trí cuộn.
            if let Some((r, c)) = self.library.place.get(u).copied().filter(|_| changed) {
                if let Some(row) = self.library.cells[r].row_data(c) {
                    self.library.cells[r].set_row_data(c, PhotoInfo { selected: on, ..row });
                }
            }
        }
        self.show_chosen();
    }
    /// Số ảnh đang chọn: tổng, từng nhóm, từng ngày.
    fn show_chosen(&self) {
        let l = &self.library;
        for (row, r) in &l.groups {
            let n = l.items[r.clone()].iter().filter(|i| l.chosen.contains(&i.uid)).count() as i32;
            if let Some(old) = l.rows.row_data(*row).filter(|o| o.selected != n) {
                l.rows.set_row_data(*row, PhotoRow { selected: n, ..old });
            }
        }
        let chosen: Vec<&Item> = l.items.iter().filter(|i| l.chosen.contains(&i.uid)).collect();
        let mut by_day: HashMap<[u16; 3], i32> = HashMap::new();
        chosen.iter().for_each(|i| *by_day.entry(day(&i.p)).or_default() += 1);
        for (n, d) in l.days.iter().enumerate() {
            let selected = by_day.get(d).copied().unwrap_or(0);
            if let Some(old) = l.day_rows.row_data(n).filter(|o| o.selected != selected) {
                l.day_rows.set_row_data(n, PhotoDay { selected, ..old });
            }
        }
        self.booth(|b| {
            b.set_photo_selected(chosen.len() as i32);
            b.set_photo_selected_text(count_and_size(chosen.iter().copied()).into());
        });
    }
    /// Chép các tệp vào clipboard, dán được vào thư mục, Zalo, email…
    fn copy_selected(&mut self) {
        let l = &self.library;
        let files: Vec<PathBuf> = l.items.iter().filter(|i| l.chosen.contains(&i.uid)).map(|i| i.p.path.clone()).collect();
        if files.is_empty() {
            return;
        }
        match arboard::Clipboard::new().and_then(|mut c| c.set().file_list(&files)) {
            Ok(()) => self.toast(&trf("Đã sao chép {} ảnh, dán được vào thư mục hoặc ứng dụng khác", &[&files.len()]), false),
            Err(e) => self.toast(&trf("Không sao chép được: {}", &[&e]), true),
        }
    }

    // -------------------------------------------------------------- ảnh nhỏ

    fn need_thumb(&mut self, uid: i32) {
        let l = &mut self.library;
        l.clock += 1;
        if let Some(t) = l.thumbs.get_mut(&uid) {
            t.1 = l.clock;
            return;
        }
        let Some(i) = l.items.iter().find(|i| i.uid == uid && i.p.size[0] > 0) else { return };
        {
            let mut q = l.queue.lock().unwrap();
            // Ô vừa hiện ra được làm trước; cuộn nhanh qua thì bỏ bớt yêu cầu cũ nhất.
            q.retain(|j| j.0 != uid);
            q.push((uid, i.p.path.clone()));
            if q.len() > 160 {
                q.remove(0);
            }
        }
        if l.workers.load(Relaxed) < 3 {
            l.workers.fetch_add(1, Relaxed);
            let (q, n) = (l.queue.clone(), l.workers.clone());
            spawn("library-thumb", move || {
                loop {
                    let mut g = q.lock().unwrap();
                    let Some((uid, path)) = g.pop() else {
                        // Giảm số luồng khi còn giữ khoá: yêu cầu mới không bị rơi vào khoảng trống.
                        n.fetch_sub(1, Relaxed);
                        return;
                    };
                    drop(g);
                    if let Ok(i) = lib::open(&path, THUMB) {
                        let p = pixels(&i, i.width(), i.height());
                        on_ui(move |a| a.thumb_ready(uid, p));
                    }
                }
            });
        }
    }
    fn thumb_ready(&mut self, uid: i32, p: Pixels) {
        if !self.library.place.contains_key(&uid) {
            return;
        }
        let img = Image::from_rgba8(p);
        self.library.clock += 1;
        self.library.thumbs.insert(uid, (img.clone(), self.library.clock));
        self.show_thumb(uid, img.clone());
        if self.library.open == Some(uid) {
            self.booth(|b| if b.get_photo_loading() && b.get_photo_view().size().width == 0 { b.set_photo_view(img) });
        }
        while self.library.thumbs.len() > KEEP {
            let Some(old) = self.library.thumbs.iter().min_by_key(|t| t.1.1).map(|t| *t.0) else { break };
            self.library.thumbs.remove(&old);
            self.show_thumb(old, Image::default());
        }
    }

    // -------------------------------------------------------------- xem lớn

    fn opened(&self) -> Option<(usize, &Item)> {
        let uid = self.library.open?;
        self.library.items.iter().enumerate().find(|i| i.1.uid == uid)
    }
    fn open_photo(&mut self, uid: i32) {
        self.library.open = Some(uid);
        let Some((_, i)) = self.opened() else { return self.close_photo() };
        let (path, broken) = (i.p.path.clone(), i.p.size[0] == 0);
        self.library.view_gen += 1;
        let g = self.library.view_gen;
        let small = self.library.thumbs.get(&uid).map(|t| t.0.clone()).unwrap_or_default();
        self.show_photo_info();
        self.booth(|b| {
            b.set_photo_view(small);
            b.set_photo_loading(!broken);
            b.set_photo_open(true);
        });
        if broken {
            return self.toast(tr("Tệp ảnh này bị hỏng hoặc không đọc được"), true);
        }
        spawn("library-view", move || {
            let r = lib::open(&path, VIEW).map(|i| pixels(&i, i.width(), i.height()));
            on_ui(move |a| {
                if a.library.view_gen != g {
                    return; // đã chuyển sang ảnh khác
                }
                a.booth(|b| b.set_photo_loading(false));
                match r {
                    Ok(p) => a.booth(|b| b.set_photo_view(Image::from_rgba8(p))),
                    Err(e) => a.toast(&trf("Không mở được ảnh: {}", &[&lang::error(&e)]), true),
                }
            });
        });
    }
    fn show_photo_info(&self) {
        if let Some((n, i)) = self.opened() {
            self.booth(|b| {
                b.set_photo(self.info(i));
                b.set_photo_position(n as i32 + 1);
            });
        }
    }
    fn close_photo(&mut self) {
        self.library.open = None;
        self.library.view_gen += 1;
        self.booth(|b| {
            b.set_photo_open(false);
            b.set_photo_loading(false);
            b.set_photo_view(Image::default());
        });
    }
    fn step_photo(&mut self, by: isize) {
        let Some((n, _)) = self.opened() else { return };
        if let Some(i) = n.checked_add_signed(by).and_then(|n| self.library.items.get(n)) {
            self.open_photo(i.uid);
        }
    }
    fn copy_photo(&mut self) {
        let Some((_, i)) = self.opened() else { return };
        let path = i.p.path.clone();
        spawn("library-copy", move || {
            let r = lib::open(&path, [u32::MAX; 2]).and_then(|i| {
                let (width, height) = (i.width() as usize, i.height() as usize);
                Ok(arboard::Clipboard::new()?.set_image(arboard::ImageData { width, height, bytes: i.into_raw().into() })?)
            });
            on_ui(move |a| match r {
                Ok(()) => a.toast(tr("Đã sao chép ảnh"), false),
                Err(e) => a.toast(&trf("Không sao chép được: {}", &[&lang::error(&e)]), true),
            });
        });
    }
    /// Chuyển vào Thùng rác, chung một lượt.
    fn delete_photos(&mut self, uids: HashSet<i32>) {
        let l = &mut self.library;
        let jobs: Vec<(i32, PathBuf)> = l.items.iter().filter(|i| uids.contains(&i.uid) && !l.deleting.contains(&i.uid)).map(|i| (i.uid, i.p.path.clone())).collect();
        if jobs.is_empty() {
            return;
        }
        l.deleting.extend(jobs.iter().map(|j| j.0));
        self.booth(|b| b.set_photo_deleting(true));
        spawn("library-delete", move || {
            let r = lib::recycle(&jobs.iter().map(|j| j.1.clone()).collect::<Vec<_>>());
            // Một phần có thể đã xoá dù cả lượt báo lỗi: nhìn vào tệp thật.
            let gone: HashSet<i32> = jobs.iter().filter(|j| !j.1.exists()).map(|j| j.0).collect();
            on_ui(move |a| {
                jobs.iter().for_each(|j| { a.library.deleting.remove(&j.0); });
                a.booth(|b| b.set_photo_deleting(!a.library.deleting.is_empty()));
                a.forget_photos(&gone);
                let (done, left) = (gone.len(), jobs.len() - gone.len());
                match r {
                    Err(e) if done == 0 => a.toast(&trf("Không xoá được ảnh: {}", &[&lang::error(&e)]), true),
                    _ if done == 0 => {} // người dùng đổi ý ở hộp hỏi của Windows
                    _ if left > 0 => a.toast(&trf("Đã xoá {} ảnh, còn {} ảnh chưa xoá được", &[&done, &left]), true),
                    _ if done == 1 => a.toast(tr("Đã chuyển ảnh vào Thùng rác"), false),
                    _ => a.toast(&trf("Đã chuyển {} ảnh vào Thùng rác", &[&done]), false),
                }
            });
        });
    }
    /// Bỏ các ảnh vừa xoá khỏi danh sách; đang xem một trong số đó thì sang ảnh kế (hết thì lùi lại, không còn ảnh nào thì đóng).
    fn forget_photos(&mut self, gone: &HashSet<i32>) {
        let l = &mut self.library;
        let open = l.open.filter(|u| gone.contains(u)).and_then(|u| l.items.iter().position(|i| i.uid == u));
        let before = l.items.len();
        l.items.retain(|i| !gone.contains(&i.uid));
        l.thumbs.retain(|u, _| !gone.contains(u));
        l.chosen.retain(|u| !gone.contains(u));
        // Nhịp quét thư mục có thể đã thấy trước, khi đó danh sách không đổi nữa.
        if self.library.items.len() != before {
            self.summarize();
            self.arrange_photos();
        }
        // Xoá xong hết ảnh đang chọn: rời chế độ chọn. Phải sau khi dựng lại danh sách, vì việc đếm dựa vào các nhóm.
        if !gone.is_empty() && self.library.chosen.is_empty() && self.library.selecting {
            self.set_selecting(false);
        }
        if let Some(n) = open {
            match self.library.items.get(n).or(self.library.items.last()).map(|i| i.uid) {
                Some(next) => self.open_photo(next),
                None => self.close_photo(),
            }
        }
    }
    fn reveal_photo(&mut self) {
        use std::os::windows::process::CommandExt;
        let Some((_, i)) = self.opened() else { return };
        // explorer tự đọc dòng lệnh: phải đặt ngoặc kép quanh đường dẫn, không quanh cả tham số.
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", i.p.path.display())).spawn();
    }
}

/// "3 ảnh · 12 MB"; không có ảnh nào thì rỗng.
fn count_and_size<'a>(items: impl Iterator<Item = &'a Item>) -> String {
    let (n, bytes) = items.fold((0, 0), |(n, b), i| (n + 1, b + i.p.bytes));
    match n {
        0 => String::new(),
        1 => format!("{} · {}", tr("1 ảnh"), lib::size_text(bytes)),
        _ => format!("{} · {}", trf("{} ảnh", &[&n]), lib::size_text(bytes)),
    }
}
