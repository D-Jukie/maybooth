use super::*;
use std::{cell::Cell, collections::BTreeMap, fs};

fn quoted(source: &str) -> (&str, &str) {
    let contents = source.strip_prefix('"').unwrap();
    let mut escaped = false;
    for (i, ch) in contents.char_indices() {
        if !escaped && ch == '"' {
            return (&contents[..i], &contents[i + 1..]);
        }
        escaped = !escaped && ch == '\\';
    }
    panic!("unterminated string in {source:?}");
}

fn slint_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(slint_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "slint") {
            files.push(path);
        }
    }
    files
}

fn has_vietnamese_diacritics(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(ch, 'Ạ'..='ỹ' | '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0303}' | '\u{0306}' | '\u{0309}' | '\u{031b}' | '\u{0323}')
            || "àáâãèéêìíòóôõùúýăđĩũơưÀÁÂÃÈÉÊÌÍÒÓÔÕÙÚÝĂĐĨŨƠƯ".contains(ch)
    })
}

#[test]
fn english_catalog_covers_slint_strings() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/ui");
    let source = fs::read_to_string(ui.join("lang/en/LC_MESSAGES/photobooth.po")).unwrap();
    let mut catalog = BTreeMap::new();
    for entry in source.split("\n\n") {
        let mut id = String::new();
        let mut translation = String::new();
        let mut field = &mut id;
        for line in entry.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("msgid ") {
                field = &mut id;
                field.push_str(quoted(value).0);
            } else if let Some(value) = line.strip_prefix("msgstr ") {
                field = &mut translation;
                field.push_str(quoted(value).0);
            } else if line.starts_with('"') {
                field.push_str(quoted(line).0);
            } else {
                assert!(line.is_empty() || line.starts_with('#'), "unexpected PO field {line:?}");
            }
        }
        if !id.is_empty() {
            assert!(!translation.trim().is_empty(), "missing English for {id:?}");
            assert_eq!(
                id.matches("{}").count(),
                translation.matches("{}").count(),
                "placeholder mismatch for {id:?}"
            );
            assert!(!catalog.contains_key(&id), "duplicate msgid {id:?}");
            catalog.insert(id, translation);
        }
    }

    for file in slint_files(&ui) {
        let source = fs::read_to_string(&file).unwrap();
        let mut rest = source.as_str();
        while !rest.is_empty() {
            rest = rest.trim_start();
            if let Some(comment) = rest.strip_prefix("//") {
                rest = comment.split_once('\n').map_or("", |(_, tail)| tail);
            } else if let Some(comment) = rest.strip_prefix("/*") {
                rest = comment.split_once("*/").unwrap().1;
            } else if let Some(translation) = rest.strip_prefix("@tr").and_then(|s| s.trim_start().strip_prefix('(')) {
                let (key, tail) = quoted(translation.trim_start());
                assert!(catalog.contains_key(key), "{} has no English for {key:?}", file.display());
                rest = tail;
            } else if rest.starts_with('"') {
                let (literal, tail) = quoted(rest);
                assert!(
                    literal == "Mây Booth" || !has_vietnamese_diacritics(literal),
                    "{} contains untranslated {literal:?}",
                    file.display()
                );
                rest = tail;
            } else if let Some(ch) = rest.chars().next() {
                rest = &rest[ch.len_utf8()..];
            }
        }
    }
}

fn drag(ui: &AppWindow, start: (f32, f32), end: (f32, f32)) {
    let button = PointerEventButton::Left;
    let pos = |(x, y)| LogicalPosition::new(x, y);
    let send = |e| ui.window().dispatch_event(e);
    send(WindowEvent::PointerMoved {
        position: pos(start),
    });
    send(WindowEvent::PointerPressed {
        position: pos(start),
        button,
    });
    send(WindowEvent::PointerMoved { position: pos(end) });
    send(WindowEvent::PointerReleased {
        position: pos(end),
        button,
    });
}

#[test]
fn settings_keyboard_and_confirmation() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    populate(&b);
    wire_preview_shortcuts(&ui);
    populate_settings(&ui, true);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    let press = |k| key(&ui, &slint::SharedString::from(k));
    let click = |x, y| drag(&ui, (x, y), (x, y));
    let shortcut = || {
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
        key(&ui, ",");
        ui.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
    };
    let weak = ui.as_weak();
    c.on_open_settings(move || weak.unwrap().global::<Booth>().set_screen(Screen::Settings));
    let weak = ui.as_weak();
    c.on_close_settings(move || weak.unwrap().global::<Booth>().set_screen(Screen::Booth));
    let resets = Rc::new(Cell::new(0));
    let count = resets.clone();
    c.on_reset_all(move || count.set(count.get() + 1));
    let mode = Rc::new(Cell::new(-1));
    let selected = mode.clone();
    b.on_select_camera_mode(move |index| selected.set(index));
    let rotations = Rc::new(Cell::new(0));
    let count = rotations.clone();
    b.on_rotate_camera(move || count.set(count.get() + 1));
    draw();

    b.set_capturing(true);
    shortcut();
    assert_eq!(b.get_screen(), Screen::Booth);
    b.set_capturing(false);
    shortcut();
    draw();
    assert_eq!(b.get_screen(), Screen::Settings);
    click(920., 245.);
    draw();
    press(Key::Escape);
    assert_eq!(b.get_screen(), Screen::Settings, "Escape must dismiss the confirmation first");
    assert_eq!(resets.get(), 0);
    click(920., 245.);
    draw();
    press(Key::Tab);
    press(Key::Return);
    assert_eq!(resets.get(), 1);
    assert_eq!(b.get_screen(), Screen::Settings);

    c.set_page(SettingsPage::Camera);
    draw();
    click(945., 530.);
    assert_eq!(rotations.get(), 1, "rotation is available in Camera settings");
    click(855., 419.);
    draw();
    press(Key::Escape);
    assert_eq!(b.get_screen(), Screen::Settings, "Escape must close the picker first");
    click(855., 419.);
    press(Key::UpArrow);
    press(Key::Return);
    assert_eq!(mode.get(), 59, "the last of 60 modes is reachable by keyboard");
    press(Key::Escape);
    assert_eq!(b.get_screen(), Screen::Booth);
    ui.hide().unwrap();
}

