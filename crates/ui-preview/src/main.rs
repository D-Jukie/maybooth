mod art;
mod effects;
#[cfg(test)]
mod tests;
use slint::{
    Color, ComponentHandle, LogicalPosition, Model, ModelRc, PhysicalSize, VecModel,
    platform::{
        self, Key, PointerEventButton, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{fs::File, io::BufWriter, path::Path, rc::Rc};
slint::include_modules!();

struct Headless(Rc<MinimalSoftwareWindow>);
impl platform::Platform for Headless {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn model<T: Clone + 'static>(data: impl IntoIterator<Item = T>) -> ModelRc<T> {
    Rc::new(VecModel::from(data.into_iter().collect::<Vec<_>>())).into()
}
fn categories(names: &[&str]) -> ModelRc<CategoryInfo> {
    model(names.iter().enumerate().map(|(i, name)| CategoryInfo {
        name: (*name).into(),
        id: if i == 0 {
            "all".into()
        } else {
            i.to_string().into()
        },
    }))
}
fn populate(b: &Booth<'_>) {
    b.set_camera_state(CameraState::Live);
    b.set_cameras(model(["Máy ảnh tích hợp".into(), "Máy ảnh USB".into()]));
    b.set_camera_modes(model([
        "1920×1080 · 60 fps".into(),
        "1280×720 · 30 fps".into(),
    ]));
    b.set_live_frame(art::landscape(1600, 900, 0));
    b.set_makeup_styles(model(
        ["Tự động", "Nữ", "Nam", "Không son phấn"].map(Into::into),
    ));
    b.set_scene_note("Ánh sáng yếu · hơi vàng".into());
    let poses: Vec<_> = [
        "Tựa vai nhau",
        "Cao thấp",
        "Nghiêng đầu",
        "Đôi bạn thân",
        "Cười thật tươi",
        "Nhìn về một phía",
        "Chạm má",
        "Hai trái tim",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| PoseInfo {
        id: format!("pair-{i}").into(),
        name: name.into(),
        people: 2,
        tip: "Đứng sát nhau, nghiêng đầu nhẹ về phía bạn.".into(),
        thumb: art::pose(i, false),
        guide: if i == 0 {
            art::pose(i, true)
        } else {
            Default::default()
        },
    })
    .collect();
    b.set_pose(poses[0].clone());
    b.set_poses(model(poses));
    b.set_pose_people(2);
    b.set_pose_hint("Lùi lại một chút".into());
    b.set_layouts(model(
        [
            ("strip4", 1, 4),
            ("strip3", 1, 3),
            ("grid4", 2, 2),
            ("grid6", 2, 3),
            ("single", 1, 1),
        ]
        .map(|(id, cols, rows)| LayoutInfo {
            id: id.into(),
            name: format!("{cols}×{rows}").into(),
            cols,
            rows,
            shots: cols * rows,
            aspect: 1. / 3.,
        }),
    ));
    b.set_shots(model([
        ShotInfo::default(),
        ShotInfo::default(),
        ShotInfo::default(),
        ShotInfo::default(),
    ]));
    b.set_params(model(
        [
            ("skin", "Mịn da", 48.),
            ("skin", "Mờ khuyết điểm", 45.),
            ("skin", "Giữ kết cấu da", 50.),
            ("skin", "Đều màu da", 35.),
            ("skin", "Trắng sáng", 22.),
            ("skin", "Hồng hào", 14.),
            ("skin", "Giảm quầng thâm", 40.),
            ("shape", "Thon mặt", 24.),
            ("shape", "Mặt nhỏ", 10.),
            ("shape", "Gọn hàm", 14.),
            ("shape", "Cằm", -9.),
            ("makeup", "Son môi", 32.),
            ("makeup", "Má hồng", 22.),
            ("makeup", "Răng trắng", 35.),
            ("color", "Mức tự chỉnh", 65.),
            ("color", "Phơi sáng", 16.),
            ("color", "Tương phản", 12.),
            ("color", "Vùng sáng", -10.),
            ("color", "Vùng tối", 12.),
            ("color", "Nhiệt độ màu", -6.),
            ("detail", "Làm nét", 28.),
            ("detail", "Độ trong", 15.),
            ("background", "Xoá phông", 45.),
            ("background", "Độ sáng nền", -20.),
            ("background", "Màu nền", 10.),
        ]
        .map(|(group, label, value)| ParamInfo {
            key: if label == "Mức tự chỉnh" {
                "auto_env".into()
            } else {
                label.into()
            },
            label: label.into(),
            value,
            group: group.into(),
            min: if (group == "color" && label != "Mức tự chỉnh")
                || label == "Màu nền"
                || value < 0.
            {
                -100.
            } else {
                0.
            },
            max: 100.,
            default_value: 0.,
        }),
    ));
    b.set_lip_colors(model(
        [0xe17880, 0xdc5d5e, 0xb93944, 0xca475b, 0xb73c60, 0xc9633f]
            .map(|c: u32| Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)),
    ));
    b.set_background_colors(model(
        [
            0, 0xe3e8eb, 0xfec6c6, 0xecdbab, 0xb5d5bc, 0xb1cbe7, 0xd3bef1,
        ]
        .map(|c: u32| Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)),
    ));
    b.set_filter_categories(categories(&[
        "Tất cả",
        "Tự nhiên",
        "Phim",
        "Trong trẻo",
        "Ấm áp",
    ]));
    b.set_frame_categories(categories(&[
        "Tất cả",
        "Cơ bản",
        "Tết",
        "Giáng sinh",
        "Sinh nhật",
    ]));
    b.set_sticker_categories(categories(&["Tất cả", "Hoa lá", "Tình yêu", "Dễ thương"]));
    b.set_filter_id("2".into());
    b.set_filter_strength(0.75);
    b.set_filters(model(
        [
            "Gốc",
            "Biển xanh",
            "Hồng đào",
            "Bạc hà",
            "Mơ màng",
            "Nắng ấm",
            "Hoàng hôn",
            "Đại dương",
            "Kẹo ngọt",
            "Rừng xanh",
            "Chiều tím",
            "Mật ong",
            "Nhẹ nhàng",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| FilterInfo {
            id: i.to_string().into(),
            name: name.into(),
            thumb: art::landscape(180, 180, i),
            ..Default::default()
        }),
    ));
    b.set_frames(model(
        [
            "Trắng",
            "Đen",
            "Hồng sữa",
            "Trà xanh",
            "Đỏ son",
            "Mây trời",
            "Giấy kem",
            "Đêm hè",
            "Hoa đào",
            "Lá non",
            "Đèn lồng",
            "Biển xanh",
            "Sữa dừa",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| FrameInfo {
            id: if i == 0 {
                "white".into()
            } else {
                i.to_string().into()
            },
            name: name.into(),
            thumb: art::strip(84, i),
            ..Default::default()
        }),
    ));
    b.set_stickers(model((0..30).map(|i| StickerInfo {
        id: i.to_string().into(),
        name: "Hoa".into(),
        thumb: art::flower(i),
        ..Default::default()
    })));
    b.set_ar_items(model((0..10).map(|i| ArInfo {
        id: i.to_string().into(),
        name: format!("Hoa {}", i + 1).into(),
        thumb: art::flower(i),
    })));
    b.set_composite(art::strip(440, 0));
    b.set_composite_aspect(1. / 3.);
    b.set_caption("Một ngày thật vui".into());
    b.set_fps(60.);
    b.set_latency_ms(12.);
    b.set_ai_ms(6.);
    b.set_ram_mb(182.);
    b.set_auto_tone(true);
    b.set_flash_on(true);
    b.set_photo_sorts(model(
        [
            "Ngày chụp",
            "Giờ trong ngày",
            "Dung lượng",
            "Kích thước",
            "Tên",
        ]
        .map(Into::into),
    ));
    b.set_photo_sort(0);
    b.set_photo_descending(true);
}

