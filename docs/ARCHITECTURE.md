# Kiến trúc Mây Booth

## Luồng dữ liệu
```
Camera (Media Foundation: NV12, YUY2, MJPG, I420, RGB) ─► xoay cho đúng chiều
   │  Mailbox 1 ngăn: chỉ giữ khung mới nhất, không bao giờ dồn trễ
   ▼
luồng "live"  : 478 điểm mốc 3D/mặt (CPU, đồng bộ) + tự chỉnh theo ánh sáng
   │            ─► GPU: nắn mặt ► da ► màu/LUT ► nét ► nền ► AR phẳng ► AR 3D ─► texture
   │ khi "slow" rảnh                 ▲ mặt nạ da/tóc, viền người, mặt mới, kiểu làm đẹp
   ▼                                 │
luồng "slow"  : YuNet tìm mặt và kiểm chiều ảnh, mặt nạ da/tóc, tách nền, kiểu nam/nữ,
                xử lý ảnh chụp ở chất lượng cao nhất, xử lý lại khi chỉnh ở màn ghép

texture ─► Slint Image (cùng wgpu Device, không chép về RAM) ─► cửa sổ
ảnh chụp ─► luồng "studio": ghép khung (resvg/tiny-skia) ─► PNG
```

## Vì sao chọn như vậy
| Quyết định | Lý do (đo trên Core Ultra 7 270K Plus + RTX 5070 Ti) |
|---|---|
| Slint + wgpu chung một device, không webview | Khung hình không rời GPU; không tốn RAM cho trình duyệt nhúng |
| AI chạy CPU, không DirectML | DirectML tách lớp nhanh hơn (6 ms so với 37 ms) nhưng tiến trình thử tốn 380 MB so với 73 MB |
| Điểm mốc đồng bộ, tách lớp bất đồng bộ | Son, dáng mặt, AR luôn khớp đúng khung đang hiện. Mặt nạ trễ vài khung được dời theo chuyển động của mặt (`SegMotion`) |
| Mỗi mặt một phiên đơn luồng | 4 mặt mất 8,5 ms thay vì 30 ms |
| Ảnh chụp xử lý lại riêng | Mặt nạ tính đúng cho khung đó, không dùng khử nhiễu theo thời gian nên không bóng mờ |
| Thu nhỏ cửa sổ = tắt camera; màn ghép = dừng xử lý | Trả CPU/GPU cho máy |

## NPU (thử nghiệm, mặc định tắt)
- Công tắc "Dùng NPU" ở trang Hiệu năng chuyển việc nền (tìm mặt, tách da và tóc, tách nền) sang NPU Intel. Điểm mốc khuôn mặt, dấu tay và kiểu làm đẹp vẫn ở CPU.
- Chỉ hiện khi máy có NPU Intel (`sysinfo::npu`) và có `runtime/openvino/` (từ gói `onnxruntime-ep-openvino` 1.9.0 của Intel, giấy phép MIT): `onnxruntime_providers_openvino_plugin.dll`, `openvino.dll`, `openvino_intel_npu_plugin.dll`, `openvino_onnx_frontend.dll`, `tbb12.dll`, `cache.json`, `openvino_runtime.manifest` (42 MB). Thư mục này chưa có trong kho và bộ cài.
- Thư viện chỉ nạp khi bật. Nạp lỗi thì tự tắt và báo; model nào NPU không nhận thì chạy CPU. Lần đầu driver biên dịch mỗi model 0,5–1,5 giây, các lần sau dưới 0,1 giây.
- Đã nạp thư viện NPU thì ONNX Runtime tự chọn NPU cho mọi phiên, nên `session()` phải ghi rõ `PreferCPU`.
- Đo ở 1080p, 30 hình/giây, 2 người: CPU 1,46 → 0,50 nhân; khi xoá phông 1,81 → 0,79 nhân; RAM thêm 80–120 MB. So từng model: `cargo run --release -p pb-engine --example npu_probe -- <ảnh>`.

