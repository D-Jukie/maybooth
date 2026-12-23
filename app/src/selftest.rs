//! Chạy app theo kịch bản (PB_TEST = tệp lệnh) để kiểm thử không cần camera thật.
//! Lệnh: wait ms | still path | synth path fps | key ký_tự | set khoá giá_trị | call tên [đối số] | snap file | stats | quit
use crate::app::on_ui;
use crate::*;
use pb_engine::frame::{Frame, FramePool, PixelFormat};
use slint::platform::WindowEvent;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Hình mới cho camera giả đang chạy (lệnh swap).
static SWAP: Mutex<Option<String>> = Mutex::new(None);

pub fn start() {
    let Some(p) = std::env::var_os("PB_TEST") else { return };
    let text = std::fs::read_to_string(p).expect("đọc kịch bản");
    // Kịch bản dùng hình giả thì không đụng tới camera thật.
    if text.contains("synth") || text.contains("fake") {
        on_ui(|a| a.synthetic = true);
    }
    std::thread::spawn(move || {
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let w: Vec<String> = l.split_whitespace().map(String::from).collect();
            let arg = |i: usize| w.get(i).cloned().unwrap_or_default();
            match w[0].as_str() {
                "wait" => std::thread::sleep(Duration::from_millis(arg(1).parse().unwrap())),
                "fake" => {}
                // Đợi màn chờ tắt.
                "until-ready" => {
                    let mut busy = true;
                    let t = Instant::now();
                    while busy && t.elapsed() < Duration::from_secs(15) {
                        std::thread::sleep(Duration::from_millis(15));
                        let (tx, rx) = std::sync::mpsc::channel();
                        on_ui(move |a| { let _ = tx.send(a.window().global::<Booth>().get_loading()); });
                        busy = rx.recv().unwrap_or(false);
                    }
                    println!("vào app {} (sau {} ms từ lúc mở tiến trình)", !busy, pb_engine::uptime_ms());
                }
                "swap" => *SWAP.lock().unwrap() = Some(arg(1)),
                // until-capture ms: đợi app tự bắt đầu chụp, in thời gian đã đợi.
                "until-capture" => {
                    let (t, max) = (Instant::now(), arg(1).parse::<u128>().unwrap());
                    let mut on = false;
                    while !on && t.elapsed().as_millis() < max {
                        std::thread::sleep(Duration::from_millis(15));
                        let (tx, rx) = std::sync::mpsc::channel();
                        on_ui(move |a| { let _ = tx.send(a.window().global::<Booth>().get_capturing()); });
                        on = rx.recv().unwrap_or(false);
                    }
                    println!("chụp {on} sau {} ms", t.elapsed().as_millis());
                }
                "cpu" => {
                    let (c, t) = (cpu(), Instant::now());
                    std::thread::sleep(Duration::from_secs(3));
                    println!("cpu {:.1}% của 1 nhân", (cpu() - c) / t.elapsed().as_secs_f64() * 100.0);
                }
                "synth" => {
                    let (path, fps, turn) = (arg(1), arg(2).parse::<f64>().unwrap_or(60.0), arg(3).parse::<u8>().unwrap_or(0));
                    on_ui(move |a| {
                        a.close_camera();
                        a.synthetic = true;
                        a.booth(|b| b.set_camera_state(CameraState::Starting));
                        let (mb, turns) = (a.engine.mailbox.clone(), a.turns());
                        // synth path fps [xoay]: giả lập camera gắn ngược; vẫn tuân theo nút xoay hình.
                        let wrong = turn;
                        let mut pool = FramePool::default();
                        std::thread::spawn(move || {
                            synth(&path, fps, |f| {
                                let k = turns.load(std::sync::atomic::Ordering::Relaxed);
                                mb.put(if wrong == 0 && k == 0 { f } else { pool.fill(|o| { f.rotate_into(wrong + k, o); o.turns = k; }) });
                            })
                        });
                    });
                }
                _ => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    on_ui(move |a| {
                        run(a, &w);
                        let _ = tx.send(());
                    });
                    let _ = rx.recv();
                }
            }
        }
    });
}

