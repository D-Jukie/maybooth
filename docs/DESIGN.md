# Mây Booth — Hướng Dẫn Mỹ Thuật & Giao Diện

## 1. Ý tưởng thẩm mỹ: Tiệm Ảnh Phim Đương Đại (Warm Darkroom × Paper Tactile)
- **Nhân vật chính là khuôn mặt và tấm ảnh**: toàn bộ nền quanh camera (`bg-stage` `#0b0b0d`, `bg` `#111113`, `surface` `#19191c`) dùng xám-đen trung tính độ bão hoà gần 0 để mắt người không bị lệch cảm nhận màu da.
- **Chất liệu xúc giác**: bề mặt mờ (matte) như thân máy ảnh và buồng chụp Hàn Quốc, phân tách bằng đường viền hairline 1px (`line`), tuyệt đối không lạm dụng đổ bóng phát sáng hay kính mờ.
- **Điểm nhấn có tiết chế**: Hồng Đào Studio (`accent` `#ff7590`) cho nút chụp và lựa chọn đang bật; Vàng Giấy Ảnh (`accent-2` `#f7c873`) cho nhãn đặc biệt, đèn báo sẵn sàng và viền khung nổi bật; Trắng Giấy Ảnh (`text` `#f5f4f0`) gợi ảnh in thật.

## 2. Bố cục màn hình (1280×800 chuẩn & 1920×1080 rộng)

### Màn Chụp (`Screen.booth`)
```
1280×800  (1920×1080: giữ Top 52px, Bottom 96px, Panel phải 360px, Stage nở đầy phần giữa)
+------------------------------------------------------------------+----------------------+
| [Logo] Mây Booth   [Camera v] [Mode v] [Lật] [Mở ảnh]   [Số đo]  |  (Top Bar: 48px)     |
+------------------------------------------------------------------+----------------------+
|  STAGE (bg-stage, ~960×664 ở 1280 / ~1560×932 ở 1920)            | PANEL PHẢI (320px)   |
|  +------------------------------------------------------------+  | [Bộ lọc|Đẹp|AR]      |
|  |  scrim |  ┌──── Khung ngắm (slot-aspect) ────┐  | scrim    |  | Danh mục chip cuộn   |
|  |        |  │  live-frame + đếm ngược / flash  │  |          |  |                      |
|  |        |  │  [Giữ để so sánh] (góc dưới phải)│  |          |  | Lưới 3 cột (84px)    |
|  |        |  └──────────────────────────────────┘  |          |  | hoặc thanh trượt     |
|  +------------------------------------------------------------+  | (1 chiều / 2 chiều)  |
|  [■1] [■2] [■3] [■4]  ← dải tiến độ ảnh đã chụp (cao 56px)       | [Tự động đẹp] [Đặt lại]
+------------------------------------------------------------------+----------------------+
| [Bố cục: 1×4 | 1×3 | 2×2 | 2×3 | Đơn]   (( ● CHỤP ))   [Hẹn: 3s] |  (Bottom Bar: 88px)  |
+------------------------------------------------------------------+----------------------+
```
- **Khung ngắm (`slot-aspect`)**: vùng ngoài cắt phủ `scrim`, 4 góc vẽ móc chữ L mảnh 2px màu `text` (20px) để người chụp căn mặt dễ dàng.
- **Thanh dưới**: nút chụp đặt chính giữa trực quan dưới camera (đường kính ngoài `68px` viền `shutter-ring` 3px, lõi `54px` màu `accent`; đang chụp đổi sang hình vuông bo `r-s` màu `danger` để huỷ).

### Màn Ghép & Trang Trí (`Screen.editor`)
```
1280×800  (1920×1080: Top 52px, Dải ảnh trái 104px, Panel phải 380px, Canvas nở giữa)
+-----------------------------------------------------------------------------------------+
| [← Chụp mới]   Mây Booth · Ghép Ảnh          [Mở thư mục]  [Sao chép]  [Lưu ảnh PNG ★]  |
+----------+-------------------------------------------------------+----------------------+
| ẢNH CHỤP |  CANVAS TẤM GHÉP (bg-stage, lề tối thiểu 24px)        | PANEL PHẢI (340px)   |
| (88px)   |               +----------------------+                | [Khung ảnh | Sticker]|
| [Tấm 1]  |               |   composite +        |                |                      |
|  ↺ lại   |               |   placed stickers    |                | Danh mục chip        |
| [Tấm 2]  |               |   (chọn: khung nét   |                | Lưới 3 cột (khung)   |
| [Tấm 3]  |               |   accent + nút xoay/ |                | Lưới 4 cột (sticker) |
| [Tấm 4]  |               |   xoá ở 4 góc)       |                |                      |
|          |               +----------------------+                | [✓ Ngày] [Chú thích] |
+----------+-------------------------------------------------------+----------------------+
```
- **Lưu ý 1920×1080**: không kéo giãn chữ hay nút quá to; tăng không gian thở quanh tấm ghép (`s-6`), panel phải tăng tối đa `360px` (Booth) / `380px` (Editor), lưới giữ 3–4 cột đều.

## 3. Quy tắc chữ & Tương phản WCAG AA
- **UI chính (`font`: Be Vietnam Pro)**: Regular 400 (nhãn phụ), Medium 500 (nút, chip, tab), SemiBold 600 (tiêu đề mục), Bold 700 (số đếm ngược, CTA chính).
- **Trang trí / Chân trang khung (`font-display`: Yeseva One; `font-script`: Pacifico)**: chỉ dùng cho tên ứng dụng, tiêu đề banner và chân trang ảnh in. Không dùng cho nhãn thanh trượt hay thông số nhỏ.
- **Tương phản đã kiểm chuẩn (AA >= 4.5:1)**: `text` trên `surface` (16.2:1), `text-2` trên `surface-2` (8.1:1), `text-3` trên `surface-2` (4.8:1), `on-accent` trên `accent` (7.4:1), `accent` trên `surface` (6.8:1).
- **Cỡ tối thiểu**: nhãn phụ `t-xs` (11px, chỉ viết hoa hoặc metadata), thân UI `t-s` (13px), tiêu đề panel `t-m` (15px). Luôn dùng tiếng Việt có dấu tự nhiên, ngắn gọn (1–3 từ trên nút).