#[test]
fn settings_hover_only_on_rows_that_toggle() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    populate(&b);
    populate_settings(&ui, true);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    b.set_screen(Screen::Settings);
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap()
    };
    for (page, x, y, left, right, lit) in [
        (SettingsPage::Capture, 740, 178, 332, 995, false),
        (SettingsPage::Capture, 960, 230, 332, 995, true),
        (SettingsPage::Capture, 740, 280, 332, 995, true),
        (SettingsPage::Capture, 740, 332, 332, 995, true),
        (SettingsPage::Camera, 850, 370, 311, 1017, false),
        (SettingsPage::Camera, 945, 530, 311, 1017, false),
    ] {
        c.set_page(page);
        pointer(&ui, 250., 70., false);
        draw();
        std::thread::sleep(std::time::Duration::from_millis(140));
        let before = draw();
        pointer(&ui, x as f32, y as f32, false);
        draw();
        std::thread::sleep(std::time::Duration::from_millis(140));
        let after = draw();
        for margin in [left, right] {
            let index = 4 * (y * 1100 + margin);
            let changed = before.as_bytes()[index..index + 3] != after.as_bytes()[index..index + 3];
            assert_eq!(changed, lit, "{page:?} at y={y}, card margin x={margin}");
        }
    }
    ui.hide().unwrap();
}

#[test]
fn record_shortcut_and_prioritize_exit_dialog() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    populate(&b);
    populate_settings(&ui, true);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    let press = |k| key(&ui, &slint::SharedString::from(k));
    let customized = Rc::new(Cell::new(false));
    let chosen = customized.clone();
    c.on_find_shortcut(move |screen, key, ctrl, alt, shift, early| {
        if chosen.get() && matches!(screen, Screen::Booth | Screen::Editor) {
            if key == "k" && !ctrl && !alt && !shift && !early {
                return "settings".into();
            }
            if key == "," && ctrl { return "".into(); }
        }
        default_shortcut(screen, &key, ctrl, alt, shift, early).into()
    });
    let weak = ui.as_weak();
    c.on_assign_shortcut(move |text, _, _, _| {
        let ui = weak.unwrap();
        let c = ui.global::<Config>();
        assert_eq!(c.get_recording(), "settings");
        if text == slint::SharedString::from(Key::F3) {
            c.set_shortcut_error("F3 is already used".into());
        } else if text == "k" {
            customized.set(true);
            c.set_recording("".into());
            c.set_shortcut_error("".into());
            c.set_settings_keys("K".into());
        }
    });
    let weak = ui.as_weak();
    c.on_open_settings(move || weak.unwrap().global::<Booth>().set_screen(Screen::Settings));
    let weak = ui.as_weak();
    b.on_cancel_exit(move || weak.unwrap().global::<Booth>().set_exit_asking(false));
    let confirmed = Rc::new(Cell::new(false));
    let saved = confirmed.clone();
    b.on_confirm_exit(move || saved.set(true));
    let reset = Rc::new(Cell::new(false));
    let track = reset.clone();
    c.on_reset_all(move || track.set(true));

    b.set_screen(Screen::Settings);
    c.set_page(SettingsPage::Shortcuts);
    draw();
    pointer(&ui, 865., 178., true);
    draw();
    assert_eq!(c.get_recording(), "settings");
    press(Key::F3);
    assert_eq!(c.get_shortcut_error(), "F3 is already used");
    assert!(!b.get_show_stats(), "recording consumes the existing shortcut");
    press(Key::Escape);
    assert_eq!(c.get_recording(), "");
    assert_eq!(c.get_shortcut_error(), "");
    pointer(&ui, 865., 178., true);
    draw();
    pointer(&ui, 430., 90., true);
    assert_eq!(c.get_recording(), "", "clicking outside cancels recording");
    pointer(&ui, 865., 178., true);
    draw();
    key(&ui, "k");
    assert_eq!(c.get_settings_keys(), "K");
    b.set_screen(Screen::Booth);
    draw();
    key(&ui, "k");
    assert_eq!(b.get_screen(), Screen::Settings);

    c.set_page(SettingsPage::General);
    draw();
    pointer(&ui, 920., 245., true);
    draw();
    b.set_exit_asking(true);
    b.set_loading(true);
    draw();
    press(Key::Escape);
    assert!(b.get_exit_asking(), "loading blocks keys even over the exit dialog");
    b.set_loading(false);
    draw();
    std::thread::sleep(std::time::Duration::from_millis(270));
    draw();
    press(Key::Escape);
    assert!(!b.get_exit_asking());
    draw();
    press(Key::Tab);
    press(Key::Return);
    assert!(reset.get(), "the reset confirmation remains open below the exit confirmation");
    b.set_exit_asking(true);
    draw();
    press(Key::Return);
    assert!(!b.get_exit_asking(), "'Stay' is focused by default");
    b.set_exit_asking(true);
    draw();
    press(Key::Tab);
    press(Key::Return);
    assert!(confirmed.get());
    ui.hide().unwrap();
}

