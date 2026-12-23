# Định dạng tài nguyên (engine đọc lúc chạy, render bằng resvg)

SVG: có `viewBox`; KHÔNG `<text>`, `<foreignObject>`, `<image>`, `<script>`, animation, CSS ngoài. Gradient, clipPath, mask OK.
Tránh `<filter>` (chậm). Mỗi file < 60 KB. Hình tự vẽ, không dùng nhân vật/thương hiệu có bản quyền.
JSON: UTF-8, tên tiếng Việt có dấu.

## Khung: `assets/frames/<id>/theme.json` + các SVG cùng thư mục
```json
{
  "id": "tet-hoa-dao", "name": "Hoa Đào", "category": "tet",
  "background": { "type": "gradient", "from": "#c8102e", "to": "#8f0a1f", "angle": 160 },
  "slot": { "radius": 0.02, "border_width": 0.006, "border_color": "#ffd77a", "shadow": 0.25 },
  "decorations": [
    { "svg": "branch.svg", "anchor": "canvas-top-left", "size": 0.55, "dx": 0.18, "dy": 0.12, "rotation": 0, "flip": false, "layer": "over" },
    { "svg": "coin.svg", "anchor": "slot-bottom-right", "slots": "odd", "size": 0.18, "dx": 0, "dy": 0, "rotation": 12, "layer": "over" }
  ],
  "footer": { "text": "Chúc Mừng Năm Mới", "color": "#ffe9b0", "font": "display", "date": true }
}
```
- `background.type`: `solid{color}` | `gradient{from,to,angle}` | `tile{svg,size,color}` (size = bề rộng ô lặp / bề rộng canvas) | `cover{svg}` (phủ kín, cắt phần thừa).
- `anchor`: `canvas-` hoặc `slot-` + `{top|center|bottom}-{left|center|right}`. `dx,dy` = độ lệch TÂM hình so với điểm neo.
  Neo `canvas-*`: size/dx/dy tính theo bề rộng canvas. Neo `slot-*`: tính theo bề rộng ô ảnh, lặp cho mỗi ô (`slots`: all|first|last|odd|even).
- `layer`: `under` (dưới ảnh) | `over` (đè lên ảnh). KHÔNG che quá ~12% diện tích mỗi ô, tránh vùng giữa ô (mặt người).
- `footer.font`: `display` | `sans` | `script`.
- Một theme phải đẹp trên MỌI bố cục: dải dọc 1×4 và 1×3 (canvas 600×1800), lưới 2×2 và 2×3 (1200×1800), ảnh đơn (1200×1500). Lề ~5% bề rộng (dải) / 4% (lưới); chân trang ~10% chiều cao.
- category: `basic` `tet` `noel` `halloween` `trungthu` `valentine` `birthday` `summer` `y2k` `cute`.

## Sticker: `assets/stickers/index.json` + `assets/stickers/<category>/<id>.svg`
`[{ "id": "heart-gloss", "name": "Tim bóng", "category": "love", "file": "love/heart-gloss.svg" }]`

## Phụ kiện AR bám mặt: `assets/ar/index.json` + SVG
`[{ "id": "cat-ears", "name": "Tai mèo", "parts": [{ "svg": "cat-ears.svg", "anchor": "head-top", "width": 1.25, "dx": 0, "dy": -0.1 }] }]`
- anchor: `head-top` `forehead` `eyes` `nose` `mouth` `chin` `left-cheek` `right-cheek`. (trái/phải theo ảnh hiển thị)
- `width`, `dx`, `dy` theo đơn vị BỀ RỘNG KHUÔN MẶT, trong hệ trục xoay theo đầu; dx,dy lệch tâm hình; dy âm = lên trên.
- Tai trái/phải gộp chung một SVG đối xứng là tốt nhất.

## Icon: `assets/icons/<name>.svg`
24×24, nét trắng `#fff` stroke 1.75, bo tròn (UI dùng `colorize`). Tên cần có:
camera, camera-off, flip, timer, sparkles, face, lips, palette, sliders, wand, blur, layout, frame, sticker, image, folder, download, copy, undo, close, check, trash, rotate, plus, chevron-left, chevron-right, eye, gauge, settings, calendar, text, refresh, glasses, compare