fn sample_photo_groups() -> Vec<(&'static str, Vec<PhotoInfo>)> {
    let strip = |uid, name: &str, date: &str, time: &str, size: &str, n| PhotoInfo {
        uid,
        name: name.into(),
        date: date.into(),
        time: time.into(),
        size: size.into(),
        pixels: "600×1800".into(),
        aspect: 1. / 3.,
        thumb: art::strip(120, n),
        selected: false,
    };
    let wide = |uid, name: &str, date: &str, time: &str, size: &str, w, h, n| PhotoInfo {
        uid,
        name: name.into(),
        date: date.into(),
        time: time.into(),
        size: size.into(),
        pixels: format!("{}×{}", w * 4, h * 4).into(),
        aspect: w as f32 / h as f32,
        thumb: art::landscape(w, h, n),
        selected: false,
    };
    vec![
        (
            "Hôm nay",
            vec![
                strip(101, "May-Booth-20261222-194210.png", "22.12.2026", "19:42", "3,8 MB", 0),
                wide(102, "May-Booth-20261222-193504.png", "22.12.2026", "19:35", "5,1 MB", 320, 240, 1),
                strip(103, "May-Booth-20261222-191822.png", "22.12.2026", "19:18", "4,2 MB", 2),
                wide(104, "May-Booth-20261222-185011.png", "22.12.2026", "18:50", "4,9 MB", 360, 202, 3),
                PhotoInfo {
                    uid: 105,
                    name: "May-Booth-20261222-182045.png".into(),
                    date: "22.12.2026".into(),
                    time: "18:20".into(),
                    size: "3,4 MB".into(),
                    pixels: "1200×1800".into(),
                    aspect: 2. / 3.,
                    thumb: Default::default(),
                    selected: false,
                },
            ],
        ),
        (
            "Hôm qua",
            vec![
                wide(201, "May-Booth-20261221-211408.png", "21.12.2026", "21:14", "4,6 MB", 240, 300, 4),
                strip(202, "May-Booth-20261221-204133.png", "21.12.2026", "20:41", "3,9 MB", 5),
                wide(203, "May-Booth-20261221-195519.png", "21.12.2026", "19:55", "5,4 MB", 320, 240, 2),
                strip(204, "May-Booth-20261221-170902.png", "21.12.2026", "17:09", "3,6 MB", 1),
            ],
        ),
        (
            "Tháng 12, 2026",
            vec![
                strip(301, "May-Booth-20261215-162011.png", "15.12.2026", "16:20", "4,0 MB", 3),
                wide(302, "May-Booth-20261214-141049.png", "14.12.2026", "14:10", "4,7 MB", 360, 202, 0),
                wide(303, "May-Booth-20261210-110530.png", "10.12.2026", "11:05", "3,5 MB", 240, 300, 5),
            ],
        ),
    ]
}

fn build_photo_rows(groups: &[(&str, Vec<PhotoInfo>)], cols: usize) -> ModelRc<PhotoRow> {
    let cols = cols.max(1);
    let mut rows = Vec::new();
    for (group, (title, items)) in groups.iter().enumerate() {
        rows.push(PhotoRow {
            title: (*title).into(),
            count: items.len() as i32,
            photos: Default::default(),
            group: group as i32,
            selected: items.iter().filter(|photo| photo.selected).count() as i32,
        });
        for chunk in items.chunks(cols) {
            rows.push(PhotoRow {
                title: Default::default(),
                count: chunk.len() as i32,
                photos: model(chunk.iter().cloned()),
                group: group as i32,
                selected: chunk.iter().filter(|photo| photo.selected).count() as i32,
            });
        }
    }
    model(rows)
}
fn key(ui: &AppWindow, k: &str) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: k.into() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: k.into() });
}

fn pointer(ui: &AppWindow, x: f32, y: f32, click: bool) {
    let position = LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerMoved { position });
    if click {
        let button = PointerEventButton::Left;
        ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
    }
}

fn default_shortcut(
    screen: Screen,
    text: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    early: bool,
) -> &'static str {
    if alt || shift {
        return "";
    }
    let f3 = slint::SharedString::from(Key::F3);
    let delete = slint::SharedString::from(Key::Delete);
    let key = text.to_ascii_lowercase();
    match (screen, key.as_str(), ctrl, early) {
        (Screen::Booth | Screen::Editor, ",", true, true) => "settings",
        (_, key, false, true) if key == f3.as_str() => "stats",
        (Screen::Booth, " ", false, false) => "capture",
        (Screen::Booth, "m", false, false) => "mirror",
        (Screen::Editor, "s", true, true) => "save",
        (Screen::Editor, key, false, false) if key == delete.as_str() => "delete-sticker",
        (Screen::Library, key, false, false) if key == delete.as_str() => "delete-photo",
        (Screen::Library, "a", true, true) => "select-all",
        _ => "",
    }
}