## 4. Trạng thái nút & Điều khiển
- **Nút chính (CTA)**: nền `accent`, chữ `on-accent`; hover `accent-hover`; nhấn `accent-pressed` + co nhẹ 0.97; tắt: độ mờ 40%.
- **Nút phụ / Chip**: nền `surface-2`, viền 1px `line`, chữ `text`; hover `surface-hover`; đang chọn: nền `accent-soft`, viền 1.5px `accent`, chữ `text` (icon tô `accent`).
- **Thẻ bộ lọc / khung / AR**: bo `r-m`, ảnh xem trước lấp đầy tỉ lệ, tên 1 dòng có cắt `...`; thẻ đang chọn có viền 2px `accent` cách ảnh 2px.
- **Thanh trượt (`ParamInfo`)**: rãnh cao 4px (`surface-active`), phần lấp màu `accent`, nút kéo tròn 16px màu `text` viền `accent` khi kéo. Nếu `min < 0` (2 chiều), vẽ vạch gốc `0` ở chính giữa và tô từ giữa ra.
- **Nút Giữ so sánh (`compare`)**: dạng pill bán trong suốt `surface` (alpha 88%) viền `line-strong`, nổi ở góc dưới khung ngắm; khi giữ đổi viền `accent-2` và hiện nhãn "Ảnh gốc".

## 5. Chuyển động & Phản hồi
- **Đếm ngược (`countdown` 3→2→1)**: hiện ở tâm khung ngắm cỡ `t-countdown` (220px), màu `text` bóng mềm đen 35%; mỗi giây bật từ scale 1.18 → 1.0 trong `normal` (220ms), giảm dần về cuối giây.
- **Chớp đèn (`flash-tick`)**: tăng tick → phủ toàn khung ngắm màu `flash` `#fffdf8` độ mờ 92% trong 40ms rồi mờ về 0% trong `slow` (360ms), tạo cảm giác đèn softbox thật.
- **Chọn bộ lọc / khung / AR**: phản hồi viền chọn trong `fast` (120ms); thanh cường độ bộ lọc chỉ trượt mở khi `filter-id != "none"`.
- **Toast thông báo**: trượt lên từ đáy giữa trong `normal` (220ms), nền `surface-2` viền `success` (hoặc `danger` khi `toast-error`), chữ `text`.

## 6. Điều cấm
- KHÔNG dùng gradient tím-xanh/hồng-xanh kiểu AI ở nền, nút hay tiêu đề.
- KHÔNG dùng glassmorphism mờ nặng trên các panel chứa chữ hoặc danh sách dài.
- KHÔNG đặt màu rực sát mép khung camera live (gây sai màu da).
- KHÔNG hard-code mã màu, kích thước bo góc hay tên font trong file UI — luôn lấy từ `Theme`.
- KHÔNG dùng chữ nhỏ hơn 11px, không ghép chuỗi tiếng Anh lẫn lộn trong giao diện người dùng.

## Màn Cài đặt

### 1. Điểm vào, Thanh trên cùng & Điều hướng chung
- **Mở màn Cài đặt**: nút `Action` chỉ gồm icon bánh răng `settings.svg` (`36×36px`, `quiet: true`, `description: @tr("Cài đặt (Ctrl+,)")`) đặt ở ngoài cùng bên phải của `Header` trên màn Chụp, Ghép ảnh và Ảnh đã chụp (tắt khi `Booth.capturing == true`; trên `Header` màn Chụp đổi icon của `Picker` chế độ chụp sang `sliders.svg` để không trùng icon bánh răng). Phím tắt toàn cục `Ctrl+,` gọi `Config.open-settings()` (nếu đã ở `Screen.settings` thì gọi `Config.close-settings()`).
- **Thanh trên cùng khi đang mở (`Screen.settings`)**: đồng bộ với màn Ảnh đã chụp (`48px` ở `< 1500px`, `52px` ở `>= 1500px`, nền `Theme.surface`, kẻ đáy `1px` `Theme.line`): bên trái có nút `[← Quay lại]` (`chevron-left.svg`, `quiet: true`, gọi `Config.close-settings()`), kế tiếp là `logo.svg` (`156×36px`) và nhãn `"Cài đặt"` (`Theme.t-s`, Medium `500`, `Theme.text-2`).
- **Thoát nhanh**: bấm `Esc` gọi `Config.close-settings()` để về đúng màn trước đó. Nếu hộp xác nhận khôi phục đang mở, `Esc` chỉ đóng hộp xác nhận trước. Mọi thay đổi trong Cài đặt áp dụng tức thì, không có nút Lưu.

```
1100×700 .. 1920×1080  (Header: 48px / 52px; Sidebar trái: 228px / 248px; Nội dung phải: căn giữa tối đa 680–720px)
+---------------------------------------------------------------------------------------------------+
| [← Quay lại]   [Logo MÂY·BOOTH]   Cài đặt                                                         |
+-----------------------+---------------------------------------------------------------------------+
| DANH MỤC (surface)    | VÙNG NỘI DUNG CUỘN ĐỘC LẬP (bg, ScrollView dọc, không cuộn ngang)         |
|  [🌐 Chung          ] |                                                                           |
|  [📷 Camera         ] |   Tiêu đề danh mục (t-l, SemiBold 600)                                    |
|  [⏱  Chụp           ] |                                                                           |
|  [💾 Lưu trữ        ] |   NHÃN NHÓM (t-xs, SemiBold 600, text-2)                                  |
|  [⏲  Hiệu năng      ] |   ┌─ Khối nhóm phẳng (surface, viền 1px line, bo r-m) ──────────────────┐ |
|  [⌨  Phím tắt       ] |   │ Nhãn dòng cài đặt (t-s, 500)                 [Điều khiển bên phải]  │ |
|  [ℹ  Thông tin      ] |   │ ─────────────────────────────────────────── (kẻ 1px line thụt s-4)  │ |
|                       |   │ Nhãn dòng cài đặt 2                                      ( ● )      │ |
|                       |   └─────────────────────────────────────────────────────────────────────┘ |
+-----------------------+---------------------------------------------------------------------------+
```

