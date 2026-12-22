//! Phím tắt sửa được. Bảng `ACTIONS` là mặc định; người dùng đổi phím nào thì `Store::shortcuts` chỉ ghi phím đó.
use super::*;
use Screen::{Booth as Shoot, Editor, Library, Settings as Panel};
use slint::platform::Key;

struct Action {
    id: &'static str,
    label: &'static str,
    /// Phím mặc định, dạng "ctrl+s". Phím cố định thì ghi chữ sẽ hiện.
    keys: &'static str,
    section: usize,
    /// Màn mà phím có tác dụng: hai hành động khác màn được dùng chung phím.
    screens: &'static [Screen],
    fixed: bool,
}
const SECTIONS: [&str; 4] = ["Chung", "Màn chụp", "Màn ghép ảnh", "Ảnh đã chụp"];
const ALL: &[Screen] = &[Shoot, Editor, Library, Panel];
const fn free(id: &'static str, label: &'static str, keys: &'static str, section: usize, screens: &'static [Screen]) -> Action {
    Action { id, label, keys, section, screens, fixed: false }
}
const fn fixed(label: &'static str, keys: &'static str, section: usize, screens: &'static [Screen]) -> Action {
    Action { id: "", label, keys, section, screens, fixed: true }
}
const ACTIONS: &[Action] = &[
    free("settings", "Mở Cài đặt", "ctrl+,", 0, &[Shoot, Editor]),
    free("stats", "Hiện thông số", "f3", 0, ALL),
    fixed("Huỷ, đóng hoặc quay lại", "Esc", 0, ALL),
    free("capture", "Chụp", "space", 1, &[Shoot]),
    free("mirror", "Lật gương", "m", 1, &[Shoot]),
    fixed("Chọn thẻ chỉnh", "1 – 6", 1, &[Shoot]),
    free("save", "Lưu ảnh", "ctrl+s", 2, &[Editor]),
    free("delete-sticker", "Xoá sticker đang chọn", "delete", 2, &[Editor]),
    fixed("Chọn thẻ chỉnh", "1 – 4", 2, &[Editor]),
    free("select-all", "Chọn tất cả ảnh", "ctrl+a", 3, &[Library]),
    free("delete-photo", "Xoá ảnh đang xem hoặc đang chọn", "delete", 3, &[Library]),
    fixed("Ảnh trước, ảnh sau", "← →", 3, &[Library]),
];

/// Phím không phải chữ: tên trong tệp cài đặt, tên hiện ra.
const NAMED: &[(Key, &str, &str)] = &[
    (Key::Space, "space", "Phím cách"), (Key::Delete, "delete", "Delete"), (Key::Backspace, "backspace", "Backspace"), (Key::Insert, "insert", "Insert"),
    (Key::Home, "home", "Home"), (Key::End, "end", "End"), (Key::PageUp, "pageup", "Page Up"), (Key::PageDown, "pagedown", "Page Down"),
    (Key::F1, "f1", "F1"), (Key::F2, "f2", "F2"), (Key::F3, "f3", "F3"), (Key::F4, "f4", "F4"), (Key::F5, "f5", "F5"), (Key::F6, "f6", "F6"),
    (Key::F7, "f7", "F7"), (Key::F8, "f8", "F8"), (Key::F9, "f9", "F9"), (Key::F10, "f10", "F10"), (Key::F11, "f11", "F11"), (Key::F12, "f12", "F12"),
];
/// Phím điều khiển giao diện: không cho gán.
const RESERVED: &[(Key, &str)] = &[
    (Key::Return, "Enter"), (Key::Tab, "Tab"), (Key::Backtab, "Tab"), (Key::Escape, "Esc"),
    (Key::LeftArrow, "←"), (Key::RightArrow, "→"), (Key::UpArrow, "↑"), (Key::DownArrow, "↓"),
];

#[derive(Clone, PartialEq, Debug)]
struct Combo {
    ctrl: bool,
    alt: bool,
    shift: bool,
    /// Một chữ thường, hoặc tên trong `NAMED`.
    key: String,
}
enum Press {
    /// Mới bấm phím bổ trợ, hoặc phím không nhận ra.
    Nothing,
    Reserved(String),
    Combo(Combo),
}