#[test]
fn exit_dialog_actions_and_keyboard_navigation() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    populate(&b);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    let press = |k| key(&ui, &slint::SharedString::from(k));
    let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
    let weak = ui.as_weak();
    let stayed = calls.clone();
    b.on_cancel_exit(move || {
        stayed.borrow_mut().push("stay");
        weak.unwrap().global::<Booth>().set_exit_asking(false);
    });
    let weak = ui.as_weak();
    let quit = calls.clone();
    b.on_confirm_exit(move || {
        quit.borrow_mut().push("quit");
        weak.unwrap().global::<Booth>().set_exit_asking(false);
    });
    let weak = ui.as_weak();
    let saved = calls.clone();
    b.on_save_and_exit(move || {
        saved.borrow_mut().push("save");
        weak.unwrap().global::<Booth>().set_exit_saving(true);
    });
    let open = || {
        b.set_exit_asking(true);
        draw();
    };
    draw();

    open();
    press(Key::Return);
    open();
    press(Key::Escape);
    open();
    press(Key::Tab);
    press(Key::Return);
    assert_eq!(*calls.borrow(), ["stay", "stay", "quit"]);

    calls.borrow_mut().clear();
    b.set_exit_unsaved(true);
    open();
    press(Key::Escape);
    open();
    press(Key::Tab);
    press(Key::Tab);
    press(Key::Return);
    open();
    press(Key::DownArrow);
    press(Key::Return);
    open();
    press(Key::Return);
    draw();
    assert!(b.get_exit_saving());
    assert_eq!(*calls.borrow(), ["stay", "stay", "quit", "save"]);

    press(Key::Escape);
    press(Key::Tab);
    press(Key::Return);
    std::thread::sleep(std::time::Duration::from_millis(200));
    draw();
    for y in [405., 457., 509.] {
        pointer(&ui, 550., y, true);
    }
    assert!(b.get_exit_asking());
    assert_eq!(*calls.borrow(), ["stay", "stay", "quit", "save"]);
    b.set_exit_saving(false);
    draw();
    press(Key::UpArrow);
    press(Key::Return);
    assert_eq!(calls.borrow().last(), Some(&"stay"));

    calls.borrow_mut().clear();
    ui.global::<Config>().set_update_version("1.4.0".into());
    b.set_exit_updating(true);
    open();
    press(Key::Escape);
    open();
    press(Key::Tab);
    press(Key::Return);
    open();
    press(Key::Return);
    draw();
    press(Key::Escape);
    assert_eq!(*calls.borrow(), ["stay", "quit", "save"]);
    assert!(b.get_exit_asking() && b.get_exit_saving());
    ui.hide().unwrap();
}

#[test]
fn update_badges_track_available_version_without_moving_controls() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    populate(&b);
    populate_settings(&ui, true);
    populate_update(&c, true);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let pixel = |x: usize, y: usize| {
        platform::update_timers_and_animations();
        let image = ui.window().take_snapshot().unwrap();
        let index = 4 * (y * 1100 + x);
        image.as_bytes()[index..index + 3].to_vec()
    };
    c.set_page(SettingsPage::About);
    for (screen, x, y) in [
        (Screen::Booth, 1075, 15),
        (Screen::Editor, 1075, 15),
        (Screen::Settings, 41, 341),
    ] {
        b.set_screen(screen);
        c.set_has_update(false);
        let without_badge = pixel(x, y);
        c.set_has_update(true);
        c.set_update_state(UpdateState::Downloading);
        assert_ne!(pixel(x, y), without_badge, "{screen:?} should show the update badge");
        c.set_update_state(UpdateState::Failed);
        assert_ne!(pixel(x, y), without_badge, "a download error keeps the badge visible");
        c.set_has_update(false);
        assert_eq!(pixel(x, y), without_badge, "clearing the update restores the same control");
    }
    ui.hide().unwrap();
}

#[test]
fn update_states_route_actions_and_lock_when_busy() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    populate(&b);
    populate_settings(&ui, true);
    populate_update(&c, true);
    // Supply the longest release note list while checking that its primary action stays visible.
    c.set_update_notes(model((1..=8).map(|n| format!(
        "Change {n}: Keep working with a large photo library while the app loads thumbnails and updates the preview in the background."
    ).into())));
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let actions = Rc::new(std::cell::RefCell::new(Vec::new()));
    let calls = actions.clone();
    c.on_check_update(move || calls.borrow_mut().push("check"));
    let calls = actions.clone();
    c.on_download_update(move || calls.borrow_mut().push("download"));
    let calls = actions.clone();
    c.on_cancel_download(move || calls.borrow_mut().push("cancel"));
    let calls = actions.clone();
    c.on_install_update(move || calls.borrow_mut().push("install"));
    let calls = actions.clone();
    let weak = ui.as_weak();
    c.on_toggle_update_auto(move || {
        calls.borrow_mut().push("auto");
        let ui = weak.unwrap();
        let config = ui.global::<Config>();
        config.set_update_auto(!config.get_update_auto());
    });
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap()
    };
    b.set_screen(Screen::Settings);
    c.set_page(SettingsPage::About);
    c.set_update_error("The download was interrupted. Check your connection.".into());
    for (state, has_update, expected) in [
        (UpdateState::None, false, Some("check")),
        (UpdateState::Checking, false, None),
        (UpdateState::Latest, false, Some("check")),
        (UpdateState::Available, true, Some("download")),
        (UpdateState::Downloading, true, Some("cancel")),
        (UpdateState::Ready, true, Some("install")),
        (UpdateState::Installing, true, None),
        (UpdateState::Failed, true, Some("download")),
        (UpdateState::Failed, false, Some("check")),
    ] {
        actions.borrow_mut().clear();
        c.set_has_update(has_update);
        c.set_update_state(state);
        draw();
        pointer(&ui, 988., 331., true);
        assert_eq!(*actions.borrow(), expected.into_iter().collect::<Vec<_>>(), "{state:?}");
    }

    actions.borrow_mut().clear();
    c.set_update_state(UpdateState::Installing);
    draw();
    pointer(&ui, 420., 392., true);
    assert!(actions.borrow().is_empty());
    c.set_update_state(UpdateState::Latest);
    draw();
    pointer(&ui, 420., 392., true);
    assert!(!c.get_update_auto(), "clicking the text side of the switch toggles it");
    assert_eq!(*actions.borrow(), ["auto"]);
    ui.hide().unwrap();
}

