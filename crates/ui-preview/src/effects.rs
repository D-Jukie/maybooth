use super::*;

fn samples(kind: EffectKind, english: bool) -> ModelRc<EffectInfo> {
    use EffectState::*;
    let names = match (kind, english) {
        (EffectKind::Filters, false) => [
            "Sương sớm",
            "Mơ đào",
            "Trời xanh",
            "Cuối hạ",
            "Nắng vàng",
            "Màu phim",
        ],
        (EffectKind::Filters, true) => [
            "Morning mist",
            "Peach",
            "Blue skies",
            "Late summer",
            "Sunshine",
            "Film",
        ],
        (EffectKind::Ar, false) => [
            "Anh đào",
            "Cúc vàng",
            "Lá non",
            "Tử đinh hương",
            "Hoa giấy",
            "Tường vi",
        ],
        (EffectKind::Ar, true) => [
            "Cherry blossom",
            "Daisy",
            "Mint",
            "Lilac",
            "Paper flower",
            "Wild rose",
        ],
        (EffectKind::Poses, false) => [
            "Tựa vai",
            "Đôi bạn",
            "Nghiêng đầu",
            "Cười thật tươi",
            "Chạm má",
            "Cao thấp",
        ],
        (EffectKind::Poses, true) => [
            "Shoulder to shoulder",
            "Best friends",
            "Head tilt",
            "Big smiles",
            "Cheek to cheek",
            "High and low",
        ],
    };
    let detail = match (kind, english) {
        (EffectKind::Filters, false) => "Tự nhiên · 36 KB",
        (EffectKind::Filters, true) => "Natural · 36 KB",
        (EffectKind::Ar, _) => "3D · 240 KB",
        (EffectKind::Poses, false) => "2 người · 14 KB",
        (EffectKind::Poses, true) => "2 people · 14 KB",
    };
    let states = [
        Available,
        Downloading,
        Installed,
        Outdated,
        Unsupported,
        Available,
    ];
    model((0..17).map(|i| EffectInfo {
        id: format!("effect-{i}").into(),
        name: if i < 6 {
            names[i].into()
        } else {
            format!("{} {}", names[i % 6], i / 6 + 1).into()
        },
        detail: detail.into(),
        state: if i < 6 { states[i] } else { Available },
        fresh: i < 2,
        thumb: match kind {
            _ if i == 8 => Default::default(),
            EffectKind::Filters => art::landscape(280, 280, i),
            EffectKind::Ar => art::flower(i),
            EffectKind::Poses => art::pose(i, false),
        },
    }))
}

fn mark_new(e: &Effects<'_>) {
    e.set_new_filters(true);
    e.set_new_ar(true);
    e.set_new_poses(true);
}

fn wire(ui: &AppWindow) {
    let e = ui.global::<Effects>();
    let weak = ui.as_weak();
    e.on_open(move |kind| {
        let ui = weak.unwrap();
        let e = ui.global::<Effects>();
        e.set_kind(kind);
        match kind {
            EffectKind::Filters => e.set_new_filters(false),
            EffectKind::Ar => e.set_new_ar(false),
            EffectKind::Poses => e.set_new_poses(false),
        }
        e.set_items(samples(kind, ui.global::<Config>().get_language() == 1));
        e.set_is_open(true);
    });
    let weak = ui.as_weak();
    e.on_close(move || weak.unwrap().global::<Effects>().set_is_open(false));
}

