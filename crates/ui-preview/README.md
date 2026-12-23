# Xem thử Mây Booth

Gói độc lập này biên dịch trực tiếp giao diện trong `app/ui/app.slint`. Slint dùng cửa sổ ảo và trình kết xuất phần mềm. Ảnh phong cảnh, dải ảnh và nhãn dán đều do mã Rust tạo. Không cần máy ảnh, mô hình AI hay `pb-engine`.

Chạy trong PowerShell từ thư mục gốc của dự án với Rust stable gnullvm.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target-ui'
cargo test --locked --manifest-path crates/ui-preview/Cargo.toml
cargo run --locked --manifest-path crates/ui-preview/Cargo.toml
cargo run --locked --manifest-path crates/ui-preview/Cargo.toml -- --settings
cargo run --locked --manifest-path crates/ui-preview/Cargo.toml -- --follow-up
cargo run --locked --manifest-path crates/ui-preview/Cargo.toml -- --polish
cargo run --locked --manifest-path crates/ui-preview/Cargo.toml -- --updates
cargo run --locked --manifest-path crates/ui-preview/Cargo.toml -- --effects
```

Lệnh thứ hai tạo lại các tệp PNG trong `docs/previews/` ở 1280×800 và 1920×1080. Các ảnh `booth`, `pose`, `pose-match` và `adjustments` còn có bản 1100×700. Màn chụp có thêm bản 2560×1440. Dáng người, độ khớp và số đo hiệu năng trong ảnh là dữ liệu mẫu.

Lệnh có `--settings` xuất cả bảy trang Cài đặt bằng tiếng Việt và tiếng Anh, cùng màn chụp, ghép ảnh và thư viện bằng tiếng Anh ở 1100×700.

Lệnh có `--follow-up` xuất ảnh 1100×700 cho thao tác đổi phím tắt, hover trong Cài đặt, thông tin máy, màn khởi động, xác nhận thoát và chế độ chọn nhiều ảnh.

Lệnh có `--polish` xuất ảnh 1100×700 cho hộp thoát, xác nhận xoá ảnh, ảnh nền của bạn và đánh giá cấu hình.

Lệnh có `--updates` xuất ảnh 1100×700 cho các trạng thái cập nhật, chấm báo bản mới và hộp hỏi lưu ảnh trước khi cập nhật.

Lệnh có `--effects` xuất ảnh nút thêm và Thư viện hiệu ứng ở 1100×700 và 1920×1080. Các cảnh gồm ba mục, bản tiếng Anh, lúc tải danh sách, lỗi có hoặc không có dữ liệu cũ và mục trống.

Kiểm thử gửi sự kiện chuột và bàn phím đến cửa sổ Slint ở 1100×700 và 1280×800, kiểm tra các giá trị và lời gọi qua `Booth` và `Config`. Kiểm thử cũng đối chiếu chuỗi Slint với bản dịch tiếng Anh. Nếu thay đổi bố cục, kiểm tra lại vị trí bấm trong `src/tests.rs`.