#[test]
fn add_choose_and_remove_custom_backdrops() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    populate(&b);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
    let added = calls.clone();
    b.on_add_backdrops(move || added.borrow_mut().push("add".into()));
    let chosen = calls.clone();
    let weak = ui.as_weak();
    b.on_select_backdrop(move |id| {
        chosen.borrow_mut().push(format!("choose {id}"));
        let ui = weak.unwrap();
        let b = ui.global::<Booth>();
        b.set_backdrop_id(id);
        b.set_background_index(-1);
    });
    let deleted = calls.clone();
    b.on_remove_backdrop(move |id| deleted.borrow_mut().push(format!("remove {id}")));
    draw();
    key(&ui, "4");
    draw();
    pointer(&ui, 840., 314., true);
    b.set_backdrop_busy(true);
    draw();
    pointer(&ui, 840., 314., true);
    assert_eq!(*calls.borrow(), ["add"]);

    b.set_backdrop_busy(false);
    b.set_backdrops(backdrop_samples());
    draw();
    pointer(&ui, 936., 315., true);
    assert_eq!(b.get_backdrop_id(), "backdrop-0");
    assert_eq!(b.get_background_index(), -1);
    draw();
    pointer(&ui, 967., 302., true);
    assert_eq!(*calls.borrow(), ["add", "choose backdrop-0", "remove backdrop-0"]);
    ui.hide().unwrap();
}

#[test]
fn performance_check_states_and_tip_action() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    populate(&b);
    populate_settings(&ui, true);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    let weak = ui.as_weak();
    let starts = Rc::new(Cell::new(0));
    let started = starts.clone();
    c.on_start_check(move || {
        started.set(started.get() + 1);
        let ui = weak.unwrap();
        let c = ui.global::<Config>();
        c.set_check_state(CheckState::Running);
        c.set_check_step("Checking graphics…".into());
        c.set_check_progress(0.5);
    });
    let weak = ui.as_weak();
    c.on_cancel_check(move || weak.unwrap().global::<Config>().set_check_state(CheckState::None));
    let tips = Rc::new(std::cell::RefCell::new(Vec::new()));
    let applied = tips.clone();
    c.on_apply_tip(move |id| applied.borrow_mut().push(id));

    b.set_screen(Screen::Settings);
    c.set_page(SettingsPage::Performance);
    draw();
    assert_eq!(c.get_check_state(), CheckState::None);
    pointer(&ui, 934., 172., true);
    draw();
    assert_eq!(c.get_check_state(), CheckState::Running);
    assert_eq!(c.get_check_progress(), 0.5);
    pointer(&ui, 951., 172., true);
    draw();
    assert_eq!(c.get_check_state(), CheckState::None);

    system_check_sample(&c, true, true);
    c.set_check_state(CheckState::Done);
    draw();
    pointer(&ui, 950., 190., true);
    assert_eq!(starts.get(), 2, "Run again invokes the same check");
    assert_eq!(c.get_check_state(), CheckState::Running);
    c.set_check_state(CheckState::Done);
    draw();
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(670., 540.), delta_x: 0., delta_y: -92.,
    });
    draw();
    std::thread::sleep(std::time::Duration::from_millis(180));
    draw();
    pointer(&ui, 938., 587., true);
    assert_eq!(*tips.borrow(), [slint::SharedString::from("lower-mode")]);
    ui.hide().unwrap();
}

#[test]
fn library_multiple_selection() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    let b = ui.global::<Booth>();
    populate(&b);
    wire_preview_shortcuts(&ui);
    library_fixture(&b, true, &[]);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    let press = |k| key(&ui, &slint::SharedString::from(k));
    let weak = ui.as_weak();
    b.on_set_photo_selecting(move |selecting| {
        let ui = weak.unwrap();
        let booth = ui.global::<Booth>();
        booth.set_photo_selecting(selecting);
        if !selecting { booth.set_photo_selected(0); }
    });
    let weak = ui.as_weak();
    b.on_select_photo(move |uid| {
        assert_eq!(uid, 101);
        let ui = weak.unwrap();
        let b = ui.global::<Booth>();
        b.set_photo_selecting(true);
        b.set_photo_selected(1);
    });
    let weak = ui.as_weak();
    b.on_select_photo_range(move |uid| {
        assert_eq!(uid, 102);
        weak.unwrap().global::<Booth>().set_photo_selected(2);
    });
    b.on_open_photo(|_| panic!("selection must not open the lightbox"));
    let days = Rc::new(std::cell::RefCell::new(Vec::new()));
    let clicked_days = days.clone();
    b.on_select_photo_day(move |day| clicked_days.borrow_mut().push(day));
    let weak = ui.as_weak();
    b.on_select_all_photos(move || weak.unwrap().global::<Booth>().set_photo_selected(12));
    let deleted = Rc::new(Cell::new(0));
    let count = deleted.clone();
    b.on_delete_selected_photos(move || count.set(count.get() + 1));
    let closed = Rc::new(Cell::new(0));
    let count = closed.clone();
    b.on_close_library(move || count.set(count.get() + 1));

    b.set_screen(Screen::Library);
    draw();
    pointer(&ui, 53., 179., false);
    draw();
    pointer(&ui, 53., 179., true);
    assert!(b.get_photo_selecting(), "the circle on a hovered tile starts selection");
    assert_eq!(b.get_photo_selected(), 1);
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Shift.into() });
    pointer(&ui, 392., 237., true);
    ui.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Shift.into() });
    assert_eq!(b.get_photo_selected(), 2);
    draw();
    pointer(&ui, 772., 75., true);
    draw();
    pointer(&ui, 800., 125., true);
    pointer(&ui, 800., 167., true);
    assert_eq!(*days.borrow(), [0, 1], "choosing a day keeps the menu open");
    press(Key::Escape);
    assert!(b.get_photo_selecting());
    press(Key::Escape);
    assert!(!b.get_photo_selecting());
    assert_eq!(closed.get(), 0);
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
    key(&ui, "a");
    ui.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
    assert!(b.get_photo_selecting());
    assert_eq!(b.get_photo_selected(), 12);
    press(Key::Delete);
    draw();
    press(Key::Escape);
    assert_eq!(deleted.get(), 0);
    assert!(b.get_photo_selecting());
    press(Key::Delete);
    draw();
    press(Key::Tab);
    press(Key::Return);
    assert_eq!(deleted.get(), 1);
    press(Key::Escape);
    press(Key::Escape);
    assert_eq!(closed.get(), 1);
    ui.hide().unwrap();
}