impl Combo {
    fn read(text: &str, ctrl: bool, alt: bool, shift: bool) -> Press {
        let mut it = text.chars();
        let (Some(c), None) = (it.next(), it.next()) else { return Press::Nothing };
        let is = |k: &Key| char::from(k.clone()) == c;
        if let Some(r) = RESERVED.iter().find(|r| is(&r.0)) {
            return Press::Reserved(r.1.into());
        }
        if let Some(n) = NAMED.iter().find(|n| is(&n.0)) {
            return Press::Combo(Self { ctrl, alt, shift, key: n.1.into() });
        }
        if c.is_control() || ('\u{E000}'..='\u{F8FF}').contains(&c) {
            return Press::Nothing;
        }
        let key: String = c.to_lowercase().collect();
        // Dấu câu và số: Shift đã nằm trong chính ký tự ("!" thay cho Shift+1).
        Press::Combo(Self { ctrl, alt, shift: shift && c.is_alphabetic(), key })
    }
    fn parse(mut s: &str) -> Option<Self> {
        let mut take = |p: &str| s.strip_prefix(p).map(|rest| s = rest).is_some();
        let (ctrl, alt, shift) = (take("ctrl+"), take("alt+"), take("shift+"));
        let ok = s.chars().count() == 1 || NAMED.iter().any(|n| n.1 == s);
        ok.then(|| Self { ctrl, alt, shift, key: s.to_owned() })
    }
    fn store(&self) -> String {
        self.text(&self.key)
    }
    fn label(&self) -> String {
        let key = NAMED.iter().find(|n| n.1 == self.key).map_or_else(|| self.key.to_uppercase(), |n| tr(n.2).to_owned());
        let t = self.text(&key);
        t.replacen("ctrl+", "Ctrl+", 1).replacen("alt+", "Alt+", 1).replacen("shift+", "Shift+", 1)
    }
    fn text(&self, key: &str) -> String {
        format!("{}{}{}{key}", if self.ctrl { "ctrl+" } else { "" }, if self.alt { "alt+" } else { "" }, if self.shift { "shift+" } else { "" })
    }
    /// Phím nhận được cả khi con trỏ đang ở ô nhập chữ.
    fn early(&self) -> bool {
        self.ctrl || self.alt || (self.key.len() > 1 && self.key.starts_with('f'))
    }
}

type Custom = std::collections::BTreeMap<String, String>;

