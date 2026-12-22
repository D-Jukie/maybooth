# Mây Booth

App chụp ảnh photobooth trên Windows: làm đẹp bằng AI, bộ lọc màu, khung lễ hội và sticker, tất cả ngay trên hình camera trực tiếp. Mọi thứ được xử lý trên máy, không gửi ảnh đi đâu.

Phiên bản hiện tại: **1.2.0**. Giao diện tiếng Việt và tiếng Anh.

## Tính năng chính
- Làm đẹp, trang điểm và phụ kiện AR theo từng khuôn mặt; tự lấy nét theo số người.
- Xoá phông, đổi màu nền hoặc dùng ảnh nền của bạn.
- Bộ lọc màu, tự chỉnh màu theo ánh sáng xung quanh.
- Gợi ý tạo dáng, chụp khi ra dấu OK, đếm ngược, đèn flash màn hình.
- Ghép ảnh vào khung (Noel, Tết, Trung thu, sinh nhật...), thêm sticker và chữ.
- Xem, sắp xếp và xoá ảnh đã chụp ngay trong app.
- Đánh giá cấu hình máy và gợi ý cách chạy mượt hơn.

## Yêu cầu
Windows 10 hoặc 11 bản 64-bit, card đồ hoạ hỗ trợ DirectX 12 và một máy ảnh.

## Dựng từ mã nguồn
Cần Rust `stable-x86_64-pc-windows-gnullvm` (bản 1.2.0 dựng bằng Rust 1.100.1) và [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw) (bản UCRT) trong `PATH`.

```powershell
cargo run --release -p photobooth                     # chạy thử
cargo test --release                                  # kiểm thử
.\scripts\package.ps1 -Name MayBooth-moi              # đóng gói vào dist\MayBooth-moi
.\scripts\msi.ps1                                     # tạo dist\MayBooth-<phiên bản>.msi
```

`msi.ps1` tự tải WiX Toolset 3.14.1 vào `target\` ở lần chạy đầu.

## Cấu trúc
| Thư mục | Nội dung |
|---|---|
| `app/` | Ứng dụng và giao diện (Slint) |
| `crates/pb-engine/` | Camera, AI, xử lý ảnh trên GPU (wgpu), ghép ảnh |
| `crates/ui-preview/` | Xem thử và kiểm thử giao diện không cần camera |
| `assets/` | Mô hình AI, khung, sticker, phụ kiện AR, dáng, phông chữ, biểu tượng |
| `runtime/` | ONNX Runtime |
| `installer/`, `scripts/` | Bộ cài MSI và lệnh đóng gói |
| `docs/` | [Kiến trúc](docs/ARCHITECTURE.md), [tài nguyên](docs/ASSETS.md), [thiết kế](docs/DESIGN.md) |

Nguồn và giấy phép của các thành phần bên thứ ba: xem mục "Giấy phép cần nhớ" trong [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