fn wire_preview_shortcuts(ui: &AppWindow) {
    ui.global::<Config>().on_find_shortcut(|screen, key, ctrl, alt, shift, early| {
        default_shortcut(screen, &key, ctrl, alt, shift, early).into()
    });
}
fn snapshot(
    ui: &AppWindow,
    path: &Path,
    name: &str,
    w: u32,
    h: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    write_snapshot(ui, &path.join(format!("{name}-{w}x{h}.png")), w, h)
}

fn write_snapshot(
    ui: &AppWindow,
    path: &Path,
    w: u32,
    h: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    platform::update_timers_and_animations();
    let buf = ui.window().take_snapshot()?;
    assert_eq!((buf.width(), buf.height()), (w, h));
    let file = File::create(path)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(buf.as_bytes())?;
    Ok(())
}

fn populate_settings(ui: &AppWindow, english: bool) {
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    c.set_npu_available(true);
    c.set_npu_name("Intel AI Boost".into());
    b.set_cameras(model([
        "Integrated USB Camera — Studio Edition, wide-angle lens, front-facing camera input".into(),
        "USB Camera".into(),
    ]));
    b.set_camera_modes(model((0..60).map(|i| {
        let (w, h) = [(1920, 1080), (1280, 720), (640, 480)][i / 20];
        format!("{w}×{h} · {} fps", 60 - 2 * (i % 20)).into()
    })));
    b.set_face_count(2);
    b.set_gesture_on(true);
    c.set_languages(model(["Tiếng Việt".into(), "English".into()]));
    c.set_language(i32::from(english));
    c.set_shortcuts(sample_shortcuts(english, false));
    c.set_photo_dir(r"C:\Users\Studio\Pictures\May Booth\2026\Photo sessions\December\Winter studio portraits\Client galleries\Print-ready collages\Weekend photo booth\Exports".into());
    c.set_photo_dir_custom(true);
    c.set_free_space(if english { "512 GB free" } else { "Còn trống 512 GB" }.into());
    c.set_photo_format(1);
    c.set_build_date("22.12.2026".into());
    c.set_facts(model([
        ("Windows", "Windows", "Windows 11"),
        ("Bộ xử lý", "Processor", "Intel Core Ultra 7"),
        ("Card đồ họa", "Graphics", "Intel Arc Graphics"),
        ("Bộ nhớ", "Memory", "32 GB"),
        ("Bo mạch chủ", "Motherboard", "Studio workstation"),
        ("Màn hình", "Display", "2560×1440 · 120 Hz"),
        ("Ổ lưu ảnh", "Photo drive", "NVMe SSD"),
        ("Máy ảnh", "Camera", "Integrated USB Camera — Studio Edition, front-facing wide-angle lens, USB Video Class (1920×1080 · 60 fps)"),
    ].map(|(vi, en, value)| FactInfo {
        label: if english { en } else { vi }.into(),
        value: value.into(),
    })));
    c.set_credits(model([
        ("Slint", "Giao diện", "User interface", "Slint Royalty-free 2.0"),
        ("wgpu", "Kết xuất đồ họa", "Graphics rendering", "MIT / Apache-2.0"),
        ("ONNX Runtime", "Chạy mô hình AI", "AI inference", "MIT"),
        ("YuNet", "Tìm khuôn mặt", "Face detection", "MIT"),
        ("MediaPipe Face", "Điểm mốc khuôn mặt, tách tóc và da", "Facial landmarks, hair and skin segmentation", "Apache-2.0"),
        ("MediaPipe Hands", "Nhận dấu tay OK", "OK gesture detection", "Apache-2.0"),
        ("Longpipe", "Tách nền", "Background segmentation", "MIT"),
        ("GenderNet (ONNX Model Zoo)", "Kiểu làm đẹp tự động", "Automatic beauty styles", "Apache-2.0"),
        ("Be Vietnam Pro, Yeseva One, Pacifico", "Phông chữ", "Typefaces", "SIL OFL 1.1"),
    ].map(|(name, vi, en, license)| CreditInfo {
        name: name.into(),
        role: if english { en } else { vi }.into(),
        license: license.into(),
    })));
}

fn sample_shortcuts(english: bool, customized: bool) -> ModelRc<ShortcutSection> {
    let titles = [
        ("Chung", "General"),
        ("Màn chụp", "Booth"),
        ("Màn ghép ảnh", "Collage"),
        ("Ảnh đã chụp", "Photo library"),
    ];
    let items = [
        (0, "settings", "Mở Cài đặt", "Open settings", "Ctrl+,"),
        (0, "stats", "Hiện thông số", "Show stats", "F3"),
        (0, "", "Huỷ, đóng hoặc quay lại", "Cancel, close or go back", "Esc"),
        (1, "capture", "Chụp", "Take photos", if english { "Space" } else { "Phím cách" }),
        (1, "mirror", "Lật gương", "Mirror", "M"),
        (1, "", "Chọn thẻ chỉnh", "Switch tabs", "1 – 6"),
        (2, "save", "Lưu ảnh", "Save photo", "Ctrl+S"),
        (2, "delete-sticker", "Xoá nhãn dán đang chọn", "Delete selected sticker", "Delete"),
        (2, "", "Chọn thẻ chỉnh", "Switch tabs", "1 – 4"),
        (3, "select-all", "Chọn tất cả ảnh", "Select all photos", "Ctrl+A"),
        (3, "delete-photo", "Xoá ảnh đang xem hoặc đang chọn", "Delete open or selected photos", "Delete"),
        (3, "", "Ảnh trước, ảnh sau", "Previous or next photo", "← →"),
    ];
    model(titles.into_iter().enumerate().map(|(index, (vi, en))| ShortcutSection {
        title: if english { en } else { vi }.into(),
        items: model(items.iter().filter(|item| item.0 == index).map(|&(_, id, vi, en, key)| {
            let custom = customized && id == "stats";
            ShortcutInfo {
                id: id.into(),
                label: if english { en } else { vi }.into(),
                keys: if custom { "F4" } else { key }.into(),
                fixed: id.is_empty(),
                custom,
            }
        })),
    }))
}