## Dáng gợi ý: `assets/poses/`
`index.json` là mảng: `{ "id", "name", "people": 1..6, "framing": "close"|"half", "tip", "heads": [[x, y, size, tilt], …] }`
- `guides/<id>.svg` (viewBox `0 0 1000 1000`, nền trong suốt): nét dẫn để người dùng đứng khớp vào. Đáy ảnh = đáy khung hình.
- `thumbs/<id>.svg` (viewBox `0 0 400 400`): hình minh hoạ nhỏ.
- `heads`: đúng `people` phần tử, tâm khuôn mặt và bề rộng mặt chuẩn hoá theo khung 1000 (0..1), tilt = độ nghiêng đầu (độ, dương = nghiêng theo chiều kim đồng hồ). Phải trùng khớp vị trí đầu vẽ trong guide.
- `framing`: `close` = thấy từ vai/ngực trở lên (mặt rộng 0.22–0.34 khung), `half` = thấy tới hông (mặt rộng 0.11–0.2).

## Thư viện hiệu ứng: `library/` (tải thêm trong app, KHÔNG nằm trong bộ cài)
Mỗi hiệu ứng một thư mục `library/<loại>/<id>/` với `<loại>` = `filters` | `ar` | `poses`. `<id>` chữ thường, số, gạch ngang; không trùng id có sẵn trong app.
Tên tệp: `[a-z0-9.-]`. Mọi hiệu ứng có `item.json` (UTF-8), bắt buộc `name`, `name_en`.
Người đóng góp ghi tên bằng `"author": "Lan Anh"` (tối đa 24 ký tự: chữ, số, dấu cách, `. - _ @ '`), thẻ trong Thư viện hiện "bởi Lan Anh". Hiệu ứng của dự án thì không ghi. Thêm `"needs": n` khi cần mức hỗ trợ cao hơn (hiện là 1, không cần ghi).
`library/library.json` là danh sách đã ký, tạo bằng `scripts\library.ps1`; không sửa tay.
Thêm, sửa, xoá thư mục rồi chạy `scripts\library.ps1` (kiểm tra + ký) và push là xong. `-Check`: chỉ kiểm tra, không cần khoá. Gửi từ bên ngoài: xem `CONTRIBUTING.md`.
Xem thử bộ lọc trên một tấm ảnh: `cargo run --release -p pb-engine --example still -- . anh.jpg ra.png filter=<id>`. Tạo `thumb.webp` cho AR 3D: `cargo run --release -p pb-engine --example ar3d_preview -- --thumb library/ar/<id>`.

### Bộ lọc: chỉ `item.json`
```json
{ "name": "Kem Dâu", "name_en": "Strawberry Cream", "cat": "korea", "exp": 0.1, "con": -0.05, "sat": 0.95, "temp": 0.03, "tint": 0.05,
  "fade": 0.04, "roll": 0.5, "lift": [0,0,0], "gain": [1,1,1], "sh": [0,0], "hi": [0,0], "green": [0,1], "blue": [0,1], "mono": [0.3,0.6,0.1], "fx": [0,0,0,0] }
```
Bỏ trống = giá trị mặc định (không đổi màu). Ý nghĩa từng số: `Look` trong `crates/pb-engine/src/filters.rs`. `mono` chỉ có ở lọc đen trắng.
`cat`: `natural` `korea` `film` `cinema` `retro` `mono` `festive`. App tự vẽ hình xem trước trên ảnh phong cảnh mẫu `assets/filters/sample.webp`.

### Dáng: `item.json` + `guide.svg` + `thumb.svg`
`{ "name", "name_en", "people", "framing", "tip", "tip_en", "heads" }`, luật vẽ như mục "Dáng gợi ý" ở trên.

### AR hình phẳng: `item.json` + các SVG
`{ "name", "name_en", "parts": [ … ] }`, `parts` như mục AR ở trên. Hình xem trước = SVG của phần đầu tiên, hoặc `thumb.svg` nếu có.

### AR 3D: `item.json` + `model.glb` + `thumb.webp`
`{ "name", "name_en", "model": "model.glb", "fit": "glasses" | "hat" | "headband" | "halo" | "face" }`
- glTF 2.0 nhị phân, trục chuẩn glTF: X sang phải, Y lên trên, Z hướng về người xem. Gốc = sống mũi giữa hai mắt; 1 đơn vị = bề rộng hai gò má.
- Tối đa 2 MB, 60 000 đỉnh. Chưa đọc hoạ tiết ảnh (texture): màu theo vật liệu hoặc màu đỉnh.
- `thumb.webp`: 320×320 nền trong suốt, < 60 KB.