## Chiều ảnh camera
RGB không khai báo chiều hàng (ví dụ Iriun Webcam) thì hỏi dấu của pitch trên bộ đệm 2D, không theo mặc định "từ dưới lên" của Windows: mặc định này làm hình Iriun bị ngược.
Ngoài ra `Upright` (engine.rs) cho YuNet chấm điểm mặt ở bốn hướng (`Detector::upright`), hướng điểm cao nhất là đứng thẳng: 18/18 ảnh thử đúng.
Góc nghiêng YuNet báo cho mặt lộn ngược luôn gần 0° nên không dùng được. Người dùng bấm nút Xoay thì tự xoay tắt trong phiên đó. Kết quả được nhớ theo từng camera.

## Tự giảm cỡ hình xem trước (`preview.rs`)
- Đo thời gian card đồ hoạ vẽ mỗi khung bằng timestamp query. Quá 85% thời gian cho phép (nhịp camera, tối thiểu 25 ms) suốt 1 giây thì hạ xuống 1080, 720, 540 hoặc 360 (cạnh ngắn); đoán chắc còn dưới 60% suốt 4 giây thì nâng lại một nấc. Máy không có card đồ hoạ bắt đầu từ 360.
- Chỉ hình xem trước nhỏ đi. AI vẫn đọc khung gốc, ảnh chụp và ảnh mở từ tệp luôn vẽ đủ cỡ.
- Công tắc ở Cài đặt, Hiệu năng (`preview_auto`).

## Chỉnh phần cứng máy ảnh (`tuning.rs`)
- Chống nhấp nháy 50/60 Hz, khoá sáng, khoá nét qua `IAMVideoProcAmp` và `IAMCameraControl`. Máy ảnh không hỗ trợ mục nào thì ẩn mục đó. "Tự động" chọn tần số theo vùng của Windows (`sysinfo::mains_hz`).
- Mức khoá nhớ theo từng máy ảnh (`locks`), đặt lại khi mở. Đóng máy ảnh thì trả về như cũ để ứng dụng khác không nhận một máy ảnh bị khoá.
- **Zoom và xoay đầu máy** (nút ở màn chụp): qua `CameraControl_Pan/Tilt/Zoom`, chỉ hiện khi máy ảnh hỗ trợ. DJI Pocket 4 hỗ trợ ba mục này, nhưng không cho chỉnh sáng, nét và nhấp nháy. Số dương là sang phải, lên trên; `app/src/app/tuning.rs` đổi hướng theo lật gương và góc xoay hình.
- Bấm nhanh nhích 3°, giữ thì xoay 25° mỗi giây (zoom gần thì chậm lại), chạy theo nhịp khung hình trong luồng camera. Mỗi lần bắt đầu xoay thì đọc lại hướng thật vì người dùng có thể vừa xoay bằng tay. Zoom và hướng được nhớ theo từng máy ảnh và không trả về khi đóng.
- Lệnh gửi sang luồng camera, câu trả lời mang số thứ tự: chỉ nhận câu mới nhất để thanh đang kéo không giật lùi.

## Tự chỉnh theo môi trường (`tone.rs`)
Đo khung nhỏ 5 lần/giây: màu ánh sáng (bỏ qua vùng da để không làm nhạt màu da), độ sáng khuôn mặt, vùng cháy và vùng tối.
Kết quả là cân bằng trắng áp ngay ở bước đầu của GPU và phần cộng thêm vào thanh trượt; chuyển dần nên không nháy. Công tắc "Màu tự động theo môi trường" bật/tắt và nhớ mức cũ; "Đẹp tự động" và "Đặt lại" không đổi công tắc này.

## Làm đẹp theo nam/nữ
`Styler` đoán kiểu cho từng khuôn mặt, bỏ phiếu qua vài mức cắt và vài thời điểm. Kiểu nam: không son và má hồng, giữ góc hàm và kết cấu da, chỉ làm sạch da.
Chưa chắc thì dùng mức trang điểm nhẹ ở giữa. Người dùng chọn tay được (Nữ / Nam / Không son phấn). Không lưu gì về người trong hình.

## Tách nền
Xem trực tiếp: Longpipe medium 512×320 (~15 ms). Ảnh chụp: Longpipe large 640×400 (~25 ms).
Shader bám lại viền theo màu ảnh gốc (joint bilateral) và gỡ màu nền cũ khỏi sợi tóc. Model nạp khi cần, lâu không dùng thì nhả RAM.