fn populate_english_samples(b: &Booth<'_>) {
    let labels = [
        "Smooth skin", "Blemish removal", "Skin texture", "Even skin tone", "Brighten",
        "Rosy skin", "Dark circles", "Slim face", "Face size", "Jawline", "Chin",
        "Lipstick", "Blush", "Whiten teeth", "Auto color strength", "Exposure", "Contrast",
        "Highlights", "Shadows", "Temperature", "Sharpen", "Clarity", "Background blur",
        "Background brightness", "Background color",
    ];
    b.set_params(model(b.get_params().iter().zip(labels).map(|(mut p, label)| {
        p.label = label.into();
        p
    })));
    b.set_makeup_styles(model(["Auto", "Feminine", "Masculine", "No makeup"].map(Into::into)));
    b.set_frame_categories(categories(&["All", "Basic", "Tết", "Christmas", "Birthday"]));
    let names = [
        "White", "Black", "Blush", "Matcha", "Red", "Cloud", "Ivory",
        "Summer night", "Peach blossom", "Spring leaves", "Lantern", "Ocean", "Coconut",
    ];
    b.set_frames(model(b.get_frames().iter().zip(names).map(|(mut frame, name)| {
        frame.name = name.into();
        frame
    })));
    b.set_caption("A wonderful day".into());
    b.set_photo_sorts(model(["Date", "Time of day", "File size", "Dimensions", "Name"].map(Into::into)));
}

fn settings_previews(
    ui: &AppWindow,
    win: &MinimalSoftwareWindow,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    win.set_size(PhysicalSize::new(1100, 700));
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    let snapshot = |name: &str| {
        platform::update_timers_and_animations();
        ui.window().take_snapshot()?;
        write_snapshot(ui, &out.join(format!("{name}.png")), 1100, 700)
    };
    for (lang, code) in [("", "vi"), ("en", "en")] {
        slint::select_bundled_translation(lang)?;
        populate_settings(ui, code == "en");
        c.set_tune_ready(true);
        c.set_flicker_available(true);
        c.set_flicker_modes(model([
            (if code == "en" { "Auto (50 Hz)" } else { "Tự động (50 Hz)" }).into(),
            "50 Hz".into(), "60 Hz".into(),
        ]));
        c.set_exposure_available(true);
        c.set_exposure_locked(true);
        c.set_exposure_min(-12.);
        c.set_exposure_max(-1.);
        c.set_exposure_value(-6.);
        c.set_exposure_text((if code == "en" { "1/60 s" } else { "1/60 giây" }).into());
        c.set_focus_available(true);
        c.set_focus_locked(true);
        c.set_focus_max(100.);
        c.set_focus_step(5.);
        c.set_focus_value(35.);
        c.set_focus_text("35%".into());
        c.set_preview_size("1280×720".into());
        b.set_screen(Screen::Settings);
        for (page, name) in [
            (SettingsPage::General, "general"),
            (SettingsPage::Camera, "camera"),
            (SettingsPage::Capture, "capture"),
            (SettingsPage::Saving, "saving"),
            (SettingsPage::Performance, "performance"),
            (SettingsPage::Shortcuts, "shortcuts"),
            (SettingsPage::About, "about"),
        ] {
            c.set_page(page);
            snapshot(&format!("settings-{name}-{code}"))?;
            if matches!(page, SettingsPage::Camera | SettingsPage::Performance) {
                ui.window().dispatch_event(WindowEvent::PointerScrolled {
                    position: LogicalPosition::new(670., 540.), delta_x: 0., delta_y: -1800.,
                });
                snapshot(&format!("settings-{name}-bottom-{code}"))?;
            }
            if page == SettingsPage::Camera {
                c.set_flicker_available(false);
                c.set_exposure_available(false);
                c.set_focus_available(false);
                snapshot(&format!("settings-camera-unsupported-{code}"))?;
            }
        }
    }
    populate_english_samples(&b);
    b.set_screen(Screen::Booth);
    snapshot("booth-en")?;
    b.set_shots(model((0..4).map(|n| ShotInfo {
        image: art::landscape(200, 150, n),
        ready: true,
    })));
    b.set_screen(Screen::Editor);
    snapshot("editor-en")?;
    let mut groups = sample_photo_groups();
    for ((title, _), en) in groups.iter_mut().zip(["Today", "Yesterday", "December 2026"]) {
        *title = en;
    }
    let total: usize = groups.iter().map(|(_, items)| items.len()).sum();
    b.set_photo_summary(format!("{total} photos · 51.1 MB").into());
    b.set_photo_count(total as i32);
    b.set_photo_rows(build_photo_rows(&groups, 4));
    b.set_screen(Screen::Library);
    snapshot("library-en")?;
    Ok(())
}

fn library_fixture(b: &Booth<'_>, english: bool, selected_uids: &[i32]) {
    let mut groups = sample_photo_groups();
    if english {
        for ((title, _), en) in groups.iter_mut().zip(["Today", "Yesterday", "December 2026"]) {
            *title = en;
        }
    }
    for (_, photos) in &mut groups {
        for photo in photos {
            photo.selected = selected_uids.contains(&photo.uid);
        }
    }
    b.set_photo_count(12);
    b.set_photo_summary(if english { "12 photos · 51.1 MB" } else { "12 ảnh · 51,1 MB" }.into());
    b.set_photo_selected(selected_uids.len() as i32);
    let selected_mb: f32 = groups.iter()
        .flat_map(|(_, items)| items)
        .filter(|photo| photo.selected)
        .filter_map(|photo| photo.size.split_whitespace().next())
        .map(|size| size.replace(',', ".").parse::<f32>().unwrap())
        .sum();
    b.set_photo_selected_text(format!(
        "{} {} · {:.0} MB", selected_uids.len(), if english { "photos" } else { "ảnh" }, selected_mb
    ).into());
    b.set_photo_days(model(groups.iter().zip(["22.12.2026", "21.12.2026", "20.12.2026"]).map(|((_, items), date)| PhotoDay {
        label: date.into(),
        count: items.len() as i32,
        selected: items.iter().filter(|photo| photo.selected).count() as i32,
    })));
    b.set_photo_rows(build_photo_rows(&groups, 4));
}