pub fn previews(
    ui: &AppWindow,
    win: &MinimalSoftwareWindow,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    wire(ui);
    let b = ui.global::<Booth>();
    let e = ui.global::<Effects>();
    for (w, h) in [(1100, 700), (1920, 1080)] {
        win.set_size(PhysicalSize::new(w, h));
        let snap = |name: &str| {
            platform::update_timers_and_animations();
            ui.window().take_snapshot()?;
            snapshot(ui, out, &format!("effects-{name}"), w, h)
        };
        b.set_screen(Screen::Booth);
        mark_new(&e);
        for (shortcut, name) in [("2", "add-filters"), ("5", "add-ar"), ("6", "add-poses")] {
            key(ui, shortcut);
            snap(name)?;
        }
        for (kind, name) in [
            (EffectKind::Poses, "poses"),
            (EffectKind::Ar, "ar"),
            (EffectKind::Filters, "filters"),
        ] {
            mark_new(&e);
            e.invoke_open(kind);
            snap(name)?;
        }
        e.set_error("Không thể tải danh sách. Hãy kiểm tra kết nối mạng.".into());
        snap("cached")?;
        e.set_items(Default::default());
        snap("error")?;
        e.set_error("".into());
        snap("empty")?;
        e.set_loading(true);
        snap("loading")?;
        e.set_loading(false);
        e.invoke_close();
        b.set_screen(Screen::Editor);
        b.set_shots(model((0..4).map(|n| ShotInfo {
            image: art::landscape(200, 150, n),
            ready: true,
        })));
        mark_new(&e);
        key(ui, "2");
        platform::update_timers_and_animations();
        ui.window().take_snapshot()?;
        pointer(
            ui,
            w as f32 - 36.,
            if w == 1100 { 154. } else { 158. },
            true,
        );
        pointer(ui, 10., 10., false);
        snap("editor")?;
        slint::select_bundled_translation("en")?;
        let ar = b.get_ar_items();
        b.set_ar_items(model(ar.iter().enumerate().map(|(i, mut item)| {
            item.name = format!("Flower {}", i + 1).into();
            item
        })));
        ui.global::<Config>().set_language(1);
        e.invoke_open(EffectKind::Filters);
        snap("filters-en")?;
        e.invoke_close();
        b.set_ar_items(ar);
        slint::select_bundled_translation("")?;
        ui.global::<Config>().set_language(0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn fixture() -> AppWindow {
        let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
        let ui = AppWindow::new().unwrap();
        slint::select_bundled_translation("").unwrap();
        populate(&ui.global::<Booth>());
        wire_preview_shortcuts(&ui);
        wire(&ui);
        ui.show().unwrap();
        win.set_size(PhysicalSize::new(1100, 700));
        draw(&ui);
        ui
    }

    fn draw(ui: &AppWindow) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap()
    }

    fn press(ui: &AppWindow, k: Key) {
        key(ui, &slint::SharedString::from(k));
    }

    #[test]
    fn pinned_buttons_and_badges() {
        let ui = fixture();
        let b = ui.global::<Booth>();
        let e = ui.global::<Effects>();
        let badge = |x: usize, y: usize| {
            let pixel = draw(&ui).as_slice()[y * 1100 + x];
            pixel.r > 240 && pixel.g < 80 && pixel.b < 70
        };
        for (shortcut, kind, x, y) in [
            ("2", EffectKind::Filters, 882, 586),
            ("5", EffectKind::Ar, 1035, 662),
            ("6", EffectKind::Poses, 1086, 662),
        ] {
            key(&ui, shortcut);
            draw(&ui);
            mark_new(&e);
            assert!(badge(x, 61), "{kind:?} tab");
            assert!(badge(1073, y), "{kind:?} add");
            b.set_capturing(true);
            assert!(!badge(1073, y));
            pointer(&ui, 940., y as f32, true);
            assert!(!e.get_is_open());
            b.set_capturing(false);
            draw(&ui);
            pointer(&ui, 940., y as f32, true);
            draw(&ui);
            assert!(e.get_is_open());
            assert_eq!(e.get_kind(), kind);
            for (tab, cx) in [
                (EffectKind::Filters, 484),
                (EffectKind::Ar, 596),
                (EffectKind::Poses, 708),
            ] {
                assert_eq!(badge(cx, 98), tab != kind);
            }
            press(&ui, Key::Escape);
            assert!(!e.get_is_open());
            assert!(!badge(x, 61));
            assert!(!badge(1073, y));
        }
        b.set_screen(Screen::Editor);
        mark_new(&e);
        draw(&ui);
        key(&ui, "2");
        draw(&ui);
        assert!(badge(919, 142) && badge(1082, 142));
        for (x, y, kind) in [
            (865., 594., EffectKind::Filters),
            (1060., 670., EffectKind::Ar),
        ] {
            pointer(&ui, x, 154., true);
            draw(&ui);
            pointer(&ui, 940., y, true);
            draw(&ui);
            assert!(e.get_is_open(), "{kind:?} in editor");
            assert_eq!(e.get_kind(), kind);
            pointer(&ui, 934., 108., true);
            draw(&ui);
            assert!(!e.get_is_open());
        }
    }

    #[test]
    fn modal_focus_and_shortcuts() {
        let ui = fixture();
        let b = ui.global::<Booth>();
        let e = ui.global::<Effects>();
        let shots = Rc::new(Cell::new(0));
        let count = shots.clone();
        b.on_start_capture(move || count.set(count.get() + 1));
        let weak = ui.as_weak();
        b.on_cancel_exit(move || weak.unwrap().global::<Booth>().set_exit_asking(false));
        key(&ui, "2");
        draw(&ui);
        pointer(&ui, 940., 594., true);
        draw(&ui);
        assert!(e.get_is_open());
        key(&ui, " ");
        key(&ui, "6");
        press(&ui, Key::F3);
        assert_eq!(shots.get(), 0);
        assert!(!b.get_show_stats());
        press(&ui, Key::Tab);
        press(&ui, Key::Tab);
        press(&ui, Key::Return);
        draw(&ui);
        assert_eq!(e.get_kind(), EffectKind::Ar);
        b.set_exit_asking(true);
        draw(&ui);
        press(&ui, Key::Escape);
        draw(&ui);
        assert!(!b.get_exit_asking());
        assert!(e.get_is_open());
        press(&ui, Key::Backtab);
        press(&ui, Key::Return);
        draw(&ui);
        assert!(!e.get_is_open());
        key(&ui, " ");
        assert_eq!(shots.get(), 1);
        pointer(&ui, 940., 594., true);
        draw(&ui);
        assert!(
            e.get_is_open(),
            "6 must not change the underlying filters tab"
        );
        pointer(&ui, 390., 656., true);
        draw(&ui);
        assert!(!e.get_is_open());
        assert_eq!(shots.get(), 1, "outside click must not reach the shutter");
    }

    #[test]
    fn effect_actions_and_retry() {
        let ui = fixture();
        let e = ui.global::<Effects>();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let downloads = calls.clone();
        e.on_download(move |id| downloads.borrow_mut().push(format!("download {id}")));
        let uses = calls.clone();
        e.on_use(move |id| uses.borrow_mut().push(format!("use {id}")));
        let removals = calls.clone();
        e.on_remove(move |id| removals.borrow_mut().push(format!("remove {id}")));
        let retries = calls.clone();
        e.on_retry(move || retries.borrow_mut().push("retry".into()));
        e.invoke_open(EffectKind::Filters);
        draw(&ui);
        for _ in 0..4 {
            press(&ui, Key::Tab);
        }
        press(&ui, Key::Return);
        assert_eq!(*calls.borrow(), ["download effect-0"]);
        calls.borrow_mut().clear();
        for (x, y) in [
            (279., 340.),
            (540., 340.),
            (798., 340.),
            (914., 340.),
            (215., 576.),
            (325., 576.),
            (380., 576.),
            (550., 576.),
        ] {
            pointer(&ui, x, y, true);
        }
        assert_eq!(
            *calls.borrow(),
            [
                "download effect-0",
                "use effect-2",
                "remove effect-2",
                "download effect-3",
                "use effect-3",
                "remove effect-3",
            ]
        );
        e.set_error("Lỗi kết nối".into());
        draw(&ui);
        pointer(&ui, 900., 168., true);
        e.set_items(Default::default());
        draw(&ui);
        pointer(&ui, 550., 420., true);
        assert_eq!(calls.borrow()[6..], ["retry", "retry"]);
    }

    #[test]
    fn scroll_survives_row_updates_and_resets_on_kind_change() {
        let ui = fixture();
        let e = ui.global::<Effects>();
        e.invoke_open(EffectKind::Ar);
        draw(&ui);
        let sample = || draw(&ui).as_slice()[215 * 1100..225 * 1100].to_vec();
        let first = sample();
        for _ in 0..4 {
            press(&ui, Key::Tab);
        }
        ui.window().dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(670., 540.),
            delta_x: 0.,
            delta_y: -472.,
        });
        draw(&ui);
        std::thread::sleep(std::time::Duration::from_millis(250));
        let scrolled = sample();
        assert!(scrolled != first, "the list should scroll");
        let items = e.get_items();
        let mut item = items.row_data(6).unwrap();
        item.state = EffectState::Installed;
        items.set_row_data(6, item);
        assert!(
            sample() == scrolled,
            "a status change must keep the scroll offset"
        );
        press(&ui, Key::Home);
        draw(&ui);
        assert!(
            sample() == first,
            "focus survives recycling the focused row"
        );
        press(&ui, Key::PageDown);
        draw(&ui);
        assert!(sample() != first);
        pointer(&ui, 659., 108., true);
        draw(&ui);
        pointer(&ui, 550., 108., true);
        draw(&ui);
        assert_eq!(e.get_kind(), EffectKind::Ar);
        assert!(
            sample() == first,
            "switching categories returns to the first row"
        );
    }
}