### 2. Kích thước cột, Chiều cao dòng, Nhịp khoảng cách & Kiểu chữ
- **Cột danh mục trái (`Sidebar`)**:
  - Rộng `228px` khi cửa sổ `< 1280px` (vừa gọn ở mốc tối thiểu `1100×700`), `248px` khi `>= 1280px` — đủ cho mọi nhãn Việt và Anh trên 1 dòng không cắt chữ.
  - Nền `Theme.surface`, viền phải `1px` `Theme.line`; đệm trên/dưới `Theme.s-4` (`16px`), đệm trái/phải `Theme.s-3` (`12px`), khoảng cách giữa 7 mục `Theme.s-1` (`4px`).
  - Mỗi mục danh mục cao `40px`, bo `Theme.r-s` (`8px`), đệm ngang `Theme.s-3` (`12px`), gồm icon `18px` + khoảng cách `Theme.s-3` + nhãn `Theme.t-s` (`13px`).
- **Vùng nội dung phải (`Content Pane`)**:
  - Nền `Theme.bg`, chiếm phần rộng còn lại, cuộn dọc bằng `ScrollView` (tự về đầu trang `viewport-y = 0px` mỗi khi đổi `Config.page`).
  - Cột nội dung đặt căn giữa theo chiều ngang vùng phải để giữ tầm mắt gọn ở `1920×1080`: rộng `min(680px, pane.width - 2 * pad)` (trang `camera` và `about` dùng `min(720px, pane.width - 2 * pad)`), với `pad = Theme.s-5` (`24px`) khi cửa sổ `< 1200px` và `Theme.s-6` (`32px`) khi `>= 1200px`; đệm trên `Theme.s-5` (`24px`), đệm dưới `Theme.s-6` (`32px`).
- **Cách nhóm & Nhịp khoảng cách (nguyên tắc yên, không thẻ lồng thẻ)**:
  - Đầu cột là tiêu đề trang: `Theme.t-l` (`19px`), SemiBold `600`, `Theme.text`, cách khối đầu tiên `Theme.s-4` (`16px`). Không đặt câu mô tả trang bên dưới tiêu đề.
  - Các dòng liên quan gom vào **Khối nhóm phẳng**: một khung duy nhất nền `Theme.surface`, viền `1px` `Theme.line`, bo `Theme.r-m` (`14px`). **Không** bọc thẻ con có nền/viền chồng bên trong khối nhóm; **không** viết câu giải thích dài dòng dưới từng dòng.
  - Khi trang có từ 2 khối trở lên, tiêu đề khối đặt bên ngoài phía trên khung: `Theme.t-xs` (`11px`), SemiBold `600`, viết hoa, màu `Theme.text-2`, cách khung `Theme.s-2` (`8px`). Khoảng cách giữa hai khối liên tiếp là `Theme.s-5` (`24px`).
- **Chiều cao dòng & Co giãn song ngữ Việt / Anh**:
  - Dòng chuẩn 1 hàng: cao tối thiểu `52px`, đệm trái/phải `Theme.s-4` (`16px`), khoảng cách giữa vùng nhãn trái và cụm điều khiển phải tối thiểu `Theme.s-4` (`16px`).
  - Dòng có thanh trượt hoặc đường dẫn tệp 2 hàng: cao `64px–72px`, đệm trên/dưới `Theme.s-3` (`12px`).
  - Các dòng ngăn cách nhau bằng vạch ngang `1px` `Theme.line` thụt lề trái/phải `Theme.s-4` (`16px`), ẩn ở dòng cuối cùng của khối.
  - Nhãn dòng dùng `Theme.t-s` (`13px`), Medium `500`, `Theme.text`, `horizontal-stretch: 1`, `overflow: elide`. Nút hành động lấy bề rộng theo `preferred-width` + đệm ngang `Theme.s-3` (không khoá cứng bề rộng theo chữ Việt ngắn để bản Anh không bị chật).

### 3. Trạng thái tương tác (Hover / Chọn / Focus / Tắt)
- **Mục danh mục trái**:
  - Thường: nền `transparent`, icon và chữ `Theme.text-2` (Medium `500`).
  - Hover: nền `Theme.surface-hover`, icon và chữ `Theme.text`.
  - Đang chọn (`Config.page`): nền `Theme.accent-soft`, viền `1px` `Theme.accent.with-alpha(0.45)` (kèm vạch chỉ thị dọc `3×18px` bo `Theme.r-pill` màu `Theme.accent` sát mép trái trong mục), icon `Theme.accent`, chữ `Theme.text` (SemiBold `600`).
  - Focus bàn phím: viền `2px` `Theme.accent-2` bo `Theme.r-s`. Hỗ trợ `↑` / `↓` để chuyển danh mục khi focus đang ở cột trái.
- **Nền hover của dòng công tắc rộng ra `12px` mỗi bên** (chỉ dòng công tắc, vì bấm cả dòng được; dòng chứa nút, phím tắt, danh sách thì chỉ nút sáng, dòng không đổi):
  - Nội dung chữ và điều khiển của dòng giữ đệm ngang `Theme.s-4` (`16px`), nhưng lớp nền hover/focus của dòng nở rộng thêm **`12px` (`Theme.s-3`) sang mỗi bên** so với mép chữ (chỉ cách viền khối ngoài `Theme.s-1` `4px`), bo góc `Theme.r-s` (`8px`).
  - Nhờ phần đệm tràn `12px` này, mảng sáng `Theme.surface-hover` (chuyển trong `Theme.fast` `120ms`) ôm thoáng lấy nhãn và điều khiển mà không đè lên viền `1px` `Theme.line` của khối nhóm ngoài.
  - Vạch kẻ ngăn cách `1px` `Theme.line` vẫn thụt đúng theo mép chữ (`Theme.s-4` mỗi bên) và tự ẩn ở cạnh tiếp giáp với dòng đang hover hoặc focus.