fn follow_up_previews(
    ui: &AppWindow,
    win: &MinimalSoftwareWindow,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    win.set_size(PhysicalSize::new(1100, 700));
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    let snap = |name: &str| {
        platform::update_timers_and_animations();
        ui.window().take_snapshot()?;
        write_snapshot(ui, &out.join(format!("{name}.png")), 1100, 700)
    };
    populate_settings(ui, false);
    b.set_screen(Screen::Settings);
    c.set_page(SettingsPage::Shortcuts);
    c.set_shortcuts(sample_shortcuts(false, true));
    c.set_shortcuts_custom(true);
    snap("settings-shortcuts")?;
    c.set_recording("settings".into());
    snap("settings-shortcuts-recording")?;
    c.set_shortcut_error("F4 đang dùng cho “Hiện thông số”, hãy chọn phím khác".into());
    snap("settings-shortcuts-conflict")?;
    c.set_page(SettingsPage::Saving);
    platform::update_timers_and_animations();
    ui.window().take_snapshot()?;
    pointer(ui, 780., 485., false);
    std::thread::sleep(std::time::Duration::from_millis(140));
    snap("settings-saving-hover")?;
    pointer(ui, 250., 70., false);
    c.set_page(SettingsPage::About);
    snap("settings-about")?;

    b.set_screen(Screen::Booth);
    b.set_loading_text("Đang chuẩn bị AI…".into());
    b.set_loading_progress(0.62);
    b.set_loading(true);
    snap("loading")?;
    b.set_loading(false);
    platform::update_timers_and_animations();
    ui.window().take_snapshot()?;
    std::thread::sleep(std::time::Duration::from_millis(270));
    b.set_exit_asking(true);
    snap("exit")?;
    b.set_shots(model((0..4).map(|n| ShotInfo {
        image: art::landscape(200, 150, n),
        ready: true,
    })));
    b.set_screen(Screen::Editor);
    b.set_exit_unsaved(true);
    snap("exit-unsaved")?;
    b.set_exit_asking(false);

    b.set_screen(Screen::Library);
    b.set_photo_selecting(true);
    for (lang, tag) in [("", "vi"), ("en", "en")] {
        slint::select_bundled_translation(lang)?;
        library_fixture(&b, tag == "en", &[101, 102, 103]);
        snap(&format!("library-select-{tag}"))?;
    }
    library_fixture(&b, true, &[101, 102, 103, 301, 302, 303]);
    pointer(ui, 772., 75., true);
    snap("library-select-days")?;
    Ok(())
}

fn backdrop_samples() -> ModelRc<BackdropInfo> {
    model((0..5).map(|i| BackdropInfo {
        id: format!("backdrop-{i}").into(),
        thumb: art::landscape(160, 100, i),
    }))
}

fn system_check_sample(c: &Config<'_>, english: bool, weak: bool) {
    let tr = |vi: &'static str, en: &'static str| -> slint::SharedString {
        if english { en } else { vi }.into()
    };
    c.set_check_level(if weak { 1 } else { 3 });
    c.set_check_title(if weak {
        tr("Máy có thể chạy mượt hơn", "Your PC could run more smoothly")
    } else {
        tr("Máy của bạn chạy rất mượt", "Your PC runs smoothly")
    });
    c.set_check_detail(if weak {
        tr("Khoảng 27 hình/giây ở 1080p. Giảm độ phân giải để khung hình ổn định hơn.",
           "About 27 fps at 1080p. Try a lower resolution for a steadier preview.")
    } else {
        tr("Khoảng 140 hình/giây ở 1080p với 2 người, bật mọi hiệu ứng.",
           "About 140 fps at 1080p with two people and all effects enabled.")
    });
    c.set_check_when(tr("Đo lúc 23:50, 22.12.2026", "Checked at 23:50 on 22 Dec 2026"));
    c.set_check_items(model([
        CheckItem {
            id: "cpu".into(), name: tr("Bộ xử lý", "Processor"),
            value: if weak { "Intel Core i3-7100" } else { "Intel Core Ultra 7 155H" }.into(),
            need: tr("4 nhân", "4 cores"),
            note: tr("Đo hiệu ứng làm đẹp", "Beauty effect benchmark"),
            level: if weak { 1 } else { 3 },
        },
        CheckItem {
            id: "gpu".into(), name: tr("Card đồ hoạ", "Graphics"),
            value: if weak { "Intel HD Graphics 630" } else { "NVIDIA GeForce RTX 4060 Laptop GPU" }.into(),
            need: "Direct3D 12".into(),
            note: if weak { tr("32 ms mỗi khung", "32 ms per frame") } else { tr("3 ms mỗi khung", "3 ms per frame") },
            level: if weak { 0 } else { 3 },
        },
        CheckItem {
            id: "ram".into(), name: tr("Bộ nhớ", "Memory"),
            value: if weak { tr("4 GB còn trống 0,7 GB", "4 GB with 0.7 GB free") } else { tr("32 GB còn trống 19 GB", "32 GB with 19 GB free") },
            need: "8 GB".into(),
            note: "".into(),
            level: if weak { 0 } else { 3 },
        },
        CheckItem {
            id: "camera".into(), name: tr("Máy ảnh", "Camera"),
            value: "Integrated USB Camera · 1920×1080 · 30 fps".into(),
            need: "1280×720 · 30 fps".into(),
            note: "".into(), level: 2,
        },
        CheckItem {
            id: "disk".into(), name: tr("Ổ lưu ảnh", "Photo storage"),
            value: if weak { tr("Còn trống 2,4 GB", "2.4 GB free") } else { tr("Còn trống 512 GB", "512 GB free") },
            need: "10 GB".into(),
            note: "".into(),
            level: if weak { 1 } else { 3 },
        },
    ]));
    c.set_check_tips(if weak {
        model([
            CheckTip {
                id: "lower-mode".into(),
                text: tr("Chuyển máy ảnh sang 720p để giảm tải.", "Switch to 720p to reduce camera load."),
                action: tr("Dùng 720p", "Use 720p"),
            },
            CheckTip {
                id: "jpg".into(),
                text: tr("Dùng JPG để ảnh chiếm ít dung lượng hơn.", "Use JPG to keep photo files smaller."),
                action: tr("Dùng JPG", "Use JPG"),
            },
            CheckTip {
                id: "free-memory".into(),
                text: tr("Đóng các ứng dụng đang dùng nhiều bộ nhớ.", "Close apps that are using a lot of memory."),
                action: "".into(),
            },
        ])
    } else {
        Default::default()
    });
}