## Ảnh chụp
Mỗi lần chụp lấy tối đa 6 khung trong 260 ms, chọn khung nét nhất có mắt mở, gộp tới 4 khung để giảm nhiễu (chỗ chuyển động giữ nguyên khung chính).
Khung gốc đi kèm mặt nạ (`Raw`) được giữ trong phiên để đổi làm đẹp, màu, nền, AR ngay ở màn ghép mà không cần chụp lại.

## Gợi ý tạo dáng (`pose.rs`)
36 dáng cho 1 đến 6 người trong `assets/poses`. Chọn nhóm dáng theo số mặt đang thấy, xếp theo cự ly và cách đứng, so vị trí đầu với nét dẫn để nhắc "lùi lại", "sát nhau hơn".
Chỉ so vị trí khuôn mặt; app không kiểm tra tay đã đúng dáng chưa.

## Chụp bằng dấu OK (`hand.rs`)
Luồng "gesture" nhìn khoảng 8 lần/giây: tìm lòng bàn tay ► 21 điểm mốc ► xét hình dạng ngón (`is_ok`). Ngoài cả khung còn soi riêng quanh từng khuôn mặt để thấy tay người đứng xa.
Giữ dấu khoảng 0,35 giây mới tính, phải hạ tay rồi mới tính lần nữa (`Trigger`). Chỉ chạy khi nút bật, có hẹn giờ, đang xem camera và chưa chụp (`gesture_ready`); tắt thì luồng ngủ và nhả model.
Đo trên ảnh HaGRID không dùng để chọn ngưỡng: nhận đúng 143/150 dấu OK, nhầm 0/1020 ảnh của 17 cử chỉ khác. Đo lại: `cargo run --release -p pb-engine --example hand_probe -- <thư mục>`.

## Thư viện ảnh đã chụp (`library.rs`, `app/src/app/library.rs`)
Đọc thư mục lưu ảnh, sắp theo ngày, giờ trong ngày, dung lượng, kích thước, tên. Giờ chụp lấy từ tên tệp, không có thì lấy ngày sửa tệp.
Chỉ tải ảnh nhỏ của ô đang thấy (tối đa 3 luồng, giữ 260 ảnh), rời màn này thì trả hết bộ nhớ. Mỗi 0,5 giây xem thư mục có đổi không để tự cập nhật.
Xoá luôn hỏi lại rồi chuyển vào Thùng rác (`recycle`); ổ không có Thùng rác thì Windows tự cảnh báo trước khi xoá hẳn.

Chọn nhiều ảnh: `chosen` giữ uid, đổi kiểu sắp xếp hay quét lại thư mục không mất lựa chọn. Chọn/bỏ chỉ cập nhật đúng ô đó. Xoá nhiều là một lượt `recycle`, hoàn tác được trong Thùng rác bằng một lần.

## AR 3D (`ar3d/`)
Khớp tư thế đầu 6 bậc tự do từ điểm mốc 3D, dựng lưới 3D có ánh sáng, bóng và lông; đầu người che vật ở phía sau. Dưới 0,4 ms GPU cho 4 mặt.

## Lấy nét theo người
`pick_focus` (engine.rs) chọn người chính: mặt rộng từ khoảng nửa mặt lớn nhất trở lên. Độ nét từng người chuyển mượt (`ease_focus`).
Shader chia mỗi điểm ảnh cho khuôn mặt gần nhất (`in_focus`): người chính giữ nét và tăng nét mắt/tóc, còn lại mờ theo nền.
Đây là lấy nét bằng xử lý ảnh; ống kính của webcam vẫn do webcam tự lấy nét.

## Mã nguồn
- `crates/pb-engine`: camera, ai, geom (nắn mặt, AR phẳng), ar3d, library, hand, tone, pose, gpu (`shader.wgsl`), filters, params, compose, engine (điều phối).
- `app/src`: `app.rs` nối giao diện, `store.rs` cài đặt, `selftest.rs` kịch bản kiểm thử (chỉ khi bật feature `selftest`).
- `app/ui`: giao diện Slint. Hợp đồng dữ liệu: `bridge.slint`.