- **Dòng công tắc (bấm được nguyên dòng)**:
  - Không nhúng nguyên hộp `Switch` có nền `surface-2` vào trong khối `surface`; chỉ đặt **cần gạt pill `44×24px`** ở mép phải, còn cả dòng nhận click và focus bàn phím.
  - Hover dòng: hiển thị lớp nền tràn `12px` mỗi bên màu `Theme.surface-hover`. Focus dòng: viền `2px` `Theme.accent-2` bo `Theme.r-s` theo đúng khung nền tràn này.
  - Cần gạt `44×24px` (`Theme.r-pill`): khi tắt có nền `Theme.surface-active`, viền `1px` `Theme.line-strong`, nút tròn `18px` màu `Theme.text`; khi bật có nền & viền `Theme.accent`, nút tròn `18px` màu `Theme.on-accent`.
- **Nút phân đoạn (Segmented pills), `Picker` & `Action`**:
  - Cụm phân đoạn (Ngôn ngữ, Hẹn giờ, Định dạng ảnh): các nút `Action` cao `34px` đặt cách nhau `Theme.s-1` (`4px`); mục đang chọn dùng `active: true` (nền `Theme.accent-soft`, viền `1.5px` `Theme.accent`, chữ `Theme.accent` Bold `700`), mục thường nền `Theme.surface-2` viền `1px` `Theme.line`, hover `Theme.surface-hover`.
  - `Picker`: cao `36px`, nền `Theme.surface-2`, viền `1px` `Theme.line`, hover `Theme.surface-hover`, focus viền `2px` `Theme.accent-2`.
  - Trạng thái tắt (`enabled: false`): bỏ hover và con trỏ tay, nhãn dòng và chữ điều khiển hạ về `Theme.text-3`, cần gạt về `Theme.surface-active` viền `Theme.line` với nút tròn `Theme.text-3`.

### 4. Bố cục chi tiết 7 danh mục

1. **Chung (`SettingsPage.general` · icon `globe.svg`)**
   - *Khối 1*: dòng **Ngôn ngữ** (`Language`) — bên trái nhãn `"Ngôn ngữ"`; bên phải cụm 2 nút phân đoạn cao `36px`, rộng tối thiểu `108px` mỗi nút, lấy nhãn trực tiếp từ `Config.languages` (`["Tiếng Việt", "English"]`), chọn `Config.language`, bấm gọi `Config.select-language(i)`.
   - *Khối 2* (tách riêng cách `Theme.s-5`): dòng **Khôi phục cài đặt gốc** — bên trái nhãn `"Đặt lại cài đặt mặc định"` kèm 1 dòng chú thích rất ngắn `Theme.t-xs` `Theme.text-3` `"Giữ nguyên ảnh đã chụp và ngôn ngữ"`; bên phải nút `Action` cao `36px` (`danger: true`, không `primary`, icon `reset.svg`) nhãn `"Khôi phục mặc định…"` mở hộp xác nhận.

2. **Camera (`SettingsPage.camera` · icon `camera.svg`)**
   - *Khung xem trước trực tiếp nhỏ* (đặt đầu trang, rộng bằng cột nội dung, cao `200px` khi cửa sổ cao `< 800px` và `236px` khi `>= 800px`, nền `Theme.bg-stage`, viền `1px` `Theme.line`, bo `Theme.r-m`, `clip: true`):
     - Hiển thị `Booth.live-frame` căn giữa với `image-fit: contain`.
     - Khi `Booth.using-still == true`: góc trên phải khung đặt nút `Action` cao `32px` icon `camera.svg` nhãn `"Về máy ảnh"` (`Booth.back-to-camera()`); góc dưới trái có pill nhỏ (`Theme.surface.with-alpha(0.88)`, bo `Theme.r-pill`, `Theme.t-xs` `Theme.text-2`) báo `"Đang dùng ảnh có sẵn"`.
     - Khi chưa có hình (`Booth.camera-state != CameraState.live && !Booth.using-still`): căn giữa icon `camera-off.svg` (`24px`, `Theme.text-3`) và chuỗi trạng thái (`Booth.camera-message`, hoặc `"Đang khởi động máy ảnh…"`).
   - *Khối Thiết lập máy ảnh* (cách khung xem trước `Theme.s-4`, 4 dòng):
     - **Máy ảnh**: bên phải `Picker` rộng `280px` (`popup-width: 320px`), `Booth.cameras` / `Booth.camera-index` → `Booth.select-camera(i)` (tắt khi `Booth.using-still` hoặc `Booth.capturing`).
     - **Độ phân giải & tốc độ**: bên phải `Picker` rộng `240px` (`popup-width: 280px`), `Booth.camera-modes` / `Booth.camera-mode-index` → `Booth.select-camera-mode(i)` (tắt khi `Booth.using-still` hoặc `Booth.capturing`).
     - **Lật gương ngang**: dòng công tắc gắn `Booth.mirror` → `Booth.toggle-mirror()`.
     - **Xoay khung hình**: bên phải hiển thị góc hiện tại `"{Booth.camera-rotation}°"` (`Theme.t-s`, SemiBold `600`, `Theme.text-2`) + nút `Action` cao `36px` icon `camera-rotate.svg` nhãn `"Xoay 90°"` → `Booth.rotate-camera()` (tắt khi `Booth.using-still` hoặc `Booth.capturing`).

3. **Chụp (`SettingsPage.capture` · icon `timer.svg`)**
   - *Khối Nhịp chụp*:
     - **Hẹn giờ đếm ngược**: bên phải cụm 4 nút phân đoạn `Tắt` / `3 s` / `5 s` / `10 s` (mỗi nút cao `34px`, rộng tối thiểu `56px`), đọc/ghi `Booth.timer-seconds` (`0 | 3 | 5 | 10`).
     - **Giơ dấu OK để bắt đầu chụp**: dòng công tắc gắn `Booth.gesture-on` → `Booth.toggle-gesture()`. **Ẩn hoàn toàn dòng này và đường kẻ ngăn cách** khi `Booth.timer-seconds == 0` hoặc `Booth.using-still == true` (không để dòng mờ).
     - **Chớp sáng màn hình khi chụp**: dòng công tắc gắn `Booth.flash-on` → `Booth.toggle-flash()`.
     - **Âm thanh đếm ngược & bấm máy**: bên trái kèm icon `sound.svg` (hoặc `sound-off.svg` khi tắt, `18px`, `Theme.text-2`); bên phải công tắc gắn `Config.sound-on` → `Config.toggle-sound()`.
   - *Khối Hỗ trợ tự động* (cách `Theme.s-5`):
     - **Gợi ý tạo dáng**: dòng công tắc gắn `Booth.pose-on` → `Booth.toggle-pose()`.
     - **Màu tự động theo ánh sáng**: dòng công tắc gắn `Booth.auto-tone` → `Booth.toggle-auto-tone()`.