fn cpu() -> f64 {
    pb_engine::cpu_seconds()
}

fn run(a: &mut app::App, w: &[String]) {
    let arg = |i: usize| w.get(i).map(String::as_str).unwrap_or_default();
    let win = a.window();
    let later = |f: Box<dyn FnOnce(Booth)>| {
        let win = win.as_weak();
        // Gọi callback sau khi `App` hết bị mượn, y như khi người dùng bấm.
        slint::Timer::single_shot(Duration::ZERO, move || f(win.unwrap().global::<Booth>()));
    };
    match arg(0) {
        // Như khi chọn xong ảnh trong hộp chọn tệp.
        "backdrop-add" => a.add_backdrops(w[1..].iter().map(Into::into).collect()),
        "backdrops" => {
            use slint::Model;
            let b = win.global::<Booth>();
            println!("[{}] nền {} đang '{}' bận {} màu {} engine {:?}", arg(1), b.get_backdrops().iter().map(|x| format!("{} {}×{}", x.id, x.thumb.size().width, x.thumb.size().height)).collect::<Vec<_>>().join(", "), b.get_backdrop_id(), b.get_backdrop_busy(), b.get_background_index(), a.engine.settings().backdrop.as_ref().map(|b| b.id.clone()));
        }
        "update" => {
            use slint::Model;
            let (c, b) = (win.global::<Config>(), win.global::<Booth>());
            println!("[{}] {:?} chấm {} '{}' {} {} | {:.2} '{}' | lỗi '{}' | {} | tự {} | hỏi {} cập nhật {} chưa lưu {} | gợi ý '{}' | {:?}", arg(1), c.get_update_state(), c.get_has_update(), c.get_update_version(), c.get_update_date(), c.get_update_size(),
                c.get_update_progress(), c.get_update_progress_text(), c.get_update_error(), c.get_update_when(), c.get_update_auto(), b.get_exit_asking(), b.get_exit_updating(), b.get_exit_unsaved(), c.get_update_hint(), c.get_update_notes().iter().collect::<Vec<_>>());
        }
        "check" => {
            use slint::Model;
            let c = win.global::<Config>();
            println!("[{}] {:?} {:.2} '{}' | mức {} '{}' '{}' '{}'", arg(1), c.get_check_state(), c.get_check_progress(), c.get_check_step(), c.get_check_level(), c.get_check_title(), c.get_check_detail(), c.get_check_when());
            for i in c.get_check_items().iter() { println!("    {} {} | {} | {} | cần {}", i.level, i.name, i.value, i.note, i.need); }
            for t in c.get_check_tips().iter() { println!("    -> {} {} [{}]", t.id, t.text, t.action); }
        }
        "still" => a.open_stills(w[1..].iter().map(Into::into).collect()),
        // Như khi bấm nút X của cửa sổ.
        "close" => {
            let win = win.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || win.unwrap().window().dispatch_event(WindowEvent::CloseRequested));
        }
        // press màn chữ ctrl alt shift: tra phím; assign id chữ ctrl alt shift: gán phím.
        "press" | "assign" => {
            let w = w.to_vec();
            let win = win.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                let ui = win.unwrap();
                let c = ui.global::<Config>();
                let text: slint::SharedString = match w[2].as_str() { "space" => " ".into(), "del" => "\u{7f}".into(), "f3" => slint::platform::Key::F3.into(), "f6" => slint::platform::Key::F6.into(), t => t.into() };
                let [ctrl, alt, shift] = [3, 4, 5].map(|i| w.get(i).is_some_and(|v| v == "1"));
                if w[0] == "press" {
                    let s = [Screen::Booth, Screen::Editor, Screen::Library, Screen::Settings][w[1].parse::<usize>().unwrap()];
                    println!("{w:?} -> sớm '{}' muộn '{}'", c.invoke_find_shortcut(s, text.clone(), ctrl, alt, shift, true), c.invoke_find_shortcut(s, text, ctrl, alt, shift, false));
                } else {
                    c.set_recording(w[1].as_str().into());
                    c.set_shortcut_error("".into());
                    c.invoke_assign_shortcut(text, ctrl, alt, shift);
                    println!("{w:?} -> chờ '{}' lỗi '{}' riêng {} | {} {}", c.get_recording(), c.get_shortcut_error(), c.get_shortcuts_custom(), c.get_settings_keys(), c.get_stats_keys());
                }
            });
        }
        "exit-state" => {
            let b = win.global::<Booth>();
            println!("[{}] hỏi {} chưa lưu {} chờ {} '{}' {:.2}", arg(1), b.get_exit_asking(), b.get_exit_unsaved(), b.get_loading(), b.get_loading_text(), b.get_loading_progress());
        }
        "chosen" => {
            use slint::Model;
            let b = win.global::<Booth>();
            let rows: Vec<PhotoRow> = b.get_photo_rows().iter().collect();
            println!("[{}] chế độ {} chọn {}/{} '{}' xoá {} | nhóm {} | ngày {} | ô {}", arg(1), b.get_photo_selecting(), b.get_photo_selected(), b.get_photo_count(), b.get_photo_selected_text(), b.get_photo_deleting(),
                rows.iter().filter(|r| r.title != "").map(|r| format!("#{} {} {}/{}", r.group, r.title, r.selected, r.count)).collect::<Vec<_>>().join(", "),
                b.get_photo_days().iter().map(|d| format!("{} {}/{}", d.label, d.selected, d.count)).collect::<Vec<_>>().join(", "),
                rows.iter().flat_map(|r| r.photos.iter().map(|p| if p.selected { 'x' } else { '.' }).collect::<Vec<_>>()).collect::<String>());
        }
        "minimize" => win.window().set_minimized(true),
        "size" => win.window().set_size(slint::PhysicalSize::new(arg(1).parse().unwrap(), arg(2).parse().unwrap())),
        // wheel x y dy | click x y | drag x y x2 y2: toạ độ theo điểm giao diện
        "wheel" | "click" | "drag" => {
            let n: Vec<f32> = w[1..].iter().map(|v| v.parse().unwrap()).collect();
            let (kind, win) = (w[0].clone(), win.as_weak());
            slint::Timer::single_shot(Duration::ZERO, move || {
                use slint::{LogicalPosition as At, platform::PointerEventButton::Left};
                let win = win.unwrap();
                let at = At::new(n[0], n[1]);
                let send = |e| { win.window().dispatch_event(e); };
                send(WindowEvent::PointerMoved { position: at });
                if kind == "wheel" {
                    return send(WindowEvent::PointerScrolled { position: at, delta_x: 0.0, delta_y: n[2] });
                }
                send(WindowEvent::PointerPressed { position: at, button: Left });
                let end = if kind == "drag" { At::new(n[2], n[3]) } else { at };
                send(WindowEvent::PointerMoved { position: end });
                send(WindowEvent::PointerReleased { position: end, button: Left });
            });
        }
        "key" => {
            let (ctrl, name) = arg(1).strip_prefix("ctrl+").map_or((false, arg(1)), |k| (true, k));
            let text = slint::SharedString::from(if name == "space" { " " } else if name == "del" { "\u{7f}" } else if name == "esc" { "\u{1b}" } else { name });
            let win = win.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                let win = win.unwrap();
                let control: slint::SharedString = slint::platform::Key::Control.into();
                if ctrl {
                    win.window().dispatch_event(WindowEvent::KeyPressed { text: control.clone() });
                }
                win.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                win.window().dispatch_event(WindowEvent::KeyReleased { text });
                if ctrl {
                    win.window().dispatch_event(WindowEvent::KeyReleased { text: control });
                }
            });
        }
        "call" => {
            let (n, v) = (arg(1).to_owned(), arg(2).to_owned());
            let num = v.parse::<f32>().unwrap_or(0.0);
            let v2 = arg(3).parse::<f32>().unwrap_or(0.0);
            let cfg = win.as_weak();
            later(Box::new(move |b| match n.as_str() {
                "settings" | "settings-close" | "lang" | "reset-all" | "sound" | "npu" | "preview-auto" | "flicker" | "exposure-lock" | "exposure" | "focus-lock" | "focus" | "format" | "quality" | "singles" | "auto-save" | "dir-default" | "page" | "check-start" | "check-stop" | "check-tip" | "update-check" | "update-get" | "update-stop" | "update-install" | "update-auto" => slint::Timer::single_shot(Duration::ZERO, move || {
                    let ui = cfg.unwrap();
                    let c = ui.global::<Config>();
                    use SettingsPage::*;
                    match n.as_str() {
                        "settings" => c.invoke_open_settings(),
                        "settings-close" => c.invoke_close_settings(),
                        "lang" => c.invoke_select_language(num as i32),
                        "reset-all" => c.invoke_reset_all(),
                        "sound" => c.invoke_toggle_sound(),
                        "npu" => c.invoke_toggle_npu(),
                        "preview-auto" => c.invoke_toggle_preview_auto(),
                        "flicker" => c.invoke_select_flicker(num as i32),
                        "exposure-lock" => c.invoke_toggle_exposure_lock(),
                        "exposure" => c.invoke_set_exposure(num),
                        "focus-lock" => c.invoke_toggle_focus_lock(),
                        "focus" => c.invoke_set_focus(num),
                        "format" => c.invoke_select_photo_format(num as i32),
                        "quality" => c.invoke_set_jpg_quality(num),
                        "singles" => c.invoke_toggle_save_singles(),
                        "auto-save" => c.invoke_toggle_auto_save(),
                        "check-start" => c.invoke_start_check(),
                        "update-check" => c.invoke_check_update(),
                        "update-get" => c.invoke_download_update(),
                        "update-stop" => c.invoke_cancel_download(),
                        "update-install" => c.invoke_install_update(),
                        "update-auto" => c.invoke_toggle_update_auto(),
                        "check-stop" => c.invoke_cancel_check(),
                        "check-tip" => c.invoke_apply_tip(v.into()),
                        "dir-default" => c.invoke_reset_photo_dir(),
                        _ => c.set_page([General, Camera, Capture, Saving, Performance, Shortcuts, About][num as usize]),
                    }
                }),
                "param" => b.invoke_set_param(v.into(), v2),
                "filter" => b.invoke_select_filter(v.into()),
                "filter-cat" => b.invoke_select_filter_category(v.into()),
                "ar" => b.invoke_select_ar(v.into()),
                "bg" => b.invoke_select_background(num as i32),
                "layout" => b.invoke_select_layout(v.into()),
                "timer" => b.set_timer_seconds(num as i32),
                "mirror" => b.invoke_toggle_mirror(),
                "compare" => b.invoke_set_compare(num != 0.0),
                "capture" => b.invoke_start_capture(),
                "cancel" => b.invoke_cancel_capture(),
                "retake" => b.invoke_retake_shot(num as i32),
                "frame" => b.invoke_select_frame(v.into()),
                "caption" => {
                    b.set_caption(v.clone().into());
                    b.invoke_set_caption(v.into())
                }
                "sticker" => b.invoke_add_sticker(v.into()),
                "move" => b.invoke_transform_sticker(num as i32, v2, 0.2, 0.3, 15.0),
                "save" => b.invoke_save(),
                "copy" => b.invoke_copy_to_clipboard(),
                "new" => b.invoke_new_session(),
                "auto" => b.invoke_auto_beauty(),
                "reset" => b.invoke_reset_group(v.into()),
                "zoom" => b.invoke_set_zoom(num),
                "aim" => b.invoke_aim_start(num as i32, v2 as i32),
                "aim-stop" => b.invoke_aim_stop(),
                "aim-center" => b.invoke_aim_center(),
                "rotate" => b.invoke_rotate_camera(),
                "style" => b.invoke_select_makeup_style(num as i32),
                "pose" => b.invoke_toggle_pose(),
                "pose-next" => b.invoke_next_pose(),
                "pose-pick" => b.invoke_select_pose(v.into()),
                "flash" => b.invoke_toggle_flash(),
                "gesture" => b.invoke_toggle_gesture(),
                "library" => b.invoke_open_library(),
                "library-close" => b.invoke_close_library(),
                "photo-sort" => b.invoke_select_photo_sort(num as i32),
                "photo-order" => b.invoke_toggle_photo_order(),
                // Ảnh thứ n trong danh sách đang hiện (từ 0).
                "photo-open" => {
                    use slint::Model;
                    let all: Vec<PhotoInfo> = b.get_photo_rows().iter().flat_map(|r| r.photos.iter().collect::<Vec<_>>()).collect();
                    b.invoke_open_photo(all[num as usize].uid)
                }
                "pick" | "pick-range" => {
                    use slint::Model;
                    let all: Vec<PhotoInfo> = b.get_photo_rows().iter().flat_map(|r| r.photos.iter().collect::<Vec<_>>()).collect();
                    let uid = all[num as usize].uid;
                    if n == "pick" { b.invoke_select_photo(uid) } else { b.invoke_select_photo_range(uid) }
                }
                "pick-group" => b.invoke_select_photo_group(num as i32),
                "pick-day" => b.invoke_select_photo_day(num as i32),
                "pick-all" => b.invoke_select_all_photos(),
                "picking" => b.invoke_set_photo_selecting(num != 0.0),
                "pick-delete" => b.invoke_delete_selected_photos(),
                "exit-yes" => b.invoke_confirm_exit(),
                "exit-save" => b.invoke_save_and_exit(),
                "backdrop" | "backdrop-remove" => {
                    use slint::Model;
                    let id = b.get_backdrops().row_data(num as usize).unwrap().id;
                    if n == "backdrop" { b.invoke_select_backdrop(id) } else { b.invoke_remove_backdrop(id) }
                }
                "exit-no" => b.invoke_cancel_exit(),
                "auto-tone" => b.invoke_toggle_auto_tone(),
                "photo-delete" => b.invoke_delete_photo(if b.get_photo_open() { b.get_photo().uid } else { num as i32 }),
                "photo-next" => b.invoke_next_photo(),
                "photo-prev" => b.invoke_previous_photo(),
                "photo-close" => b.invoke_close_photo(),
                "stats" => b.set_show_stats(num != 0.0),
                _ => panic!("lệnh lạ: {n}"),
            }));
        }
        "effects" => println!("[{}] {}", arg(1), a.effects_text()),
        // effect open|get|remove|use|close|retry [loại hoặc id]
        "effect" => {
            let (what, x, win) = (arg(1).to_owned(), arg(2).to_owned(), win.as_weak());
            slint::Timer::single_shot(Duration::ZERO, move || {
                let w = win.unwrap();
                let e = w.global::<Effects>();
                match what.as_str() {
                    "open" => e.invoke_open(match x.as_str() { "ar" => EffectKind::Ar, "poses" => EffectKind::Poses, _ => EffectKind::Filters }),
                    "get" => e.invoke_download(x.into()),
                    "remove" => e.invoke_remove(x.into()),
                    "use" => e.invoke_use(x.into()),
                    "retry" => e.invoke_retry(),
                    _ => e.invoke_close(),
                }
            });
        }
        // dials full|locked|none: giả câu trả lời của máy ảnh về các núm chỉnh phần cứng; dials show: chỉ in ra.
        "dials" => {
            use pb_engine::tuning::{Dial, Dials};
            let locked = arg(1) == "locked";
            if arg(1) != "show" { a.tuned(0, if arg(1) == "none" { Dials::default() } else {
                Dials { flicker: true, exposure: Some(Dial { min: -11, max: -2, step: 1, value: -6, locked, home: -6 }), focus: Some(Dial { min: 0, max: 250, step: 5, value: 85, locked, home: 0 }),
                    pan: Some(Dial { min: -38, max: 215, step: 1, value: 0, locked: true, home: 0 }), tilt: Some(Dial { min: -45, max: 94, step: 1, value: 94, locked: true, home: 0 }), zoom: Some(Dial { min: 100, max: 400, step: 1, value: 150, locked: true, home: 100 }) }
            }) }
            let c = win.global::<Config>();
            let b = win.global::<Booth>();
            println!("hướng {:?}", a.aim_now());
            println!("xoay {} trái {} phải {} lên {} xuống {} | zoom {} {:.2} {}", b.get_aim_available(), b.get_aim_left(), b.get_aim_right(), b.get_aim_up(), b.get_aim_down(), b.get_zoom_available(), b.get_zoom(), b.get_zoom_text());
            println!("núm: {} {} | sáng {} {} {} | nét {} {} {}", c.get_flicker_available(), c.get_flicker_mode(), c.get_exposure_available(), c.get_exposure_locked(), c.get_exposure_text(), c.get_focus_available(), c.get_focus_locked(), c.get_focus_text());
        }
        "stats" => {
            println!("    xem trước '{}' hạ {}", win.global::<Config>().get_preview_size(), a.stats().reduced);
            let b = win.global::<Booth>();
            let (ws, private) = pb_engine::memory_mb();
            println!(
                "[{}] fps {:.0} trễ {:.1} ms, AI {:.1} ms, tách lớp {:.0} ms, mặt {} (nét {}), RAM {ws:.0} MB (riêng {private:.0}), màn {:?}, cam {:?}, chụp {} {}/{}, đếm {}, toast '{}'",
                arg(1), a.stats().fps, a.stats().latency_ms, a.stats().ai_ms, a.stats().seg_ms, a.stats().faces, a.stats().focused, b.get_screen(), b.get_camera_state(), b.get_capturing(), b.get_shot_index(), b.get_shot_total(), b.get_countdown(), b.get_toast()
            );
            use slint::Model;
            let auto = b.get_params().iter().find(|p| p.key == "auto_env").unwrap();
            println!("    màu tự động {} mức {} thật {:.2} phơi sáng {:?}", b.get_auto_tone(), auto.value, a.engine.settings().params.get(pb_engine::params::P::AUTO), b.get_params().iter().find(|p| p.key == "exposure").map(|p| p.value));
            println!("    ánh sáng '{}' {:?}\n    xoay {} dáng '{}' cho {} người, khớp {:.2} '{}', xử lý lại {}", b.get_scene_note(), a.stats().tone, b.get_camera_rotation(), b.get_pose().name, b.get_pose_people(), b.get_pose_match(), b.get_pose_hint(), b.get_reprocessing());
        }
        "config" => {
            use slint::Model;
            let (b, c) = (win.global::<Booth>(), win.global::<Config>());
            println!("[{}] màn {:?} trang {:?} ngôn ngữ {} âm {} thư mục '{}' riêng {} '{}' jpg {} q{} lẻ {} tự lưu {} | {} {}", arg(1), b.get_screen(), c.get_page(), c.get_language(), c.get_sound_on(), c.get_photo_dir(), c.get_photo_dir_custom(), c.get_free_space(), c.get_photo_format(), c.get_jpg_quality(), c.get_save_singles(), c.get_auto_save(), c.get_version(), c.get_build_date());
            println!("    {}", c.get_facts().iter().map(|f| format!("{}={}", f.label, f.value)).collect::<Vec<_>>().join(" | "));
            println!("    gương {} hẹn {} flash {} dấu {} dáng {} màu {} lọc {} khung {} fps {:.0} RAM {:.0}", b.get_mirror(), b.get_timer_seconds(), b.get_flash_on(), b.get_gesture_on(), b.get_pose_on(), b.get_auto_tone(), b.get_filter_id(), b.get_frame_id(), b.get_fps(), b.get_ram_mb());
            println!("    chữ: {} | {} | {} | {} | {} | {}", b.get_params().iter().take(3).map(|p| p.label.to_string()).collect::<Vec<_>>().join(","), b.get_filters().iter().take(4).map(|p| p.name.to_string()).collect::<Vec<_>>().join(","), b.get_ar_items().iter().take(3).map(|p| p.name.to_string()).collect::<Vec<_>>().join(","), b.get_pose().name, b.get_frames().iter().take(3).map(|p| p.name.to_string()).collect::<Vec<_>>().join(","), b.get_scene_note());
        }
        "photos" => {
            use slint::Model;
            let b = win.global::<Booth>();
            println!("[{}] {} | sắp {} giảm {} | mở {} {}/{} '{}' {}×{} tải {} | flash {} tick {}", arg(1), b.get_photo_summary(), b.get_photo_sort(), b.get_photo_descending(), b.get_photo_open(), b.get_photo_position(), b.get_photo_count(), b.get_photo().name, b.get_photo_view().size().width, b.get_photo_view().size().height, b.get_photo_loading(), b.get_flash_on(), b.get_flash_tick());
            for r in b.get_photo_rows().iter() {
                if r.title != "" { println!("    == {} ({})", r.title, r.count) } else { println!("    {}", r.photos.iter().map(|p| format!("{} {} {} {}{}", p.date, p.time, p.size, p.pixels, if p.thumb.size().width > 0 { "*" } else { "" })).collect::<Vec<_>>().join(" | ")) }
            }
        }
        "snap" => match win.window().take_snapshot() {
            Ok(p) => {
                let i = image::RgbaImage::from_raw(p.width(), p.height(), p.as_bytes().to_vec()).unwrap();
                i.save(arg(1)).unwrap();
            }
            Err(e) => println!("snap lỗi: {e}"),
        },
        "quit" => slint::quit_event_loop().unwrap(),
        x => panic!("lệnh lạ: {x}"),
    }
}