Thêm bộ lọc: một dòng trong `filters.rs`. Thêm thanh trượt: một dòng trong `params.rs` + dùng trong shader; giao diện tự hiện.
Thêm khung/sticker/AR: chỉ thêm tệp trong `assets/` (xem `ASSETS.md`), không cần biên dịch lại.

## Lệnh
```
cargo run --release -p photobooth
cargo test --release -p pb-engine           # gồm quét mọi nhánh GPU, dựng mọi tài nguyên
powershell -ExecutionPolicy Bypass -File scripts/package.ps1   # tạo dist/MayBooth
```
Kiểm thử không cần camera: `cargo run --release -p photobooth --features selftest` với `PB_TEST=<tệp kịch bản>`, cú pháp ở đầu `selftest.rs`.
Biến môi trường: `PB_BACKEND=vulkan` đổi backend đồ hoạ.

## Dữ liệu người dùng
Ảnh: `Pictures\Photobooth`. Cài đặt và `error.log`: `%APPDATA%\MayBooth`. Hiệu ứng tải thêm: `%LOCALAPPDATA%\MayBooth\library`. Kết nối mạng chỉ dùng để kiểm tra và tải bản mới (mục "Cập nhật phiên bản") và hiệu ứng (mục "Thư viện hiệu ứng").

## Mở và thoát app
- `app::start` hiện màn chờ ngay (cửa sổ có sau khoảng 0,5 giây), luồng `startup` nạp khung, sticker, AR, dựng engine; `ready` tạo `App` trên luồng giao diện. Lỗi khởi động trả về `main` qua `startup_error`.
- Màn chờ tắt khi khung hình đầu tiên đã lên, khi biết là không có camera hoặc camera lỗi, muộn nhất 8 giây.
- Nút đóng cửa sổ: `ask_exit` hiện hộp hỏi (đang ở màn chờ thì đóng luôn). `edits` khác `saved_edits` nghĩa là tấm ghép còn thay đổi chưa lưu. Thoát lúc đang ghi tệp thì `shutdown` đợi ghi xong.

## Ảnh nền tự tải lên
`app/src/app/backdrops.rs`. Ảnh được chép vào `%APPDATA%\MayBooth\backgrounds` (`<id>.jpg` tối đa 2560 px, `<id>.thumb` là JPEG 240×150);
xoá trong app chỉ xoá bản chép. Lúc chọn, `Gpu::backdrop` đưa ảnh lên GPU kèm mip rồi bỏ khỏi RAM; `Settings.backdrop` giữ `Arc` nên
hình trực tiếp, ảnh chụp và ảnh chỉnh lại dùng chung một texture. Shader cắt giữa cho kín khung, không lật gương, "Xoá phông" làm mờ cả ảnh nền.
Giống màu nền: mở lại app thì về nền thật, danh sách ảnh vẫn còn.

## Đánh giá cấu hình
`pb_engine::bench::run` chạy thử đúng các bước thật trên hình 1080p tự tạo (bám mặt, tách nền, vẽ GPU, xử lý ảnh chụp), khoảng 3 giây trên máy khoẻ.
`app/src/app/check.rs` xếp mức 0..3 và lập gợi ý; hình trực tiếp nghỉ trong lúc đo. Kết quả lưu ở `settings.json` (`check`),
chỉ dùng lại khi CPU và card vẫn như cũ. RAM, máy ảnh, ổ đĩa luôn đọc theo lúc đang xem.

## Phím tắt (`app/src/app/shortcuts.rs`)
- Bảng `ACTIONS` là mặc định; `settings.json` chỉ ghi phím đã đổi (`"save": "ctrl+shift+s"`). Giao diện hỏi `Config.find-shortcut` thay vì so phím trực tiếp.
- Phím có Ctrl/Alt và F1–F12 được xét trước ô nhập chữ, phím thường xét sau. Hai hành động ở hai màn khác nhau được dùng chung phím. Esc, mũi tên, phím số chọn thẻ là cố định.