4. **Lưu trữ (`SettingsPage.saving` · icon `save.svg`)**
   - *Khối Thư mục lưu* (1 mục cao `72px`, đệm `Theme.s-4`):
     - Hàng trên: nhãn `"Thư mục lưu ảnh"` bên trái; bên phải cụm nút `Action` cao `34px` cách nhau `Theme.s-2`: `"Đổi…"` (`Config.pick-photo-dir()`), `"Mở"` (icon `folder.svg`, `Booth.open-folder()`), và nút `"Về mặc định"` (icon `reset.svg`, `quiet: true`, `Config.reset-photo-dir()`) **chỉ hiện khi `Config.photo-dir-custom == true`**.
     - Hàng dưới (cách hàng trên `Theme.s-2`): bên trái là đường dẫn `Config.photo-dir` (`Theme.t-xs`, `Theme.text-2`, 1 dòng `overflow: elide`); bên phải (khi `Config.free-space != ""`) là nhãn `Config.free-space` (`Theme.t-xs`, SemiBold `600`) tô `Theme.warning` khi `Config.free-space-low == true`, ngược lại tô `Theme.text-3`.
   - *Khối Định dạng & Tự động lưu* (cách `Theme.s-5`):
     - **Định dạng ảnh**: cụm 2 nút phân đoạn `PNG` và `JPG` (cao `34px`, rộng `68px` mỗi nút), gắn `Config.photo-format` → `Config.select-photo-format(i)`.
     - **Chất lượng JPG**: **chỉ hiện khi `Config.photo-format == 1`** (ẩn hẳn khi chọn `PNG`). Dòng cao `64px` chứa thanh trượt `Scale` (`low: 60`, `high: 100`, `initial: 92`, `value: Config.jpg-quality` → `Config.set-jpg-quality(v)`).
     - **Lưu thêm từng tấm lẻ**: dòng công tắc gắn `Config.save-singles` → `Config.toggle-save-singles()`.
     - **Tự lưu khi ghép xong**: dòng công tắc gắn `Config.auto-save` → `Config.toggle-auto-save()`.

5. **Hiệu năng (`SettingsPage.performance` · icon `gauge.svg`)**
   - *Khối Số đo trực tiếp*: một khung phẳng `Theme.surface` duy nhất (cao `84px`, bo `Theme.r-m`, viền `1px` `Theme.line`) chia đều **4 cột ngang**, ngăn cách bằng 3 vạch dọc `1px` `Theme.line` cao `48px` ở giữa (không tạo 4 hộp con):
     - **Khung hình**: `"{round(Booth.fps)}"` + đơn vị `"fps"`
     - **Độ trễ**: `"{round(Booth.latency-ms)}"` + `"ms"`
     - **Thời gian AI**: `"{round(Booth.ai-ms)}"` + `"ms"`
     - **Bộ nhớ RAM**: `"{round(Booth.ram-mb)}"` + `"MB"`
     *(Mỗi ô xếp dọc căn trái với đệm trái `Theme.s-4`: hàng trên nhãn `Theme.t-xs` `Theme.text-2`, hàng dưới con số `Theme.t-l` Bold `700` `Theme.text` đi kèm đơn vị `Theme.t-xs` `Theme.text-3`).*
   - *Khối Hiển thị* (cách `Theme.s-5`):
     - **Hiện bảng số đo trên khung ngắm**: bên phải đặt huy hiệu phím `F3` cách cần gạt `Theme.s-3` + công tắc gắn `Booth.show-stats`.
   - *Khối Đánh giá cấu hình* (cách `Theme.s-5`, một khung phẳng `Theme.surface`, bo `Theme.r-m`, viền `1px` `Theme.line`):
     - **4 mức đánh giá & màu token (`level` `3 → 0`)**: `3` **Rất tốt** dùng `Theme.success`; `2` **Tốt** dùng `Theme.accent`; `1` **Dùng được** dùng `Theme.warning` (`Theme.accent-2`); `0` **Chưa đủ** dùng `Theme.danger`. Huy hiệu mức tô nền `<màu>.with-alpha(0.16)`, viền `1px` `<màu>.with-alpha(0.5)`, chữ `Theme.t-xs` Bold `700` màu `<màu>`.
     - Trạng thái `CheckState.none`: một hàng đệm `Theme.s-4` gồm câu dẫn ngắn (`Theme.t-s`, `Theme.text-2`) bên trái và nút `"Đo cấu hình"` (`primary: true`, cao `36px`, `Config.start-check()`) bên phải. Khi `CheckState.running`: hiện bước `Config.check-step` (`Theme.text`), thanh tiến trình cao `4px` bo `Theme.r-pill` (`Theme.surface-active` / `Theme.accent` theo `Config.check-progress`) và nút `"Huỷ"` (`Config.cancel-check()`).
     - Khi `CheckState.done`: đầu khối hiện huy hiệu mức tổng `Config.check-level`, `Config.check-title` (`Theme.t-m`, SemiBold `600`), `Config.check-detail` (`Theme.t-s`, `Theme.text-2`), `Config.check-when` (`Theme.t-xs`, `Theme.text-3`) và nút `"Đo lại"` (`refresh.svg`, cao `34px`).
     - Các dòng thành phần `Config.check-items` ngăn cách bằng kẻ `1px` `Theme.line` (cao `52px`/dòng): trái đặt icon `18px` theo `id` (`cpu.svg`, `gpu.svg`, `ram.svg`, `camera.svg`, `disk.svg` màu `Theme.text-2`), giữa là `name` — `value` (`Theme.text`) kèm dòng phụ `need` / `note` (`Theme.t-xs`, `Theme.text-3`), phải là chấm tròn `8px` + nhãn mức theo màu token của `item.level`.
     - Nếu có `Config.check-tips`: liệt kê ở đáy khối (ngăn bằng `1px` `Theme.line`, đệm `Theme.s-3`–`Theme.s-4`), trái có `lamp.svg` (`18px`, tô `Theme.accent-2`) + `tip.text` (`Theme.t-s`, `Theme.text`), phải hiện nút `Action` cao `32px` nhãn `tip.action` (`Config.apply-tip(tip.id)`) khi `tip.action != ""`.