// Exercise the real Slint focus tree and pointer hit targets at the reference size.
#[test]
fn controls_and_sticker_geometry() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    slint::select_bundled_translation("").unwrap();
    let b = ui.global::<Booth>();
    populate(&b);
    wire_preview_shortcuts(&ui);
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1280, 800));
    let draw = || {
        platform::update_timers_and_animations();
        let _ = ui.window().take_snapshot().unwrap();
    };
    draw();
    let calls = Rc::new(Cell::new(0));
    macro_rules! track {
        ($cb:ident,$flag:expr) => {{
            let c = calls.clone();
            b.$cb(move || c.set(c.get() | $flag));
        }};
    }
    track!(on_start_capture, 1);
    track!(on_toggle_mirror, 2);
    track!(on_cancel_capture, 4);
    track!(on_save, 8);
    key(&ui, " ");
    key(&ui, "m");
    b.set_capturing(true);
    key(&ui, &slint::SharedString::from(Key::Escape));
    b.set_capturing(false);
    assert_eq!(calls.get(), 7);
    key(&ui, &slint::SharedString::from(Key::F3));
    assert!(b.get_show_stats());
    key(&ui, &slint::SharedString::from(Key::F3));
    assert!(!b.get_show_stats());
    let level = Rc::new(Cell::new(-1.0));
    let l = level.clone();
    b.on_set_param(move |_, v| l.set(v));
    drag(&ui, (1050., 391.), (1190., 391.));
    assert!(level.get() > 70., "slider {}", level.get());
    drag(&ui, (1190., 391.), (1190., 391.));
    drag(&ui, (1190., 391.), (1190., 391.));
    assert_eq!(level.get(), 0.0, "double-click resets to default");
    for (x, t) in [(728., 0), (788., 3), (848., 5), (908., 10)] {
        drag(&ui, (x, 756.), (x, 756.));
        assert_eq!(b.get_timer_seconds(), t);
    }
    let compare = Rc::new(Cell::new(0));
    let c = compare.clone();
    b.on_set_compare(move |v| c.set(2 * c.get() + i32::from(v)));
    drag(&ui, (855., 620.), (855., 620.));
    platform::update_timers_and_animations();
    assert_eq!(compare.get(), 2, "compare must press and release");
    let click = |x, y| drag(&ui, (x, y), (x, y));
    let style = Rc::new(Cell::new(-1));
    let selected = style.clone();
    b.on_select_makeup_style(move |i| selected.set(i));
    click(1125., 247.);
    assert_eq!(style.get(), 2);
    track!(on_toggle_pose, 32);
    track!(on_previous_pose, 64);
    track!(on_next_pose, 128);
    click(87., 620.);
    assert_eq!(calls.get(), 7 | 32);
    b.set_pose_on(true);
    key(&ui, "6");
    draw();
    click(276., 97.);
    click(684., 97.);
    assert_eq!(calls.get(), 7 | 32 | 64 | 128);
    let picked_pose = Rc::new(Cell::new(false));
    let picked = picked_pose.clone();
    b.on_select_pose(move |id| picked.set(id == "pair-1"));
    click(1190., 262.);
    assert!(picked_pose.get(), "6 opens the pose gallery");
    calls.set(7);

    let transformed = Rc::new(Cell::new((0, 0., 0., 0., 0.)));
    let temp = transformed.clone();
    b.on_transform_sticker(move |id, x, y, s, a| temp.set((id, x, y, s, a)));
    b.set_screen(Screen::Editor);
    b.set_placed(model([PlacedSticker {
        uid: 7,
        image: art::flower(0),
        x: 0.5,
        y: 0.5,
        size: 0.32,
        rotation: 0.,
        ratio: 1.,
    }]));
    draw();
    drag(&ui, (514., 424.), (537., 460.));
    let (id, x, y, _, _) = transformed.get();
    assert_eq!(id, 7);
    assert!(
        (x - 0.598).abs() < 0.005 && (y - 0.551).abs() < 0.005,
        "{x}, {y}"
    );
    draw();
    drag(&ui, (551., 462.), (589., 424.));
    let (_, _, _, size, angle) = transformed.get();
    assert!(
        (angle + 45.).abs() < 1.5 && (size - 0.45).abs() < 0.01,
        "{size}, {angle}"
    );
    let removed = Rc::new(Cell::new(-1));
    let deleted = removed.clone();
    b.on_remove_sticker(move |id| deleted.set(id));
    key(&ui, &slint::SharedString::from(Key::Delete));
    assert_eq!(removed.get(), 7);
    assert_eq!(b.get_selected_sticker(), -1);
    key(&ui, "2");
    draw();
    click(990., 300.);
    assert_eq!(style.get(), 0, "editor shares the makeup callback");
    b.set_reprocessing(true);
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&ui, "s");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(calls.get(), 7, "do not save stale images");
    b.set_reprocessing(false);
    key(&ui, "4");
    draw();
    drag(&ui, (1030., 190.), (1030., 190.));
    b.set_selected_sticker(7);
    key(&ui, "1");
    key(&ui, " ");
    assert!(b.get_caption().contains('1'));
    key(&ui, &slint::SharedString::from(Key::Delete));
    assert_eq!(
        b.get_selected_sticker(),
        7,
        "Delete in the caption must edit text"
    );
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&ui, "s");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(calls.get(), 15);

    // The toast overlays this sticker at the top of the print. Clicks must pass through.
    b.set_using_still(true);
    b.set_show_stats(true);
    b.set_selected_sticker(-1);
    b.set_placed(model([PlacedSticker {
        uid: 8,
        image: art::flower(1),
        x: 0.5,
        y: 0.03,
        size: 0.2,
        rotation: 0.,
        ratio: 1.,
    }]));
    b.set_toast("Đã sao chép ảnh".into());
    draw();
    std::thread::sleep(std::time::Duration::from_millis(260));
    draw();
    drag(&ui, (514., 93.), (514., 93.));
    assert_eq!(b.get_selected_sticker(), 8);

    let slot = Rc::new(Cell::new(-1));
    let picked = slot.clone();
    b.on_retake_shot(move |i| picked.set(i));
    b.set_shots(model([ShotInfo {
        image: art::landscape(200, 150, 0),
        ready: true,
    }]));
    draw();
    drag(&ui, (44., 140.), (44., 140.));
    assert_eq!(slot.get(), 0);

    // ---- Auto-tone Switch in tab Màu (Booth) ----
    b.set_toast("".into());
    b.set_show_stats(false);
    b.set_using_still(false);
    b.set_screen(Screen::Booth);
    key(&ui, "3");
    b.set_auto_tone(true);
    draw();

    let auto_tone_toggled = Rc::new(Cell::new(0));
    let at = auto_tone_toggled.clone();
    b.on_toggle_auto_tone(move || at.set(at.get() + 1));
    // Clicking the Switch row at top of tab Màu (right panel x = 960..1280, y ≈ 158) toggles once.
    click(1060., 158.);
    assert_eq!(
        auto_tone_toggled.get(),
        1,
        "clicking auto-tone switch row calls toggle-auto-tone once"
    );
    // Hiding auto_env when auto-tone is off should not panic or break layout.
    b.set_auto_tone(false);
    draw();
    b.set_auto_tone(true);
    key(&ui, "1");
    draw();

    // ---- Flash & OK-gesture icon-only toggles on Booth & "Ảnh đã chụp" header buttons ----
    let flash_toggled = Rc::new(Cell::new(0));
    let ft = flash_toggled.clone();
    b.on_toggle_flash(move || ft.set(ft.get() + 1));
    let gesture_toggled = Rc::new(Cell::new(0));
    let gt = gesture_toggled.clone();
    b.on_toggle_gesture(move || gt.set(gt.get() + 1));
    // Progress bar spans y = 656..712; Flash is x = 896..936 (center 916), Gesture is 8px left: x = 848..888 (center 868).
    b.set_timer_seconds(3);
    b.set_using_still(false);
    draw();
    click(916., 684.);
    assert_eq!(flash_toggled.get(), 1, "flash icon button toggles flash");
    click(868., 684.);
    assert_eq!(gesture_toggled.get(), 1, "gesture icon button calls toggle-gesture once");
    b.set_capturing(true);
    draw();
    click(916., 684.);
    assert_eq!(flash_toggled.get(), 1, "flash button disabled while capturing");
    click(868., 684.);
    assert_eq!(gesture_toggled.get(), 1, "gesture button disabled while capturing");

    let lib_opened = Rc::new(Cell::new(0));
    let lo = lib_opened.clone();
    b.on_open_library(move || lo.set(lo.get() + 1));
    // "Ảnh đã chụp" in Booth header is to the left of "Số đo" on the right side (y = 24).
    click(1110., 24.);
    assert_eq!(lib_opened.get(), 0, "library button disabled while capturing");
    b.set_capturing(false);
    // Gesture button disappears completely when timer == 0 or using-still; Flash stays in place.
    b.set_timer_seconds(0);
    draw();
    click(868., 684.);
    assert_eq!(gesture_toggled.get(), 1, "gesture button absent when timer == 0");
    click(916., 684.);
    assert_eq!(flash_toggled.get(), 2, "flash button stays in place when timer == 0");
    b.set_timer_seconds(3);
    b.set_using_still(true);
    draw();
    click(868., 684.);
    assert_eq!(gesture_toggled.get(), 1, "gesture button absent when using-still");
    b.set_using_still(false);
    draw();
    click(868., 684.);
    assert_eq!(gesture_toggled.get(), 2, "gesture button reappears when timer > 0 and live");
    click(1110., 24.);
    assert_eq!(lib_opened.get(), 1, "library button opens from booth");

    // In Editor: verify "Ảnh đã chụp" header button + keyboard Tab/Space on Auto-Tone Switch in Chỉnh ảnh -> Màu.
    b.set_screen(Screen::Editor);
    draw();
    click(935., 24.);
    assert_eq!(lib_opened.get(), 2, "library button opens from editor");
    key(&ui, "2"); // Chỉnh ảnh tab in Editor
    draw();
    // Sub-tab "Màu" is the 3rd of 5 tools in the right panel (x = 940..1280, y ≈ 154).
    click(1110., 154.);
    draw();
    for _ in 0..30 {
        key(&ui, &slint::SharedString::from(Key::Tab));
        key(&ui, " ");
        if auto_tone_toggled.get() == 2 {
            break;
        }
    }
    assert_eq!(
        auto_tone_toggled.get(),
        2,
        "keyboard Space on focused auto-tone switch calls toggle-auto-tone once"
    );

    // ---- Library screen: columns, thumbs, sort dropdown, hover delete, confirm dialog, lightbox ----
    let groups = Rc::new(sample_photo_groups());
    let reported_cols = Rc::new(Cell::new(0));
    let cols_calls = Rc::new(Cell::new(0));
    let rc_cols = reported_cols.clone();
    let rc_calls = cols_calls.clone();
    let ui_weak = ui.as_weak();
    let g_cb = groups.clone();
    b.on_set_photo_columns(move |c| {
        rc_cols.set(c);
        rc_calls.set(rc_calls.get() + 1);
        if let Some(u) = ui_weak.upgrade() {
            u.global::<Booth>()
                .set_photo_rows(build_photo_rows(&g_cb, c.max(1) as usize));
        }
    });
    let thumb_uids = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tu = thumb_uids.clone();
    b.on_need_photo_thumb(move |uid| tu.borrow_mut().push(uid));

    b.set_photo_count(12);
    b.set_photo_summary("12 ảnh · 51,1 MB".into());
    b.set_photo_scanning(false);
    b.set_screen(Screen::Library);
    draw();
    assert_eq!(reported_cols.get(), 5, "1280px library uses 5 columns");
    assert!(
        cols_calls.get() <= 2,
        "set-photo-columns must not loop: {}",
        cols_calls.get()
    );
    assert!(
        thumb_uids.borrow().contains(&101),
        "visible tiles must call need-photo-thumb"
    );

    // Resize to 1100x700 -> recalculates to 4 columns.
    win.set_size(PhysicalSize::new(1100, 700));
    draw();
    assert_eq!(reported_cols.get(), 4, "1100px library uses 4 columns");
    win.set_size(PhysicalSize::new(1280, 800));
    draw();
    assert_eq!(reported_cols.get(), 5, "back to 5 columns at 1280px");

    // Sort dropdown (Picker) opens and selects exact option via mouse and keyboard; order button toggles direction.
    let picked_sort = Rc::new(Cell::new(-1));
    let ps = picked_sort.clone();
    b.on_select_photo_sort(move |i| ps.set(i));
    let order_toggled = Rc::new(Cell::new(0));
    let ot = order_toggled.clone();
    b.on_toggle_photo_order(move || ot.set(ot.get() + 1));
    // Toolbar at y = 48..104 (center 76). Right side at 1280px:
    // [Picker 196] [8] [Order ~144] [8] [Mở thư mục ~126] [24 pad] -> Picker center ≈ 872, Order center ≈ 1050.
    click(872., 76.);
    draw();
    // Keyboard navigation inside open dropdown: Down, Down -> index 2 ("Dung lượng"), Enter selects it.
    key(&ui, &slint::SharedString::from(Key::DownArrow));
    key(&ui, &slint::SharedString::from(Key::DownArrow));
    key(&ui, &slint::SharedString::from(Key::Return));
    assert_eq!(
        picked_sort.get(),
        2,
        "sort dropdown keyboard selects option index 2"
    );
    draw();
    // Mouse selection inside open dropdown: open again and click option index 3 ("Kích thước").
    picked_sort.set(-1);
    click(872., 76.);
    draw();
    click(872., 106. + 3. * 42. + 21.);
    assert_eq!(
        picked_sort.get(),
        3,
        "sort dropdown mouse click selects option index 3"
    );
    draw();
    click(1050., 76.);
    assert_eq!(order_toggled.get(), 1, "order button toggles sort direction");

    // Clicking first photo tile opens photo 101.
    let opened_uid = Rc::new(Cell::new(-1));
    let ou = opened_uid.clone();
    b.on_open_photo(move |uid| ou.set(uid));
    click(140., 240.);
    assert_eq!(opened_uid.get(), 101, "clicking first tile opens photo 101");

    // Hovering first tile reveals the corner delete button; clicking it MUST NOT open the photo.
    let deleted_uids = Rc::new(std::cell::RefCell::new(Vec::new()));
    let du = deleted_uids.clone();
    b.on_delete_photo(move |uid| du.borrow_mut().push(uid));
    let closed_lib = Rc::new(Cell::new(0));
    let cl = closed_lib.clone();
    b.on_close_library(move || cl.set(cl.get() + 1));

    opened_uid.set(-1);
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(140., 240.),
    });
    draw();
    // First tile at 1280px: x = 24..258 (width 234), y = 150..398 (height 248).
    // Delete button is 32x32 at (tile.right - 14 - 32, tile.top + 14) => x = 212..244 (center 228), y = 164..196 (center 180).
    click(228., 180.);
    draw();
    assert_eq!(
        opened_uid.get(),
        -1,
        "clicking tile delete button must NOT open photo"
    );
    // Default focus is on "Huỷ": pressing Enter immediately cancels and does NOT delete.
    key(&ui, &slint::SharedString::from(Key::Return));
    draw();
    assert!(
        deleted_uids.borrow().is_empty(),
        "default Enter on Huỷ must not delete"
    );

    // Open delete dialog again from tile 101 -> press Esc -> cancels without deleting or closing library.
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(140., 240.),
    });
    draw();
    click(228., 180.);
    draw();
    key(&ui, &slint::SharedString::from(Key::Escape));
    draw();
    assert!(
        deleted_uids.borrow().is_empty(),
        "Esc in delete dialog must not delete"
    );
    assert_eq!(
        closed_lib.get(),
        0,
        "Esc in delete dialog must not close library"
    );

    // Open delete dialog from tile 101 -> Tab to "Xoá ảnh" -> Enter -> calls delete-photo(101) once.
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(140., 240.),
    });
    draw();
    click(228., 180.);
    draw();
    key(&ui, &slint::SharedString::from(Key::Tab));
    key(&ui, &slint::SharedString::from(Key::Return));
    draw();
    assert_eq!(
        *deleted_uids.borrow(),
        vec![101],
        "confirming calls delete-photo(101) exactly once"
    );

    // Tabbing to a photo tile and pressing Enter opens that focused photo.
    opened_uid.set(-1);
    for _ in 0..16 {
        key(&ui, &slint::SharedString::from(Key::Tab));
        key(&ui, &slint::SharedString::from(Key::Return));
        if opened_uid.get() == 101 {
            break;
        }
    }
    assert_eq!(opened_uid.get(), 101, "Enter opens focused photo tile");

    // Booth & Editor shortcuts MUST NOT fire in Library.
    calls.set(0);
    removed.set(-1);
    b.set_selected_sticker(7);
    key(&ui, " ");
    key(&ui, "m");
    key(&ui, "1");
    key(&ui, "6");
    key(&ui, &slint::SharedString::from(Key::Delete));
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&ui, "s");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(calls.get(), 0, "booth/editor shortcuts must be blocked in library");
    assert_eq!(removed.get(), -1, "Delete must not remove sticker in library");

    // Lightbox navigation, Delete key + remembered uid, and Esc layering.
    closed_lib.set(0);
    let closed_photo = Rc::new(Cell::new(0));
    let cp = closed_photo.clone();
    b.on_close_photo(move || cp.set(cp.get() + 1));
    let nav = Rc::new(Cell::new(0));
    let nav_p = nav.clone();
    b.on_previous_photo(move || nav_p.set(nav_p.get() - 1));
    let nav_n = nav.clone();
    b.on_next_photo(move || nav_n.set(nav_n.get() + 10));

    b.set_photo(groups[0].1[2].clone()); // uid 103
    b.set_photo_position(3);
    b.set_photo_view(art::strip(400, 2));
    b.set_photo_open(true);
    draw();

    key(&ui, &slint::SharedString::from(Key::RightArrow));
    key(&ui, &slint::SharedString::from(Key::LeftArrow));
    assert_eq!(nav.get(), 9, "right/left arrows navigate in lightbox");

    // Delete key opens dialog for uid 103; Esc closes ONLY dialog, not lightbox.
    deleted_uids.borrow_mut().clear();
    key(&ui, &slint::SharedString::from(Key::Delete));
    draw();
    key(&ui, &slint::SharedString::from(Key::Escape));
    draw();
    assert_eq!(closed_photo.get(), 0, "Esc on dialog must not close lightbox");
    assert!(deleted_uids.borrow().is_empty(), "Esc on dialog must not delete");

    // Delete key opens dialog for uid 103; even if Booth.photo changes to 104 before confirming,
    // confirming MUST delete remembered uid 103 exactly once!
    key(&ui, &slint::SharedString::from(Key::Delete));
    draw();
    b.set_photo(groups[0].1[3].clone()); // uid 104 while dialog is still open
    draw();
    key(&ui, &slint::SharedString::from(Key::Tab));
    key(&ui, &slint::SharedString::from(Key::Return));
    draw();
    assert_eq!(
        *deleted_uids.borrow(),
        vec![103],
        "dialog remembers uid at open time (103, not 104) and calls delete-photo once"
    );

    key(&ui, &slint::SharedString::from(Key::Escape));
    assert_eq!(closed_photo.get(), 1, "Esc closes lightbox");
    assert_eq!(closed_lib.get(), 0, "Esc in lightbox does not close library");

    b.set_photo_open(false);
    draw();
    key(&ui, &slint::SharedString::from(Key::Escape));
    assert_eq!(closed_lib.get(), 1, "Esc in library closes library");

    // Lightbox wheel scroll zoom + pan.
    b.set_photo_open(true);
    draw();
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(640., 400.),
        delta_x: 0.,
        delta_y: 120.,
    });
    draw();
    drag(&ui, (640., 400.), (680., 440.));
    draw();

    ui.hide().unwrap();
}