## Màn Cài đặt
- `app/src/app/settings.rs` nối global `Config` với `store.rs`. Mỗi thay đổi áp dụng ngay, ghi tệp ở nhịp 0,5 giây kế tiếp.
- Hình camera chỉ chạy ở trang Camera và Hiệu năng; các trang khác engine tạm nghỉ. Mở từ màn ghép mà có đổi thông số ảnh thì ảnh được xử lý lại khi quay về.
- Lưu ảnh: `App::write_photo` (PNG/JPG, tấm lẻ `<tên>_1`, `_2`…, tự lưu). Bấm lưu nhiều lần thì tấm lẻ chỉ ghi lại khi ảnh có đổi.
- Âm thanh (`sound.rs`) tổng hợp bằng công thức, phát từ bộ nhớ, không có tệp kèm theo.
- Khôi phục mặc định giữ ngôn ngữ và chiều gắn camera.
- Số phiên bản: `version` trong `app/Cargo.toml`. Ngày đóng gói: `scripts/package.ps1` đặt `PB_BUILD_DATE`.

## Hai ngôn ngữ
- Chữ trong `.slint`: `@tr` + `app/ui/lang/en/LC_MESSAGES/photobooth.po`, đóng sẵn vào exe. Chữ từ Rust: bảng trong `crates/pb-engine/src/lang.rs`. Tên khung, sticker, AR, dáng: `name_en`/`tip_en` trong JSON.
- Test báo lỗi khi có câu mới mà chưa dịch. Chữ in trên khung (ví dụ lời chúc Tết) là một phần của tranh, không dịch.