/// Camera giả: ảnh tĩnh trôi nhẹ + lắc, NV12 1920×1080 như webcam thật.
fn synth(path: &str, fps: f64, mut put: impl FnMut(Arc<Frame>)) {
    let (w, h) = (1920usize, 1080usize);
    let (mut iw, mut ih, mut y, mut uv) = nv12(path, w, h);
    let mut pool = FramePool::default();
    let t0 = Instant::now();
    for n in 0u64.. {
        let t = n as f64 / fps;
        let due = t0 + Duration::from_secs_f64(t);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        let ox = (((iw - w) as f64 * (0.5 + 0.5 * (t * 1.3).sin())) as usize) & !1;
        let oy = (((ih - h) as f64 * (0.5 + 0.25 * (t * 0.9).cos())) as usize) & !1;
        if let Some(p) = SWAP.lock().unwrap().take() {
            (iw, ih, y, uv) = nv12(&p, w, h);
        }
        put(pool.fill(|f| {
            (f.width, f.height, f.format, f.seq, f.arrived) = (w as u32, h as u32, PixelFormat::Nv12, n + 1, Instant::now());
            f.data.resize(w * h * 3 / 2, 0);
            for r in 0..h {
                f.data[r * w..][..w].copy_from_slice(&y[(r + oy) * iw + ox..][..w]);
            }
            for r in 0..h / 2 {
                f.data[w * h + r * w..][..w].copy_from_slice(&uv[(r + oy / 2) * iw + ox..][..w]);
            }
        }));
    }
}

