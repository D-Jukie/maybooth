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