6. **Phím tắt (`SettingsPage.shortcuts` · icon `keyboard.svg`)**
   - Danh sách chia 3 khối nhóm phẳng (`Toàn ứng dụng`, `Màn chụp`, `Ghép ảnh & Thư viện`), mỗi dòng cao `48px`, bên trái tên thao tác (`Theme.t-s`, `Theme.text`), bên phải các huy hiệu phím (`Keycap`: cao `26px`, rộng tối thiểu `28px`, đệm ngang `10px`, bo `Theme.r-s`, nền `Theme.surface-2`, viền `1px` `Theme.line-strong`, chữ `Theme.t-xs` SemiBold `600` `Theme.text`; dấu `+` hoặc `/` giữa hai phím dùng `Theme.text-3` cách `Theme.s-1`):
     - *Toàn ứng dụng*: Mở / đóng Cài đặt (`Ctrl` + `,`) · Quay lại / Đóng hộp thoại / Huỷ chụp (`Esc`) · Bật / tắt bảng số đo (`F3`).
     - *Màn chụp*: Bắt đầu chụp (`Space`) · Lật gương (`M`) · Chuyển thẻ công cụ bên phải (`1` – `6`).
     - *Ghép ảnh & Thư viện*: Lưu ảnh ngay ở màn Ghép (`Ctrl` + `S`) · Chuyển thẻ trang trí ở màn Ghép (`1` – `4`) · Xoá nhãn dán đang chọn / Xoá ảnh đang xem (`Delete`) · Ảnh trước / Ảnh tiếp theo khi xem lớn (`←` / `→`).
   - **Dòng phím tắt đang ghi phím**:
     - Khi bấm vào một dòng để gán lại phím, lớp nền tràn `12px` mỗi bên của dòng tô `Theme.accent-soft` kèm viền `1.5px` `Theme.accent` (bo `Theme.r-s`), nhãn thao tác chuyển sang SemiBold `600` `Theme.text`.
     - Cụm `Keycap` bên phải thay bằng pill chờ nhập phím (cao `28px`, đệm ngang `Theme.s-3`, bo `Theme.r-s`, nền `Theme.surface`, viền `1.5px` `Theme.accent`) gồm chấm tròn `6px` `Theme.accent` và chữ `"Nhấn phím mới…"` (`Theme.t-xs`, SemiBold `600`, `Theme.accent`).
     - Nhấn phím/tổ hợp hợp lệ sẽ lưu ngay và thoát chế độ ghi; nhấn `Esc` hoặc bấm ra ngoài để huỷ và giữ phím cũ (nếu trùng phím, pill báo viền & chữ `Theme.danger` ngắn gọn). Phím đã đổi khác mặc định hiện thêm nút nhỏ `reset.svg` (`28×28px`, `quiet: true`) cạnh trái `Keycap`.