/// Ảnh phóng vừa đủ lớn hơn khung w×h để còn chỗ trôi.
fn nv12(path: &str, w: usize, h: usize) -> (usize, usize, Vec<u8>, Vec<u8>) {
    let img = image::open(path).unwrap().to_rgb8();
    let k = (w as f32 + 160.0) / img.width() as f32;
    let k = k.max((h as f32 + 90.0) / img.height() as f32);
    let img = image::imageops::resize(&img, ((img.width() as f32 * k) as u32) & !1, ((img.height() as f32 * k) as u32) & !1, image::imageops::FilterType::Triangle);
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    let (mut y, mut uv) = (vec![0u8; iw * ih], vec![0u8; iw * ih / 2]);
    for (i, p) in img.pixels().enumerate() {
        let [r, g, b] = p.0.map(|v| v as f32);
        y[i] = (16.0 + 0.1826 * r + 0.6142 * g + 0.062 * b) as u8;
        let (px, py) = (i % iw, i / iw);
        if px % 2 == 0 && py % 2 == 0 {
            let o = py / 2 * iw + px;
            uv[o] = (128.0 - 0.1006 * r - 0.3386 * g + 0.4392 * b) as u8;
            uv[o + 1] = (128.0 + 0.4392 * r - 0.3989 * g - 0.0403 * b) as u8;
        }
    }
    (iw, ih, y, uv)
}