fn current(a: &Action, custom: &Custom) -> Combo {
    let own = custom.get(a.id).and_then(|s| Combo::parse(s));
    own.unwrap_or_else(|| Combo::parse(a.keys).unwrap())
}
/// Hành động khác đang giữ phím này ở cùng một màn.
fn holder(a: &Action, c: &Combo, custom: &Custom) -> Option<&'static Action> {
    ACTIONS.iter().find(|o| {
        let same = if o.fixed { !c.ctrl && !c.alt && in_range(o.keys, &c.key) } else { current(o, custom) == *c };
        o.id != a.id && same && o.screens.iter().any(|s| a.screens.contains(s))
    })
}
/// "3" nằm trong "1 – 6". Các phím cố định khác (Esc, mũi tên) đã bị chặn từ `RESERVED`.
fn in_range(range: &str, key: &str) -> bool {
    let (Some((from, to)), Ok(n)) = (range.split_once(" – "), key.parse::<u8>()) else { return false };
    from.parse().is_ok_and(|f: u8| f <= n) && to.parse().is_ok_and(|t: u8| n <= t)
}
fn find(custom: &Custom, screen: Screen, c: &Combo) -> &'static str {
    ACTIONS.iter().find(|a| !a.fixed && a.screens.contains(&screen) && current(a, custom) == *c).map_or("", |a| a.id)
}
/// Đổi phím; lỗi là câu cho người dùng đọc. None: chưa bấm phím chính, chờ tiếp.
fn assign(custom: &mut Custom, id: &str, press: Press) -> Option<std::result::Result<(), String>> {
    let a = ACTIONS.iter().find(|a| !a.fixed && a.id == id)?;
    let c = match press {
        Press::Nothing => return None,
        Press::Reserved(k) => return Some(Err(trf("Không dùng được {} làm phím tắt, hãy chọn phím khác", &[&k]))),
        Press::Combo(c) => c,
    };
    // Alt+F4 và Alt+cách là của Windows.
    if c.alt && matches!(c.key.as_str(), "f4" | "space") {
        return Some(Err(trf("Không dùng được {} làm phím tắt, hãy chọn phím khác", &[&c.label()])));
    }
    let typing = c.ctrl && !c.alt && matches!(c.key.as_str(), "a" | "c" | "v" | "x" | "z" | "y" | "backspace" | "delete" | "home" | "end");
    if typing && a.screens.contains(&Editor) {
        return Some(Err(trf("{} dùng để sửa chữ, hãy chọn phím khác", &[&c.label()])));
    }
    if let Some(o) = holder(a, &c, custom) {
        return Some(Err(trf("{} đang dùng cho “{}”, hãy chọn phím khác", &[&c.label(), &tr(o.label)])));
    }
    custom.remove(id);
    if c.store() != a.keys {
        custom.insert(id.to_owned(), c.store());
    }
    Some(Ok(()))
}
/// Về mặc định; phím mặc định đang bị hành động khác giữ thì hành động đó cũng về mặc định.
fn reset(custom: &mut Custom, id: &str) {
    let mut next = ACTIONS.iter().find(|a| !a.fixed && a.id == id);
    while let Some(a) = next {
        custom.remove(a.id);
        next = holder(a, &current(a, custom), custom).filter(|o| custom.contains_key(o.id));
    }
}

pub fn wire(c: &Config) {
    c.on_find_shortcut(|screen, text, ctrl, alt, shift, early| {
        let Press::Combo(c) = Combo::read(&text, ctrl, alt, shift) else { return "".into() };
        let mut id = "";
        if c.early() == early {
            with_app(|a| id = find(&a.store.shortcuts, screen, &c));
        }
        id.into()
    });
    c.on_assign_shortcut(|text, ctrl, alt, shift| with_app(|a| {
        let mut id = SharedString::new();
        a.config(|c| id = c.get_recording());
        match assign(&mut a.store.shortcuts, &id, Combo::read(&text, ctrl, alt, shift)) {
            None => {}
            Some(Ok(())) => a.shortcuts_changed(),
            Some(Err(e)) => a.config(|c| c.set_shortcut_error(e.into())),
        }
    }));
    c.on_reset_shortcut(|id| with_app(|a| {
        reset(&mut a.store.shortcuts, &id);
        a.shortcuts_changed();
    }));
    c.on_reset_shortcuts(|| with_app(|a| {
        a.store.shortcuts.clear();
        a.shortcuts_changed();
    }));
}