7. **Thông tin (`SettingsPage.about` · icon `info.svg`)**
   - *Chấm đỏ báo bản mới (`Theme.badge`)*:
     - Chỉ hiện khi `Config.has-update == true` tại đúng **2 vị trí**: **góc trên phải của biểu tượng `settings.svg`** trên thanh `Header` và **góc trên phải của biểu tượng `info.svg`** ở danh mục `Thông tin` bên trái.
     - Lõi tròn đường kính `Theme.badge-size` (`8px`, bo `Theme.r-pill`), tô `Theme.badge` (`#ff3b30`, đỏ tươi tách biệt hẳn hồng `Theme.accent` `#ff7590`, tương phản `4.9:1` trên `Theme.surface` `#19191c`), bọc ngoài bằng viền cắt `2px` trùng màu nền ngay bên dưới (`Theme.surface` / `Theme.surface-hover`) để tách nét khỏi biểu tượng trắng.
     - **Đứng yên tuyệt đối** (không nhấp nháy, không phóng thu) và chỉ dùng riêng cho báo phiên bản mới; giữ nguyên trong lúc tải hoặc khi tải lỗi, chỉ ẩn khi đã cài xong.
   - *Khối Định danh & Riêng tư* (`Theme.surface`, bo `Theme.r-m`, viền `1px` `Theme.line`):
     - Phần trên (đệm `Theme.s-5`, ngang `Theme.s-3`): `app-icon.svg` (`44×44px`) + cột chữ gồm `logo.svg` (cao `26px`) và dòng `"Phiên bản {Config.version} · {Config.build-date}"` (`Theme.t-s`, `Theme.text-2`; bỏ `" · "` nếu `build-date` rỗng).
     - Dòng cam kết riêng tư bên dưới (ngăn bằng đường kẻ `1px` `Theme.line`, cao `44px`, đệm ngang `Theme.s-5`): icon `lock.svg` (`16px`, tô `Theme.success`) + dòng chữ `"Ảnh được xử lý trên máy, không gửi lên mạng"` (`Theme.t-s`, Medium `500`, `Theme.text`).
   - *Thẻ Cập nhật phiên bản* (đặt ngay dưới khối Định danh cách `Theme.s-4`, một khung phẳng `Theme.surface`, bo `Theme.r-m`, viền `1px` `Theme.line`, hoặc `Theme.accent.with-alpha(0.45)` khi `Config.has-update == true`, không lồng thẻ con):
     - Hàng trạng thái chính (đệm `Theme.s-4`, trái có icon `20px`: `update.svg` tô `Theme.accent` khi `has-update`, `check.svg` tô `Theme.success` khi `latest`, `refresh.svg` tô `Theme.text-2` ở các trạng thái còn lại):
       - `none` / `latest` / `checking`: tiêu đề `"Đang dùng bản mới nhất"` (hoặc `"Kiểm tra bản cập nhật"` khi `none`, `"Đang kiểm tra bản mới…"` khi `checking`) kèm mốc `Config.update-when` (`Theme.t-xs`, `Theme.text-3`); bên phải là nút `"Kiểm tra ngay"` (icon `refresh.svg`, cao `34px`, khoá khi `checking`, gọi `Config.check-update()`).
       - `available`: tiêu đề `"Đã có Mây Booth {Config.update-version}"` (`Theme.t-m`, SemiBold `600`, `Theme.text`) kèm `"{Config.update-date} · {Config.update-size}"` (`Theme.t-xs`, `Theme.text-2`); bên phải là nút chính `"Tải cập nhật"` (`primary: true`, icon `update.svg`, cao `36px`, `Config.download-update()`). Bên dưới liệt kê `Config.update-notes` (dấu chấm đầu dòng `Theme.accent`, chữ `Theme.t-s` `Theme.text-2`) và dòng lưu ý `Config.update-hint` (`Theme.t-xs`, `Theme.warning`) nếu có.
       - `downloading`: hiện thanh tiến trình ngang cao `4px` bo `Theme.r-pill` (`Theme.surface-active` / `Theme.accent` theo `Config.update-progress`), nhãn `Config.update-progress-text` (`Theme.t-xs`, `Theme.text-2`) và nút `"Huỷ"` (`Config.cancel-download()`).
       - `ready` / `installing`: báo đã tải xong bản `{Config.update-version}`, bên phải là nút chính `"Cài và mở lại"` (`primary: true`, icon `update.svg`, khoá khi `installing`, gọi `Config.install-update()`).
       - `failed`: hiện lý do `Config.update-error` (`Theme.t-xs`, `Theme.danger`) và nút `"Thử lại"` (`refresh.svg`, gọi `Config.download-update()` khi `has-update`, ngược lại gọi `Config.check-update()`).
     - Dòng cuối khối (ngăn bằng kẻ `1px` `Theme.line` thụt `Theme.s-4`, cao `48px`, nền hover tràn `12px` mỗi bên): công tắc `"Tự động kiểm tra bản mới mỗi ngày"` gắn `Config.update-auto` → `Config.toggle-update-auto()`.
   - *Khối Thông tin máy* (cách `Theme.s-5`):
     - Khung `Theme.surface` liệt kê `Config.facts` (`FactInfo`): mỗi dòng cao `42px`, trái `fact.label` (`Theme.text-2`), phải `fact.value` (`Theme.text`, Medium `500`, căn phải, `overflow: elide`).
     - Ngay dưới khung (cách `Theme.s-3`, căn trái, khoảng cách `Theme.s-2`): 2 nút `Action` cao `36px` — `"Sao chép thông tin"` (icon `copy.svg`, `Config.copy-info()`) và `"Mở thư mục nhật ký lỗi"` (icon `folder.svg`, `Config.open-log-folder()`).
   - *Khối Giấy phép* (cách `Theme.s-5`):
     - Khung `Theme.surface` liệt kê `Config.credits` (`CreditInfo`): mỗi dòng cao `44px`, xếp 3 cột trên 1 hàng — tên thành phần `credit.name` (`Theme.t-s` SemiBold `600` `Theme.text`, rộng `176px`), vai trò `credit.role` (`Theme.t-s` `Theme.text-2`, `horizontal-stretch: 1`, `overflow: elide`), và huy hiệu `credit.license` ở mép phải (pill cao `24px`, đệm ngang `10px`, nền `Theme.surface-2`, viền `1px` `Theme.line`, `Theme.t-xs` SemiBold `600` `Theme.text-2`).
   - *Widget `AboutSlint` bắt buộc*: đặt `AboutSlint` ở cuối cột nội dung (cách khối Giấy phép `Theme.s-5`), cao gọn khoảng `96px–112px`, không bọc thêm khung viền thừa.

### 5. Hộp xác nhận khôi phục mặc định
- Đặt phủ toàn cửa sổ giống `DeletePhotoDialog`: lớp nền `Theme.scrim` chặn mọi thao tác chuột và cuộn bên dưới.
- Khung hộp thoại căn giữa: rộng `min(420px, window.width - 2 * Theme.s-6)`, nền `Theme.surface`, viền `1px` `Theme.line-strong`, bo `Theme.r-l` (`22px`), đệm `Theme.s-5` (`24px`), khoảng cách dọc `Theme.s-3` (`12px`).
- Hàng đầu: ô icon `40×40px` bo `Theme.r-s` nền `Theme.danger.with-alpha(0.14)` chứa `reset.svg` (`20px`, tô `Theme.danger`) + tiêu đề `"Khôi phục cài đặt mặc định?"` (`Theme.t-l`, SemiBold `600`, `Theme.text`).
- Nội dung (`Theme.t-s`, `Theme.text-2`, `wrap: word-wrap`): `"Mọi tuỳ chọn máy ảnh, chụp và lưu trữ sẽ về mặc định ban đầu. Ảnh đã chụp và ngôn ngữ hiện tại không bị ảnh hưởng."`
- Hàng nút căn phải (`padding-top: Theme.s-2`, `spacing: Theme.s-2`):
  - Nút `"Huỷ"` (`Action` thường, cao `40px`, **nhận focus mặc định** khi mở hộp thoại; nhấn `Esc` cũng huỷ).
  - Nút `"Khôi phục"` (`Action` cao `40px`, `primary: true`, `danger: true`, icon `reset.svg`, gọi `Config.reset-all()` rồi đóng hộp thoại).
  - Hỗ trợ `Tab` / `Shift+Tab` / `←` / `→` để đảo focus giữa hai nút.

## Trạng Thái Toàn Cục & Thư Viện Bổ Sung

### 1. Màn chờ khi mở app
- Phủ toàn vùng cửa sổ trên nền `Theme.bg` (`#111113`) trong lúc khởi tạo máy ảnh và mô hình AI cục bộ; không mở cửa sổ splash rời ngoài màn hình chính.
- Chính giữa cửa sổ xếp dọc căn tâm (`spacing: Theme.s-3`): biểu tượng `app-icon.svg` (`56×56px`) hoặc `logo.svg` (cao `36px`), bên dưới là 1 dòng trạng thái ngắn (`"Đang chuẩn bị máy ảnh…"`, `Theme.t-s`, `Theme.text-2`).
- Dưới dòng chữ là thanh tiến trình mảnh (`180×3px`, bo `Theme.r-pill`, rãnh `Theme.surface-2`, vệt sáng dài `56px` màu `Theme.accent` trượt êm).
- Khi engine sẵn sàng, lớp màn chờ mờ dần (`opacity 1 → 0` trong `Theme.normal` `220ms`) để vào thẳng màn Chụp không giật khung.