## Giấy phép cần nhớ
Slint dùng giấy phép Royalty-free: khi phát hành phải ghi nhận Slint (ví dụ huy hiệu "Made with Slint").
Model: YuNet MIT, MediaPipe Apache-2.0.
Bàn tay: MediaPipe bản ONNX của OpenCV Zoo, Apache-2.0 (https://huggingface.co/opencv/palm_detection_mediapipe, https://huggingface.co/opencv/handpose_estimation_mediapipe): `hand_palm.onnx`, `hand_landmarks.onnx`.
Longpipe MIT (https://huggingface.co/Longpipe/longpipe): `matting_medium.onnx`, `matting_large.onnx`.
gender_googlenet Apache-2.0 (https://huggingface.co/onnxmodelzoo/gender_googlenet), huấn luyện trên bộ ảnh Adience: `makeup_style.onnx`.
ONNX Runtime MIT. Phông chữ OFL.
Bản đầy đủ gửi kèm app: `THIRD-PARTY.txt`, tạo bằng `scripts\notices.ps1`; chạy lại khi đổi thư viện hoặc model.

## Cập nhật phiên bản
- Mỗi ngày một lần (tắt được), app tải `update.json` từ bản phát hành mới nhất trên GitHub, chỉ GET, không gửi ảnh hay thông tin máy. Mất mạng thì im lặng, thử lại sau 3 giờ. Tệp đã thấy được giữ ở `%LOCALAPPDATA%\MayBooth\updates` để lần mở sau báo lại ngay.
- `crates/pb-engine/src/update.rs`: WinHTTP (chỉ HTTPS) và CNG có sẵn của Windows. `update.json` ký bằng ECDSA P-256, khoá công khai ở `update.pub`; tệp MSI kiểm bằng SHA-256 nằm trong phần đã ký, một lần khi tải và một lần nữa ngay trước khi cài.
- `app/src/app/update.rs`: trạng thái và giao diện. `app/src/installer.rs`: exe đang chạy không thay được, nên app chép mình thành `MayBooth-helper.exe`, đóng lại; bản chép đợi app tắt, chạy `msiexec /passive`, rồi mở app mới. Cài lỗi thì báo và mở lại bản cũ.
- `update.json` ghi bộ cài theo loại máy (`x86_64`, sau này `aarch64`). App không thấy loại máy của mình thì không báo có bản mới.
- Phát hành: tăng `version` trong `app/Cargo.toml`, ghi điểm mới vào `installer/release-notes.json`, chạy `scripts\release.ps1`, rồi tạo bản phát hành trên GitHub với thẻ `v<phiên bản>` và tải lên cả hai tệp trong `dist\release-<phiên bản>`. Đừng đánh dấu "pre-release", nếu không app không thấy.
- Khoá ký nằm ngoài dự án: `%USERPROFILE%\.maybooth\release.key`, Windows mã hoá theo tài khoản. **Mất khoá thì các bản đã phát hành không nhận cập nhật nữa**: sao lưu bằng `release.ps1 -BackupKey`.
- Kiểm thử không cần mạng: bản `selftest` đọc `PB_UPDATE_URL` (http://127.0.0.1) và `PB_UPDATE_KEY`.

## Thư viện hiệu ứng
- Bộ lọc, AR và dáng tải thêm từ thư mục `library/` của kho GitHub (nhánh `main`), không cần ra phiên bản app mới. Cách viết từng loại: `docs/ASSETS.md`.
- **Đưa hiệu ứng mới lên:** thêm, sửa hoặc xoá thư mục trong `library/`, chạy `scripts\library.ps1` (kiểm tra rồi ký thành `library/library.json`), commit và push thư mục `library`. Quên ký thì app không thấy thay đổi. GitHub cần tới khoảng 5 phút để đưa tệp mới ra khắp nơi.
- **Nhận pull request hiệu ứng** (`CONTRIBUTING.md`): GitHub tự kiểm tra bằng `.github/workflows/library.yml`, người gửi không có khoá nên chưa ảnh hưởng tới app. Sau khi gộp: `git pull`, xem hình và thử bộ lọc bằng ví dụ `still`, chạy `scripts\library.ps1`, commit và push. Nếu pull request SỬA hiệu ứng đã có thì ký và push ngay sau khi gộp: trong lúc chưa ký, app sẽ từ chối tải món đó vì sai mã.
- `library.json` ký cùng khoá với `update.json`, chứa sẵn thông số của mọi hiệu ứng và SHA-256 của từng tệp hình. Chỉ có dữ liệu, không có mã chạy.
- `crates/pb-engine/src/effects.rs`: đọc danh sách, tải, kiểm mã, cài, xoá. Mỗi hiệu ứng nằm ở `<loại>/<id>.<mã nội dung>`: tải dở hoặc hỏng thì không để lại gì, bản sửa thay bản cũ. `app/src/app/effects.rs`: trạng thái hộp Thư viện, chấm đỏ (`effects_seen` trong cài đặt).
- App hỏi danh sách mỗi ngày một lần (cùng công tắc với kiểm tra bản mới) và khi mở Thư viện. Gỡ hiệu ứng khỏi kho không xoá của người đã tải.
- Thêm kiểu hiệu ứng mà app cũ không hiểu: tăng `effects::LEVEL` và ghi `"needs"` trong `item.json`; app cũ hiện "Cần bản app mới hơn".
- Kiểm thử không cần mạng: bản `selftest` đọc `PB_LIBRARY_URL` và `PB_UPDATE_KEY`; `library.ps1 -Root <thư mục> -KeyFile <khoá thử>` ký một thư viện thử.

## Bộ cài MSI
- `scripts\package.ps1 -Name MayBooth-moi` rồi `scripts\msi.ps1` → `dist\MayBooth-<phiên bản>.msi`. Phiên bản lấy từ `MayBooth.exe`. `-From` để dựng từ thư mục khác (vd. `releases\v1.2.0\MayBooth`).
- WiX 3.14.1 tự tải vào `target\wix314` (có kiểm SHA256), không cài vào máy.
- `installer\MayBooth.wxs`: cài cho một người dùng, không cần quyền quản trị, mặc định `%LOCALAPPDATA%\Programs\MayBooth`. **Không đổi `UpgradeCode`**: nhờ nó bản mới thay bản cũ. Mỗi bản phát hành phải tăng số phiên bản trong `app\Cargo.toml`.
- `installer\vc\`: 4 thư viện Visual C++ mà `onnxruntime.dll` cần, đặt cạnh exe để máy mới cài Windows cũng chạy.
- App đang mở lúc cài hoặc gỡ: bộ cài hỏi người dùng đóng, không tự đóng. Gỡ app không xoá `%APPDATA%\MayBooth` và ảnh đã chụp.
- Tệp chưa có chữ ký số nên Windows SmartScreen có thể cảnh báo khi tải từ mạng về.