#[test]
fn framing_stops_on_release_focus_loss_and_hide() {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    let b = ui.global::<Booth>();
    populate(&b);
    b.set_timer_seconds(3);
    b.set_aim_available(true);
    b.set_zoom_available(true);
    let starts = Rc::new(Cell::new(0));
    let stops = Rc::new(Cell::new(0));
    let count = starts.clone();
    b.on_aim_start(move |x, y| {
        assert_eq!((x, y), (-1, 0));
        count.set(count.get() + 1);
    });
    let count = stops.clone();
    b.on_aim_stop(move || count.set(count.get() + 1));
    ui.show().unwrap();
    win.set_size(PhysicalSize::new(1100, 700));
    let send = |event| ui.window().dispatch_event(event);
    let draw = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().unwrap();
    };
    send(WindowEvent::WindowActiveChanged(true));
    draw();
    pointer(&ui, 652., 584., true);
    draw();
    let position = LogicalPosition::new(580., 412.);
    let button = PointerEventButton::Left;
    let down = || {
        send(WindowEvent::PointerMoved { position });
        send(WindowEvent::PointerPressed { position, button });
        draw();
    };
    let up = || send(WindowEvent::PointerReleased { position, button });
    down();
    assert_eq!(starts.get(), 1);
    b.set_aim_left(false);
    draw();
    up();
    assert_eq!(stops.get(), 1);
    down();
    up();
    assert_eq!(starts.get(), 1);
    b.set_aim_left(true);
    draw();
    down();
    send(WindowEvent::WindowActiveChanged(false));
    draw();
    assert_eq!(stops.get(), 2);
    up();
    send(WindowEvent::WindowActiveChanged(true));
    draw();
    for text in [" ", "\n"] {
        send(WindowEvent::KeyPressed { text: text.into() });
        assert_eq!(starts.get(), stops.get() + 1);
        send(WindowEvent::KeyReleased { text: text.into() });
        assert_eq!(starts.get(), stops.get());
    }
    down();
    b.set_aim_available(false);
    draw();
    assert_eq!(stops.get(), 5);
    up();
    b.set_aim_available(true);
    draw();
    down();
    b.set_capturing(true);
    draw();
    assert_eq!(stops.get(), 6);
    up();
    ui.hide().unwrap();
}