fn polish_previews(
    ui: &AppWindow,
    win: &MinimalSoftwareWindow,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    win.set_size(PhysicalSize::new(1100, 700));
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    let render = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().map(|_| ())
    };
    let snap = |name: &str| {
        render()?;
        write_snapshot(ui, &out.join(format!("{name}.png")), 1100, 700)
    };
    let settle = || {
        render()?;
        std::thread::sleep(std::time::Duration::from_millis(30));
        render()?;
        std::thread::sleep(std::time::Duration::from_millis(190));
        render()
    };

    render()?;
    b.set_exit_asking(true);
    settle()?;
    snap("exit")?;
    b.set_exit_asking(false);
    render()?;
    b.set_shots(model((0..4).map(|n| ShotInfo {
        image: art::landscape(200, 150, n), ready: true,
    })));
    b.set_screen(Screen::Editor);
    b.set_exit_unsaved(true);
    b.set_exit_asking(true);
    settle()?;
    snap("exit-unsaved")?;
    b.set_exit_saving(true);
    snap("exit-saving")?;
    b.set_exit_saving(false);
    b.set_exit_asking(false);

    b.set_screen(Screen::Booth);
    render()?;
    pointer(ui, 970., 88., true);
    snap("backdrops-empty")?;
    b.set_backdrops(backdrop_samples());
    b.set_background_index(-1);
    b.set_backdrop_id("backdrop-1".into());
    render()?;
    pointer(ui, 930., 310., false);
    snap("backdrops")?;
    pointer(ui, 250., 70., false);

    populate_settings(ui, false);
    b.set_screen(Screen::Settings);
    c.set_page(SettingsPage::Performance);
    c.set_check_state(CheckState::None);
    snap("check-none")?;
    c.set_check_step("Đang đo card đồ hoạ…".into());
    c.set_check_progress(0.56);
    c.set_check_state(CheckState::Running);
    snap("check-running")?;
    c.set_check_state(CheckState::Done);
    for (lang, tag) in [("", "vi"), ("en", "en")] {
        slint::select_bundled_translation(lang)?;
        system_check_sample(&c, tag == "en", false);
        snap(&format!("check-done-{tag}"))?;
    }
    slint::select_bundled_translation("")?;
    system_check_sample(&c, false, true);
    render()?;
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(670., 540.), delta_x: 0., delta_y: -82.,
    });
    settle()?;
    snap("check-done-weak")?;

    let groups = sample_photo_groups();
    library_fixture(&b, false, &[]);
    b.set_screen(Screen::Library);
    b.set_photo(groups[0].1[0].clone());
    b.set_photo_position(1);
    b.set_photo_view(art::strip(400, 0));
    b.set_photo_open(true);
    render()?;
    key(ui, &slint::SharedString::from(Key::Delete));
    snap("confirm-delete")?;
    Ok(())
}

fn populate_update(c: &Config<'_>, english: bool) {
    c.set_version("1.3.0".into());
    c.set_update_version("1.4.0".into());
    c.set_update_date("24.12.2026".into());
    c.set_update_size("83 MB".into());
    c.set_update_when(if english {
        "Checked at 23:50 on 22 Dec 2026"
    } else {
        "Kiểm tra lúc 23:50, 22.12.2026"
    }.into());
    c.set_update_notes(model([
        ("Chọn ảnh nền riêng cho màn chụp và màn ghép ảnh.",
         "Use your own backdrops in the booth and collage editor."),
        ("Kiểm tra cấu hình máy và nhận gợi ý điều chỉnh để hình xem trước mượt hơn.",
         "Check your computer and get suggestions for settings that can make the live preview smoother."),
        ("Chọn nhiều ảnh trong thư viện và sao chép cả nhóm cùng lúc.",
         "Select multiple photos in the library and copy them together."),
        ("Cải thiện cách cuộn khi làm việc với thư viện nhiều ảnh.",
         "Smoother scrolling in libraries with many photos."),
    ].map(|(vi, en)| if english { en.into() } else { vi.into() })));
    c.set_update_hint(if english {
        "If you run the app from a copied folder, the installer may ask you to choose an installation location."
    } else {
        "Nếu đang chạy từ thư mục chép tay, bộ cài có thể hỏi bạn muốn cài ở đâu."
    }.into());
}

