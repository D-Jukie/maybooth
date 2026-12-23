<div align="center">

<img src="assets/brand/app-icon.svg" width="96" alt="">

# Mây Booth

Photobooth cho Windows: làm đẹp bằng AI, bộ lọc màu, AR và khung lễ hội ngay trên hình camera.

[![Phiên bản](https://img.shields.io/github/v/release/D-Jukie/maybooth?label=phi%C3%AAn%20b%E1%BA%A3n&color=ff6685)](https://github.com/D-Jukie/maybooth/releases/latest) [![Giấy phép MIT](https://img.shields.io/badge/gi%E1%BA%A5y%20ph%C3%A9p-MIT-ff6685)](LICENSE) ![Windows 10, 11](https://img.shields.io/badge/Windows-10%20%7C%2011-ff6685)

[**Tải về**](https://github.com/D-Jukie/maybooth/releases/latest) · [English](README.en.md)

<img src="docs/images/booth.webp" alt="Màn chụp với tai mèo AR trên hai khuôn mặt">

</div>

## Tính năng

- **Làm đẹp theo từng người:** mịn da và trang điểm riêng cho mỗi khuôn mặt, tự lấy nét theo số người.
- **34 bộ lọc màu**, tự chỉnh màu theo ánh sáng xung quanh.
- **AR và nền:** tai mèo, kính, vương miện; xoá phông hoặc thay bằng ảnh của bạn.
- **Thư viện hiệu ứng:** bấm dấu **+** để tải thêm bộ lọc, AR và dáng mới, không cần cài lại app.
- **26 khung ảnh** cho Tết, Noel, Trung thu, sinh nhật, kèm nhãn dán và chữ.
- **Chụp rảnh tay:** đặt hẹn giờ rồi ra dấu OK để bắt đầu đếm ngược, có gợi ý tạo dáng cho 1 đến 6 người.
- **Căn khung từ máy tính:** zoom và xoay đầu máy ngay trong app với DJI Pocket 4 và máy ảnh có hỗ trợ.
- **Chạy được trên máy yếu:** hình xem trước tự giảm độ nét khi card đồ hoạ vẽ không kịp, ảnh chụp vẫn đủ nét.
- **Riêng tư:** ảnh được xử lý trên máy, không gửi lên mạng.

![Năm dải ảnh với khung Noel, Tết, sinh nhật, Valentine và Y2K](docs/images/strips.webp)

![Màn ghép ảnh với khung Tết và nhãn dán](docs/images/editor.webp)

![Bảng zoom và xoay đầu máy ở màn chụp](docs/images/framing.webp)

## Cài đặt

Tải tệp `.msi` ở [bản phát hành mới nhất](https://github.com/D-Jukie/maybooth/releases/latest) và mở lên, không cần quyền quản trị. Khi có bản mới, app sẽ báo để bạn tải và cài ngay trong app.

Cần Windows 10 hoặc 11 64-bit (x86_64), card đồ hoạ hỗ trợ DirectX 12 và máy ảnh. Giao diện có tiếng Việt và tiếng Anh.

> Bộ cài chưa có chứng chỉ ký số nên Windows SmartScreen có thể cảnh báo. Chọn **More info > Run anyway** để tiếp tục.

## Dựng từ mã nguồn

Cần [rustup](https://rustup.rs) và [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw/releases) bản `ucrt-x86_64`, thêm thư mục `bin` của nó vào `PATH`. Model AI và thư viện chạy kèm đã có sẵn trong kho.

```powershell
git clone https://github.com/D-Jukie/maybooth.git
cd maybooth
rustup toolchain install stable-x86_64-pc-windows-gnullvm
$env:PATH = "$PWD\installer\vc;$env:PATH"
cargo +stable-x86_64-pc-windows-gnullvm run --release -p photobooth
```

App viết bằng [Slint](https://slint.dev), [wgpu](https://wgpu.rs) và [ONNX Runtime](https://onnxruntime.ai). Xem [kiến trúc](docs/ARCHITECTURE.md) để biết cách tổ chức mã, đóng gói và phát hành.

## Đóng góp

Báo lỗi hoặc đề xuất tính năng ở [Issues](https://github.com/D-Jukie/maybooth/issues). Pull request luôn được chào đón.

Bạn có thể góp bộ lọc, AR hoặc dáng chụp cho Thư viện hiệu ứng mà không cần viết mã, tên bạn sẽ hiện trong app. Xem [hướng dẫn đóng góp](CONTRIBUTING.md).

## Giấy phép

[MIT](LICENSE) © 2026 D-Jukie. Thành phần bên thứ ba giữ giấy phép riêng, xem [THIRD-PARTY.txt](THIRD-PARTY.txt).

<sub>Người trong ảnh minh hoạ do AI tạo, từ bộ [SFHQ](https://github.com/SelfishGene/SFHQ-dataset) (MIT).</sub>