impl App {
    fn shortcuts_changed(&mut self) {
        self.dirty = true;
        self.show_shortcuts();
    }
    pub fn show_shortcuts(&self) {
        let custom = &self.store.shortcuts;
        let label = |a: &Action| if a.fixed { a.keys.to_owned() } else { current(a, custom).label() };
        let changed = |a: &Action| !a.fixed && current(a, custom).store() != a.keys;
        let sections: Vec<ShortcutSection> = SECTIONS
            .iter()
            .enumerate()
            .map(|(n, title)| {
                let items: Vec<ShortcutInfo> = ACTIONS
                    .iter()
                    .filter(|a| a.section == n)
                    .map(|a| ShortcutInfo { id: a.id.into(), label: tr(a.label).into(), keys: label(a).into(), fixed: a.fixed, custom: changed(a) })
                    .collect();
                ShortcutSection { title: tr(title).into(), items: ModelRc::new(VecModel::from(items)) }
            })
            .collect();
        let keys = |id: &str| ACTIONS.iter().find(|a| a.id == id).map(label).unwrap_or_default();
        self.config(|c| {
            c.set_recording("".into());
            c.set_shortcut_error("".into());
            c.set_shortcuts_custom(ACTIONS.iter().any(changed));
            c.set_settings_keys(keys("settings").into());
            c.set_stats_keys(keys("stats").into());
            c.set_shortcuts(ModelRc::new(VecModel::from(sections)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(text: &str, ctrl: bool, shift: bool) -> Press {
        Combo::read(text, ctrl, false, shift)
    }
    fn combo(text: &str, ctrl: bool, shift: bool) -> Combo {
        let Press::Combo(c) = press(text, ctrl, shift) else { panic!("{text:?}") };
        c
    }

    #[test]
    fn mặc_định_không_trùng_nhau() {
        let none = Custom::new();
        for a in ACTIONS.iter().filter(|a| !a.fixed) {
            let c = Combo::parse(a.keys).unwrap();
            assert_eq!(c.store(), a.keys);
            assert!(holder(a, &c, &none).is_none(), "{}", a.id);
        }
        // Phím có sẵn từ trước vẫn chạy như cũ, kể cả khi đang bật Caps Lock.
        assert_eq!(find(&none, Shoot, &combo(" ", false, false)), "capture");
        assert_eq!(find(&none, Shoot, &combo("M", false, false)), "mirror");
        assert_eq!(find(&none, Editor, &combo("S", true, false)), "save");
        assert_eq!(find(&none, Editor, &combo("\u{7f}", false, false)), "delete-sticker");
        assert_eq!(find(&none, Library, &combo("\u{7f}", false, false)), "delete-photo");
        assert_eq!(find(&none, Shoot, &combo("s", true, false)), "");
        assert_eq!(find(&none, Editor, &combo("s", true, true)), "");
        assert!(combo(",", true, false).early() && !combo("f", false, false).early() && !combo(" ", false, false).early());
    }
    #[test]
    fn đổi_phím_và_báo_trùng() {
        let mut m = Custom::new();
        assert!(assign(&mut m, "capture", press("\u{11}", true, false)).is_none()); // mới giữ Ctrl
        assert!(assign(&mut m, "capture", press("m", false, false)).unwrap().unwrap_err().contains("Lật gương"));
        assert!(assign(&mut m, "capture", press("3", false, false)).unwrap().unwrap_err().contains("Chọn thẻ"));
        assert!(assign(&mut m, "save", press("c", true, false)).unwrap().is_err());
        assert!(assign(&mut m, "save", press("\n", false, false)).unwrap().is_err());
        assert!(assign(&mut m, "save", Combo::read(&char::from(Key::F4).to_string(), false, true, false)).unwrap().is_err());
        assert!(m.is_empty());
        for ok in ["7", "p"] {
            assign(&mut m, "capture", press(ok, false, false)).unwrap().unwrap();
        }
        assert_eq!((find(&m, Shoot, &combo("p", false, false)), find(&m, Shoot, &combo(" ", false, false))), ("capture", ""));
        // Khác màn thì được trùng; về đúng phím mặc định thì không còn là "đã đổi".
        assign(&mut m, "delete-photo", press("m", false, false)).unwrap().unwrap();
        assign(&mut m, "delete-photo", press("\u{7f}", false, false)).unwrap().unwrap();
        assert_eq!(m.len(), 1);
        // Lật gương lấy phím cách, rồi Chụp về mặc định: cả hai phải về mặc định.
        assign(&mut m, "mirror", press(" ", false, false)).unwrap().unwrap();
        reset(&mut m, "capture");
        assert!(m.is_empty());
    }
    #[test]
    fn tệp_cài_đặt_hỏng_thì_dùng_mặc_định() {
        let m: Custom = [("capture", "ctrl+"), ("mirror", "phím lạ"), ("save", "ctrl++")].map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        let get = |id| current(ACTIONS.iter().find(|a| a.id == id).unwrap(), &m).label();
        assert_eq!((get("capture").as_str(), get("mirror").as_str(), get("save").as_str()), ("Phím cách", "M", "Ctrl++"));
    }
}