### 2. Hộp hỏi trước khi thoát
- Chỉ hiện khi đóng cửa sổ lúc đang chụp dở hoặc ở màn Ghép có ảnh chưa lưu; phủ `Theme.scrim` chặn nền, khung hộp căn giữa rộng `min(380px, window.width - 2 * Theme.s-6)`, nền `Theme.surface`, viền `1px` `Theme.line-strong`, bo `Theme.r-l` (`22px`), đệm `Theme.s-5`, **mọi thành phần canh giữa** theo trục dọc (`spacing: Theme.s-3`).
- Đầu hộp đặt hình minh hoạ canh tâm: nếu đã có ảnh ghép (`Booth.composite.width > 0`) thì hiện ảnh thu nhỏ tấm ghép (cao `96px`, bo `Theme.r-s`, viền `1.5px` `Theme.line-strong`, nghiêng nhẹ `-4°`); nếu chưa có tấm ghép thì hiện logo biểu tượng `app-icon.svg` cỡ `64×64px`.
- Tiêu đề canh giữa (`"Thoát khi chưa lưu ảnh?"`, `Theme.t-l`, SemiBold `600`, `Theme.text`), bên dưới là 1–2 dòng nhắc ngắn canh giữa (`Theme.t-s`, `Theme.text-2`, `wrap: word-wrap`).
- Cụm nút **xếp dọc, mỗi nút rộng hết bề ngang trong hộp (`100%`)**, cao `40px`, cách nhau `Theme.s-2`: ở màn Ghép đặt `"Lưu và thoát"` làm nút chính trên cùng (`primary: true`, nền `Theme.accent`, chữ `Theme.on-accent`), kế tiếp là `"Ở lại"` (`Theme.surface-2`, viền `1px` `Theme.line`), dưới cùng là `"Thoát không lưu"`; khi đang chụp dở (chưa có tấm ghép) thì `"Ở lại"` là nút chính trên cùng (`primary: true`), dưới là `"Thoát không lưu"`.
- **Không dùng nút đỏ đặc**: nút `"Thoát không lưu"` dùng nền yên (`quiet: true` hoặc `Theme.surface-2` viền `1px` `Theme.line`, hover `Theme.surface-hover`) với chữ màu `Theme.danger`.
- Nhấn `Esc` mặc định giữ người dùng ở lại; **viền focus `2px` `Theme.accent-2` chỉ hiện khi người dùng điều hướng bằng bàn phím** (`Tab` / `↑` `↓`), không tự bật viền vàng khi hộp vừa mở bằng chuột.

### 3. Chế độ chọn nhiều ảnh (Màn Ảnh đã chụp)
- Bật từ thanh công cụ bằng nút `Action` `"Chọn ảnh"` (`select.svg`); khi bật, thanh công cụ đổi sang: nhãn đếm `"Đã chọn {n}"` (`Theme.t-s`, SemiBold `600`, `Theme.text`), nút `"Chọn tất cả"` / `"Bỏ chọn hết"` (`select-all.svg`), nút `"Xoá đã chọn"` (`trash.svg`, `danger: true`, khoá khi `n == 0`, có hỏi xác nhận trước khi đưa vào Thùng rác) và nút `"Xong"` (`Esc` cũng thoát chế độ chọn).
- Trên mỗi thẻ `PhotoTile`: góc trên trái hiện ô tròn đánh dấu `24×24px` (chưa chọn: nền `Theme.surface.with-alpha(0.88)` viền `1.5px` `Theme.line-strong`; đã chọn: nền đặc `Theme.accent` với dấu tích `check.svg` `14px` màu `Theme.on-accent`), đồng thời ẩn nút xoá lẻ ở góc trên phải.
- Khi đang ở chế độ này, bấm vào thẻ ảnh chỉ bật/tắt chọn thẻ đó (không mở xem lớn); thẻ được chọn nổi rõ với viền `2px` `Theme.accent` và nền `Theme.accent-soft`.

### 4. Lưới "Ảnh nền của bạn" (Thẻ Nền)
- Đặt trong thẻ **Nền** ngay dưới bảng chấm màu *Nền thay thế* (cách `Theme.s-4`): hàng tiêu đề gồm nhãn `"Ảnh nền của bạn"` (`Theme.t-s`, SemiBold `600`, `Theme.text`) bên trái và nút phụ `"Thêm ảnh"` (icon `image-add.svg`, cao `32px`, khoá khi `Booth.backdrop-busy`, gọi `Booth.add-backdrops()`) bên phải.
- Lưới **3 cột đều nhau** (`gap: Theme.s-2`, ô tỉ lệ `4:3`, bo `Theme.r-s`, `clip: true`, nền `Theme.bg-stage`): ô đầu tiên là nút **Thêm ảnh** (nền `Theme.surface-2`, viền `1px` `Theme.line`, hover `Theme.surface-hover`, giữa ô đặt `image-add.svg` `22px` màu `Theme.text-2`), nối tiếp là các ảnh trong `Booth.backdrops` (`image-fit: cover`, ảnh mới thêm đứng đầu).
- Ô đang chọn (`item.id == Booth.backdrop-id`, ứng với `Booth.background-index == -1`) có viền `2px` `Theme.accent`; bấm ô chưa chọn gọi `Booth.select-backdrop(item.id)`, bấm lại ô đang chọn sẽ bỏ ảnh nền, và chọn chấm màu ở trên sẽ tự bỏ chọn ảnh nền.
- Khi hover hoặc focus bàn phím vào một ô ảnh nền, góc trên phải hiện nút xoá nhỏ `24×24px` (bo `Theme.r-s`, nền `Theme.surface.with-alpha(0.88)` viền `1px` `Theme.line-strong`, hover tô icon `close.svg` `13px` sang `Theme.danger`, gọi `Booth.remove-backdrop(item.id)`).