fn update_previews(
    ui: &AppWindow,
    win: &MinimalSoftwareWindow,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    win.set_size(PhysicalSize::new(1100, 700));
    let b = ui.global::<Booth>();
    let c = ui.global::<Config>();
    let render = || {
        platform::update_timers_and_animations();
        ui.window().take_snapshot().map(|_| ())
    };
    let snap = |name: &str| {
        render()?;
        write_snapshot(ui, &out.join(format!("{name}.png")), 1100, 700)
    };
    populate_settings(ui, false);
    populate_update(&c, false);
    b.set_screen(Screen::Settings);
    c.set_page(SettingsPage::About);
    c.set_update_state(UpdateState::Latest);
    snap("update-latest")?;

    c.set_has_update(true);
    c.set_update_state(UpdateState::Available);
    snap("update-available")?;
    c.set_update_progress(35. / 83.);
    c.set_update_progress_text("35 / 83 MB".into());
    c.set_update_state(UpdateState::Downloading);
    snap("update-downloading")?;
    c.set_update_state(UpdateState::Ready);
    snap("update-ready")?;
    c.set_update_error("Mất kết nối trong lúc tải. Hãy kiểm tra mạng rồi thử lại.".into());
    c.set_update_state(UpdateState::Failed);
    snap("update-failed")?;

    slint::select_bundled_translation("en")?;
    populate_settings(ui, true);
    populate_update(&c, true);
    c.set_update_state(UpdateState::Available);
    snap("update-available-en")?;
    slint::select_bundled_translation("")?;
    c.set_update_state(UpdateState::Ready);
    b.set_screen(Screen::Booth);
    snap("update-badge")?;

    b.set_shots(model((0..4).map(|n| ShotInfo {
        image: art::landscape(200, 150, n), ready: true,
    })));
    b.set_screen(Screen::Editor);
    b.set_exit_unsaved(true);
    b.set_exit_updating(true);
    b.set_exit_asking(true);
    render()?;
    std::thread::sleep(std::time::Duration::from_millis(30));
    render()?;
    std::thread::sleep(std::time::Duration::from_millis(190));
    snap("exit-updating")?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Headless(win.clone())))?;
    let framing = std::env::args().any(|arg| arg == "--framing");
    let out = if framing {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("framing-previews")
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/previews")
    };
    std::fs::create_dir_all(&out)?;
    let ui = AppWindow::new()?;
    slint::select_bundled_translation("")?;
    let b = ui.global::<Booth>();
    populate(&b);
    wire_preview_shortcuts(&ui);
    ui.show()?;
    let args: Vec<_> = std::env::args().collect();
    if framing {
        win.set_size(PhysicalSize::new(1100, 700));
        b.set_timer_seconds(3);
        b.set_aim_available(true);
        b.set_zoom_available(true);
        b.set_zoom(0.35);
        b.set_zoom_text("1.5×".into());
        ui.window().take_snapshot()?;
        pointer(&ui, 652., 584., true);
        pointer(&ui, 300., 200., false);
        for (lang, code) in [("", "vi"), ("en", "en")] {
            slint::select_bundled_translation(lang)?;
            if code == "en" { populate_english_samples(&b); }
            for (name, aim, left) in [
                ("full", true, true), ("limited", true, false), ("zoom", false, true),
            ] {
                b.set_aim_available(aim);
                b.set_aim_left(left);
                write_snapshot(&ui, &out.join(format!("{name}-{code}.png")), 1100, 700)?;
            }
        }
        ui.hide()?;
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--effects") {
        effects::previews(&ui, &win, &out)?;
        ui.hide()?;
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--updates") {
        update_previews(&ui, &win, &out)?;
        ui.hide()?;
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--polish") {
        polish_previews(&ui, &win, &out)?;
        ui.hide()?;
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--follow-up") {
        follow_up_previews(&ui, &win, &out)?;
        ui.hide()?;
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--settings") {
        settings_previews(&ui, &win, &out)?;
        ui.hide()?;
        return Ok(());
    }
    let sizes = [(1280, 800), (1920, 1080)];
    let snap = |name: &str| -> Result<(), Box<dyn std::error::Error>> {
        for (w, h) in sizes {
            win.set_size(PhysicalSize::new(w, h));
            snapshot(&ui, &out, name, w, h)?;
        }
        Ok(())
    };
    let toast_preview = |name: &str, text: &str| -> Result<(), Box<dyn std::error::Error>> {
        b.set_toast(text.into());
        platform::update_timers_and_animations();
        ui.window().take_snapshot()?;
        // Let the entrance animation finish before capturing the settled layout.
        std::thread::sleep(std::time::Duration::from_millis(260));
        snap(name)?;
        win.set_size(PhysicalSize::new(1100, 700));
        snapshot(&ui, &out, name, 1100, 700)?;
        b.set_toast("".into());
        Ok(())
    };
    let sizes3 = [(1100, 700), (1280, 800), (1920, 1080)];
    let snap3 = |name: &str| -> Result<(), Box<dyn std::error::Error>> {
        for (w, h) in sizes3 {
            win.set_size(PhysicalSize::new(w, h));
            // Let responsive bindings (e.g. set-photo-columns) settle before capturing.
            platform::update_timers_and_animations();
            let _ = ui.window().take_snapshot()?;
            snapshot(&ui, &out, name, w, h)?;
        }
        Ok(())
    };
    snap("booth")?;
    for (w, h) in [(1100, 700), (2560, 1440)] {
        win.set_size(PhysicalSize::new(w, h));
        snapshot(&ui, &out, "booth", w, h)?;
    }
    b.set_flash_on(false);
    snap3("booth-flash-off")?;
    b.set_flash_on(true);
    let narrow = |name: &str| {
        win.set_size(PhysicalSize::new(1100, 700));
        snapshot(&ui, &out, name, 1100, 700)
    };
    b.set_gesture_on(true);
    narrow("gesture-on")?;
    b.set_gesture_on(false);
    narrow("gesture-off")?;
    b.set_gesture_on(true);
    b.set_timer_seconds(0);
    narrow("gesture-timer0")?;
    b.set_timer_seconds(3);
    b.set_layout_id("grid6".into());
    b.set_shot_total(6);
    b.set_shots(model((0..6).map(|_| ShotInfo::default())));
    narrow("gesture-6shots")?;
    b.set_layout_id("strip4".into());
    b.set_shot_total(4);
    b.set_shots(model((0..4).map(|_| ShotInfo::default())));
    b.set_gesture_on(false);
    key(&ui, "6");
    b.set_camera_rotation(270);
    b.set_pose_on(true);
    b.set_pose_match(0.65);
    snap("pose")?;
    narrow("pose")?;
    b.set_show_stats(true);
    b.set_pose_match(0.8);
    b.set_pose_hint("Đúng dáng rồi!".into());
    toast_preview("pose-match", "Đã bật gợi ý tạo dáng")?;
    b.set_show_stats(false);
    b.set_capturing(true);
    b.set_countdown(3);
    narrow("pose-countdown")?;
    b.set_countdown(0);
    b.set_capturing(false);
    b.set_pose_people(0);
    b.set_pose_hint("Lùi lại một chút để cả người nằm trong khung gợi ý.".into());
    b.set_pose_match(0.);
    b.set_poses(model([PoseInfo {
        id: "solo".into(),
        name: "Chào buổi sáng".into(),
        people: 1,
        tip: "Đứng thẳng, nhìn vào ống kính và giơ một tay lên chào.".into(),
        thumb: slint::Image::load_from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/pose.svg"),
        )?,
        ..Default::default()
    }]));
    b.set_pose_on(false);
    narrow("pose-empty")?;
    b.set_camera_rotation(0);
    b.set_makeup_style(3);
    key(&ui, "1");
    narrow("makeup-manual")?;
    b.set_makeup_style(0);
    key(&ui, "2");
    snap("filters")?;
    key(&ui, "3");
    b.set_auto_tone(true);
    snap3("color")?;
    b.set_auto_tone(false);
    snap3("color-auto-off")?;
    b.set_auto_tone(true);
    key(&ui, "4");
    snap("background")?;
    key(&ui, "5");
    snap("ar")?;
    key(&ui, "1");
    b.set_show_stats(true);
    snap("stats")?;
    b.set_using_still(true);
    toast_preview("booth-toast", "Đã chọn 4 ảnh, bấm chụp để ghép lần lượt.")?;
    b.set_using_still(false);
    b.set_show_stats(false);
    b.set_camera_state(CameraState::Starting);
    snap("starting")?;
    b.set_camera_state(CameraState::Error);
    snap("error")?;
    b.set_cameras(Default::default());
    b.set_camera_modes(Default::default());
    b.set_camera_state(CameraState::NoCamera);
    snap("no-camera")?;
    populate(&b);
    b.set_shots(model((0..4).map(|n| ShotInfo {
        image: art::landscape(200, 150, n),
        ready: n < 2,
    })));
    b.set_capturing(true);
    b.set_countdown(3);
    b.set_shot_index(2);
    snap("countdown")?;
    b.set_capturing(false);
    b.set_countdown(0);
    b.set_shots(model((0..4).map(|n| ShotInfo {
        image: art::landscape(200, 150, n),
        ready: true,
    })));
    b.set_screen(Screen::Editor);
    b.set_placed(model([PlacedSticker {
        uid: 1,
        image: art::flower(0),
        x: 0.8,
        y: 0.455,
        size: 0.32,
        rotation: 0.,
        ratio: 1.,
    }]));
    snap3("editor")?;
    key(&ui, "2");
    b.set_reprocessing(true);
    snap("adjustments")?;
    narrow("adjustments")?;
    b.set_reprocessing(false);
    key(&ui, "1");
    b.set_using_still(true);
    b.set_show_stats(true);
    b.set_composing(true);
    toast_preview("editor-toast", "Đã lưu May-Booth-20261222-175500.png")?;
    b.set_composing(false);
    b.set_show_stats(false);
    b.set_using_still(false);
    b.set_selected_sticker(1);
    key(&ui, "3");
    snap("stickers")?;
    key(&ui, "4");
    b.set_selected_sticker(-1);
    snap("caption")?;

    // Library screen previews (populated multi-group grid, empty state, and lightbox).
    let groups = Rc::new(sample_photo_groups());
    let total_photos: i32 = groups.iter().map(|(_, items)| items.len() as i32).sum();
    let ui_weak = ui.as_weak();
    let groups_cb = groups.clone();
    b.on_set_photo_columns(move |cols| {
        if let Some(u) = ui_weak.upgrade() {
            let booth = u.global::<Booth>();
            if booth.get_photo_count() > 0 {
                booth.set_photo_rows(build_photo_rows(&groups_cb, cols.max(1) as usize));
            }
        }
    });
    b.set_photo_count(total_photos);
    b.set_photo_summary("12 ảnh · 51,1 MB".into());
    b.set_photo_scanning(false);
    b.set_photo_rows(build_photo_rows(&groups, 5));
    b.set_screen(Screen::Library);
    snap3("library")?;

    // Hover state on the first photo tile (reveals the top-right delete icon button).
    for (w, h) in sizes3 {
        win.set_size(PhysicalSize::new(w, h));
        platform::update_timers_and_animations();
        let _ = ui.window().take_snapshot()?;
        ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: LogicalPosition::new(140., 240.),
        });
        snapshot(&ui, &out, "library-hover", w, h)?;
    }

    // Open sort dropdown preview at all three resolutions.
    for (w, h) in sizes3 {
        win.set_size(PhysicalSize::new(w, h));
        platform::update_timers_and_animations();
        let _ = ui.window().take_snapshot()?;
        let pad = if w >= 1500 { 32. } else { 24. };
        let header_h = if w >= 1500 { 52. } else { 48. };
        // Right side: [Picker 196] [8] [Order ~144] [8] [Mở thư mục ~126] [pad]
        let picker_x = w as f32 - pad - 380.;
        let picker_y = header_h + 28.;
        let pos = LogicalPosition::new(picker_x, picker_y);
        ui.window().dispatch_event(WindowEvent::PointerMoved { position: pos });
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: PointerEventButton::Left,
        });
        snapshot(&ui, &out, "library-sort-open", w, h)?;
        key(&ui, &slint::SharedString::from(Key::Escape));
        platform::update_timers_and_animations();
    }

    let featured = groups[0].1[2].clone();
    b.set_photo(featured);
    b.set_photo_position(3);
    b.set_photo_view(art::strip(400, 2));
    b.set_photo_loading(false);
    b.set_photo_open(true);
    snap3("lightbox")?;

    // Delete confirmation dialog over Lightbox (triggered via Delete key).
    key(&ui, &slint::SharedString::from(Key::Delete));
    snap3("lightbox-delete")?;
    key(&ui, &slint::SharedString::from(Key::Escape));

    b.set_photo_loading(true);
    win.set_size(PhysicalSize::new(1280, 800));
    snapshot(&ui, &out, "lightbox-loading", 1280, 800)?;
    b.set_photo_loading(false);
    b.set_photo_open(false);

    b.set_photo_count(0);
    b.set_photo_summary("0 ảnh".into());
    b.set_photo_rows(Default::default());
    snap3("library-empty")?;

    ui.hide()?;
    Ok(())
}
