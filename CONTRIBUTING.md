# Đóng góp cho Mây Booth

[English](CONTRIBUTING.en.md)

Báo lỗi hoặc đề xuất ở [Issues](https://github.com/D-Jukie/maybooth/issues). Muốn sửa mã với thay đổi lớn, hãy mở issue để trao đổi trước.

## Góp hiệu ứng cho Thư viện

Bộ lọc, AR và dáng chụp chỉ gồm tệp JSON và hình, không cần viết mã. Khi được duyệt, mọi người dùng tải được ngay trong app, kèm tên bạn.

1. Fork kho này, tạo thư mục `library/filters/<id>`, `library/ar/<id>` hoặc `library/poses/<id>`. `<id>` gồm chữ thường, số và gạch ngang, ví dụ `nang-da-lat`.
2. Viết `item.json` và thêm hình theo [docs/ASSETS.md](docs/ASSETS.md), mục "Thư viện hiệu ứng". Cách nhanh nhất là chép một hiệu ứng có sẵn rồi sửa.
3. Ghi tên bạn (không bắt buộc), tối đa 24 ký tự:

   ```json
   { "name": "Nắng Đà Lạt", "name_en": "Dalat Sun", "author": "Lan Anh", "cat": "natural", "temp": 0.08 }
   ```

4. Mở pull request. GitHub sẽ tự kiểm tra định dạng và dung lượng.

Một pull request chỉ nên có một hiệu ứng hoặc một bộ cùng chủ đề. Đừng sửa `library/library.json`: tệp này được ký khi phát hành.

### Kiểm tra trên máy (không bắt buộc)

Cần cài đặt như mục "Dựng từ mã nguồn" trong [README](README.md#dựng-từ-mã-nguồn).

```powershell
scripts\library.ps1 -Check
cargo run --release -p pb-engine --example still -- . anh.jpg ra.png filter=nang-da-lat
```

Lệnh thứ hai áp bộ lọc lên một tấm ảnh để bạn xem thử.

### Điều kiện

- Do bạn tự làm, hoặc bạn có quyền chia sẻ. Không dùng nhân vật, logo hay thương hiệu của người khác.
- Không có ảnh người thật, không có nội dung phản cảm hay gây thù ghét.
- Tên hiệu ứng có cả tiếng Việt và tiếng Anh.

## Giấy phép

Khi gửi pull request, bạn đồng ý phát hành phần đóng góp theo [giấy phép MIT](LICENSE) của dự án.
