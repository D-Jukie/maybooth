//! Hai ngôn ngữ. Mã nguồn viết tiếng Việt; bảng dưới là bản tiếng Anh. Thiếu bản dịch thì hiện tiếng Việt.
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(on: bool) {
    ENGLISH.store(on, Relaxed);
}
pub fn english() -> bool {
    ENGLISH.load(Relaxed)
}

/// Bản dịch của một câu theo ngôn ngữ đang chọn.
pub fn tr(vi: &str) -> &str {
    if english() { find(vi).unwrap_or(vi) } else { vi }
}
fn find(vi: &str) -> Option<&'static str> {
    EN.iter().find(|e| e.0 == vi).map(|e| e.1)
}
/// Như `tr`, thay lần lượt từng `{}`.
pub fn trf(vi: &str, args: &[&dyn Display]) -> String {
    let mut parts = tr(vi).split("{}");
    let mut out = parts.next().unwrap_or("").to_owned();
    let mut args = args.iter();
    for p in parts {
        out += &args.next().map(|a| a.to_string()).unwrap_or_default();
        out += p;
    }
    out
}
/// Chuỗi lỗi đầy đủ, dịch từng mắt xích.
pub fn error(e: &anyhow::Error) -> String {
    e.chain().map(|c| tr(&c.to_string()).to_owned()).collect::<Vec<_>>().join(": ")
}
/// Tên trong tệp tài nguyên: có bản tiếng Anh thì dùng khi đang chọn tiếng Anh.
pub fn pick<'a>(vi: &'a str, en: &'a str) -> &'a str {
    if english() && !en.is_empty() { en } else { vi }
}

#[rustfmt::skip]
const EN: &[(&str, &str)] = &[
    // Cập nhật phiên bản
    ("Thông tin bản mới không đọc được", "Could not read the new version details"), ("Thông tin bản mới sai chữ ký nên đã bị từ chối", "The new version details have a wrong signature and were rejected"),
    ("Không ghi được tệp tải về", "Could not write the downloaded file"), ("Tệp tải về bị lỗi hoặc không đúng bản. Hãy thử lại.", "The download is damaged or is the wrong version. Please try again."),
    ("Không kết nối được. Hãy kiểm tra mạng rồi thử lại.", "Could not connect. Check your internet connection and try again."), ("Địa chỉ tải không hợp lệ", "The download address is not valid"),
    ("Chưa có thông tin bản phát hành", "No release details have been published yet"), ("Máy chủ đang bận. Hãy thử lại sau.", "The server is busy. Please try again later."), ("Mất kết nối khi đang tải. Hãy thử lại.", "The connection dropped during the download. Please try again."),
    ("Kiểm tra lúc {}", "Checked at {}"), ("App đang chạy từ một thư mục chép tay. Bản mới sẽ được cài vào máy và có lối tắt riêng.", "This copy runs from a folder you copied by hand. The new version will be installed on this PC with its own shortcut."),
    ("Không mở được bộ cài: {}", "Could not open the installer: {}"), ("Mây Booth còn đang mở ở cửa sổ khác. Hãy lưu ảnh và đóng cửa sổ đó, rồi bấm OK để cài bản mới.", "Mây Booth is still open in another window. Save your photos and close it, then press OK to install the new version."),
    ("Chưa cài được bản mới (mã {}). Bản đang dùng vẫn được giữ nguyên.", "The new version could not be installed (code {}). Your current version is unchanged."), ("Đã cập nhật lên bản {}", "Updated to version {}"),
    // Đánh giá cấu hình
    ("Đang xem máy ảnh", "Watching the camera"), ("Đang đo card đồ hoạ", "Testing the graphics card"), ("Đang đo bộ xử lý", "Testing the processor"), ("Đang thử xử lý ảnh chụp", "Trying a captured photo"),
    ("Không đo được: {}", "Could not run the test: {}"), ("hơn {}", "over {}"), ("Đo lúc {}", "Tested at {}"),
    ("Máy của bạn chạy rất mượt", "Your PC runs this very smoothly"), ("Máy của bạn chạy mượt", "Your PC runs this smoothly"),
    ("Máy của bạn dùng được", "Your PC can run this"), ("Máy của bạn hơi yếu cho ứng dụng này", "Your PC is a bit slow for this app"),
    ("Xử lý được khoảng {} hình/giây ở 1080p với 2 người và mọi hiệu ứng. Mỗi ảnh chụp xong sau {} giây.", "Handles about {} frames per second at 1080p with 2 people and every effect on. Each photo is ready in {} seconds."),
    ("Core i5, Ryzen 5 đời 2019 trở lên", "Core i5 or Ryzen 5 from 2019 or later"), ("Bám khuôn mặt {} ms, tách nền {} ms", "Face tracking {} ms, background removal {} ms"),
    ("Card rời, Intel Iris Xe hoặc tương đương", "Dedicated card, Intel Iris Xe or similar"), ("Vẽ xong một hình 1080p trong {} ms", "Draws a 1080p frame in {} ms"),
    ("8 GB trở lên", "8 GB or more"), ("Đang trống {} GB", "{} GB free now"), ("Máy ảnh", "Camera"), ("1080p, 30 hình/giây", "1080p, 30 frames per second"),
    ("Thực nhận {} hình/giây", "Actually sending {} frames per second"), ("Chưa có hình", "No picture yet"), ("Trống từ 10 GB", "10 GB free or more"), ("Tổng {}", "{} in total"),
    ("Máy đang chạy bằng pin nên bị giảm tốc. Cắm sạc rồi đo lại.", "The PC is on battery and slowed down. Plug it in and test again."),
    ("Windows chưa nhận card đồ hoạ. Cài driver mới nhất từ trang của hãng sản xuất.", "Windows does not see the graphics card. Install the latest driver from the maker's website."),
    ("Cập nhật driver card đồ hoạ và đóng các ứng dụng đang dùng nó (trò chơi, quay màn hình).", "Update the graphics driver and close apps that use the card (games, screen recorders)."),
    ("Máy ảnh đang ở {}. Máy bạn đủ sức chạy {} cho hình đẹp hơn.", "The camera is set to {}. Your PC can handle {} for a better picture."), ("Đổi máy ảnh sang {} để máy đỡ nặng.", "Switch the camera to {} to lighten the load."), ("Đổi", "Switch"),
    ("Máy ảnh gửi ít hình hơn mức đã chọn, thường do thiếu sáng. Hãy bật thêm đèn.", "The camera sends fewer frames than its setting, usually because the room is dark. Add more light."),
    ("Tắt xoá phông và thay nền khi xem trực tiếp để hình đỡ giật.", "Turn off background blur and replacement for a steadier live view."), ("Tắt chụp bằng dấu tay để bộ xử lý rảnh hơn.", "Turn off the hand sign shutter to free up the processor."), ("Tắt", "Turn off"),
    ("Bộ nhớ chỉ còn trống {} GB. Đóng bớt ứng dụng khác khi chụp.", "Only {} GB of memory is free. Close other apps while shooting."),
    ("Ổ lưu ảnh sắp đầy. Dọn bớt hoặc chọn thư mục ở ổ khác.", "The photo drive is almost full. Free some space or pick a folder on another drive."), ("Chọn thư mục", "Choose folder"),
    ("Chưa thấy máy ảnh. Cắm webcam vào cổng USB rồi đợi vài giây.", "No camera found. Plug a webcam into a USB port and wait a few seconds."),
    // Ảnh nền tự tải lên
    ("Chọn ảnh nền", "Choose background photos"), ("Không thêm được {} ảnh: {}", "Could not add {} photos: {}"), ("tệp hỏng hoặc không phải ảnh", "the file is damaged or not an image"),
    // Thanh chỉnh
    ("Mịn da", "Smooth skin"), ("Mờ khuyết điểm", "Blemishes"), ("Giữ kết cấu da", "Skin texture"), ("Đều màu da", "Even tone"),
    ("Trắng sáng", "Brighten"), ("Hồng hào", "Rosy"), ("Giảm quầng thâm", "Dark circles"),
    ("Thon mặt", "Slim face"), ("Mặt nhỏ", "Small face"), ("Gọn hàm", "Jawline"), ("Cằm", "Chin"), ("Trán", "Forehead"),
    ("Mắt to", "Bigger eyes"), ("Mũi thon", "Slim nose"), ("Khuôn miệng", "Mouth size"),
    ("Son môi", "Lipstick"), ("Má hồng", "Blush"), ("Lông mày", "Eyebrows"), ("Tạo khối", "Contour"), ("Mắt sáng", "Eye sparkle"), ("Răng trắng", "White teeth"),
    ("Mức tự chỉnh", "Auto level"), ("Phơi sáng", "Exposure"), ("Tương phản", "Contrast"), ("Vùng sáng", "Highlights"), ("Vùng tối", "Shadows"),
    ("Nhiệt độ màu", "Temperature"), ("Sắc thái", "Tint"), ("Độ rực", "Vibrance"), ("Bão hoà", "Saturation"), ("Phai màu", "Fade"),
    ("Làm nét", "Sharpen"), ("Độ trong", "Clarity"), ("Khử nhiễu", "Denoise"), ("Làm mờ", "Soften"), ("Hào quang mềm", "Soft glow"), ("Hạt phim", "Film grain"), ("Tối góc", "Vignette"),
    ("Lấy nét theo người", "People focus"), ("Xoá phông", "Blur background"), ("Độ sáng nền", "Backdrop light"), ("Màu nền", "Backdrop color"),
    // Kiểu làm đẹp
    ("Tự động", "Auto"), ("Nữ", "Female"), ("Nam", "Male"), ("Không son phấn", "No makeup"), ("Không", "None"),
    // Danh mục
    ("Tất cả", "All"), ("Tự nhiên", "Natural"), ("Hàn Quốc", "Korean"), ("Phim nhựa", "Film"), ("Điện ảnh", "Cinema"), ("Hoài cổ", "Retro"), ("Đen trắng", "Black & white"), ("Lễ hội", "Festive"),
    ("Cơ bản", "Basic"), ("Dễ thương", "Cute"), ("Tình yêu", "Love"), ("Tết", "Tết"), ("Giáng sinh", "Christmas"), ("Halloween", "Halloween"), ("Trung thu", "Mid-Autumn"),
    ("Sinh nhật", "Birthday"), ("Tiệc", "Party"), ("Cưới", "Wedding"), ("Bốn mùa", "Seasons"), ("Bong bóng", "Bubbles"), ("Lấp lánh", "Sparkle"), ("Món ngon", "Food"),
    ("Tốt nghiệp", "Graduation"), ("Y2K", "Y2K"), ("Du lịch", "Travel"), ("Thiên nhiên", "Nature"), ("Học đường", "School"),
    // Bố cục
    ("1×4", "1×4"), ("1×3", "1×3"), ("2×2", "2×2"), ("2×3", "2×3"), ("Đơn", "Single"),
    // Bộ lọc
    ("Gốc", "Original"), ("Trong Veo", "Crystal"), ("Seoul", "Seoul"), ("Ulzzang", "Ulzzang"), ("Latte", "Latte"), ("Cam & Xanh", "Teal & Orange"), ("Neon", "Neon"), ("Noir", "Noir"), ("Đào Tơ", "Peach"), ("Sữa Tươi", "Fresh Milk"), ("Mật Ong", "Honey"), ("Bạc Hà", "Mint"),
    ("Buồng Trắng", "White Booth"), ("Anh Đào", "Sakura"), ("Sông Hàn", "Han River"), ("Chân Dung 400", "Portrait 400"), ("Vàng 200", "Gold 200"),
    ("Phú Sĩ", "Mount Fuji"), ("Tokyo Đêm", "Tokyo Night"), ("Rực Rỡ 100", "Vivid 100"), ("Máy Dùng Một Lần", "Disposable"), ("Trầm Mặc", "Moody"), ("Sa Mạc", "Dune"),
    ("Ảnh Lấy Liền", "Instant"), ("Thập Niên 70", "Seventies"), ("Nâu Xưa", "Sepia"), ("Đen Trắng", "Classic B&W"), ("Bạc", "Silver"), ("Sương Mờ", "Soft Mist"),
    ("Xuân Đỏ", "Red Spring"), ("Giáng Sinh", "Christmas"), ("Đèn Lồng", "Lantern"), ("Ma Mị", "Spooky"), ("Tiệc Tùng", "Party"),
    // Gợi ý dáng
    ("Hãy bước vào khung hình", "Step into the frame"), ("Dáng này cần thêm {} người", "This pose needs {} more"), ("Dáng này dành cho {} người", "This pose is made for {}"),
    ("Cả nhóm ", "everyone, "), ("Đẹp lắm, giữ nguyên nhé!", "Perfect, hold it!"), ("lùi lại một chút", "step back a little"), ("lại gần hơn một chút", "come a bit closer"),
    ("Đứng sát nhau hơn", "Stand closer together"), ("Đứng giãn ra một chút", "Spread out a little"), ("dịch sang trái", "move left"), ("dịch sang phải", "move right"),
    ("hạ thấp người xuống", "lower yourself a bit"), ("đứng cao lên một chút", "stand a bit taller"), ("Nghiêng đầu theo hình mẫu", "Tilt your head like the guide"), ("Sắp khớp rồi", "Almost there"),
    // Ánh sáng
    ("Ánh sáng tốt", "Good light"), ("Ánh sáng hơi yếu", "Slightly dim"), ("Ánh sáng yếu, nên bật thêm đèn", "Too dark, add a light"), ("Ngược sáng, nên quay mặt về phía đèn", "Backlit, face the light"), ("Ánh sáng gắt", "Harsh light"),
    ("ám vàng", "yellow cast"), ("ám xanh", "blue cast"), ("ám lục", "green cast"), ("ám hồng", "pink cast"),
    // Thư viện ảnh
    ("Ngày chụp", "Date taken"), ("Giờ trong ngày", "Time of day"), ("Dung lượng", "File size"), ("Kích thước", "Dimensions"), ("Tên", "Name"),
    ("Hôm nay", "Today"), ("Hôm qua", "Yesterday"), ("{} giờ", "{}:00"), ("1 ảnh", "1 photo"), ("{} ảnh", "{} photos"), ("Không đọc được", "Unreadable"),
    ("Tệp ảnh này bị hỏng hoặc không đọc được", "This photo is damaged or can't be read"), ("Không mở được ảnh: {}", "Couldn't open the photo: {}"),
    ("Đã chuyển ảnh vào Thùng rác", "Photo moved to the Recycle Bin"), ("Đã chuyển {} ảnh vào Thùng rác", "{} photos moved to the Recycle Bin"),
    ("Đã xoá {} ảnh, còn {} ảnh chưa xoá được", "{} photos deleted, {} couldn't be deleted"), ("Đã sao chép {} ảnh, dán được vào thư mục hoặc ứng dụng khác", "{} photos copied, paste them into a folder or another app"), ("Không xoá được ảnh: {}", "Couldn't delete the photo: {}"),
    ("ảnh hỏng hoặc không đọc được", "the image is damaged or unreadable"), ("không còn tệp này", "the file no longer exists"),
    ("tệp đang được dùng hoặc không có quyền xoá", "the file is in use or can't be deleted"),
    // Camera
    ("Camera đang được ứng dụng khác sử dụng. Hãy đóng ứng dụng đó rồi thử lại.", "Another app is using the camera. Close it, then try again."),
    ("Windows đang chặn quyền camera. Mở Cài đặt > Quyền riêng tư > Camera và cho phép ứng dụng.", "Windows is blocking the camera. Open Settings > Privacy > Camera and allow desktop apps."),
    ("Camera đã bị ngắt kết nối. Hãy cắm lại camera.", "The camera was disconnected. Plug it back in."), ("Không mở được camera: {}", "Couldn't open the camera: {}"),
    ("không tìm thấy thiết bị", "device not found"), ("không có thiết bị", "no device"), ("camera không có định dạng hình phù hợp", "the camera has no supported video format"),
    ("đặt chế độ camera", "setting the camera mode"), ("bộ giải mã MJPG", "MJPG decoder"), ("luồng hình bị ngắt, hãy kiểm tra dây cắm camera", "video stopped, check the camera cable"),
    ("Camera không gửi hình nữa. Hãy bấm Thử lại hoặc cắm lại camera.", "The camera stopped sending video. Press Try again or plug it back in."),
    ("Đã tự xoay hình cho đúng chiều", "Picture rotated upright"),
    // Chụp, ghép, lưu
    ("Giơ dấu OK trước camera để bắt đầu đếm ngược", "Show an OK sign to the camera to start the countdown"),
    ("Chọn ảnh", "Choose photos"), ("Ảnh", "Photos"), ("Ảnh quá nhỏ", "The image is too small"), ("Đã chọn {} ảnh, bấm chụp để ghép lần lượt.", "{} photos chosen. Press the shutter to use them in order."),
    ("Không xử lý được ảnh: {}", "Couldn't process the photo: {}"), ("Không xử lý lại được ảnh: {}", "Couldn't update the photo: {}"), ("Không ghép được ảnh: {}", "Couldn't build the layout: {}"),
    ("cỡ khung không hợp lệ", "invalid frame size"), ("ảnh chụp lỗi", "bad photo data"),
    ("không tạo được thư mục lưu", "can't create the photo folder"), ("Đã lưu {}", "Saved {}"), ("Đã tự lưu {}", "Auto-saved {}"), ("Đã lưu {} và {} tấm lẻ", "Saved {} and {} single shots"), ("Đã tự lưu {} và {} tấm lẻ", "Auto-saved {} and {} single shots"),
    ("Không lưu được ảnh: {}", "Couldn't save the photo: {}"), ("Đã sao chép ảnh", "Photo copied"), ("Không sao chép được: {}", "Couldn't copy: {}"),
    // Lỗi chung
    ("Lỗi {}: {}", "Error in {}: {}"), ("phân tích ảnh", "image analysis"), ("nhận dấu tay", "hand detection"), ("xử lý trực tiếp", "live processing"),
    ("chưa khởi tạo ONNX Runtime", "ONNX Runtime isn't initialized"), ("model điểm mốc sai định dạng", "bad landmark model"), ("model điểm mốc thiếu điểm tin cậy", "landmark model has no score"),
    ("luồng điểm mốc lỗi", "landmark thread failed"), ("model tách lớp sai định dạng", "bad segmentation model"), ("model tách nền sai định dạng", "bad background model"),
    ("model tách nền trả sai cỡ", "background model returned a wrong size"), ("model kiểu làm đẹp sai định dạng", "bad makeup style model"),
    ("thiếu thư mục assets/frames", "the assets/frames folder is missing"), ("không có khung nào trong assets/frames", "no frames found in assets/frames"),
    ("Không khởi tạo được card đồ hoạ (cần DirectX 12)", "Couldn't start the graphics card (DirectX 12 required)"),
    ("Thiếu thư mục assets hoặc runtime cạnh ứng dụng. Hãy giải nén lại đầy đủ.", "The assets or runtime folder is missing next to the app. Extract the app again."),
    // Cài đặt
    ("Chọn thư mục lưu ảnh", "Choose a photo folder"), ("Không ghi được vào thư mục này, hãy chọn thư mục khác", "Can't write to this folder, choose another one"),
    ("Ảnh mới sẽ lưu vào thư mục này", "New photos will be saved here"), ("Còn trống {}", "{} free"), ("Đã sao chép thông tin", "Info copied"), ("Đã khôi phục cài đặt mặc định", "Settings restored to defaults"),
    // Phím tắt
    ("Chung", "General"), ("Màn chụp", "Camera screen"), ("Màn ghép ảnh", "Editor"), ("Ảnh đã chụp", "Photos"),
    ("Mở Cài đặt", "Open Settings"), ("Hiện thông số", "Show stats"), ("Huỷ, đóng hoặc quay lại", "Cancel, close or go back"), ("Chụp", "Take photos"), ("Lật gương", "Mirror"), ("Chọn thẻ chỉnh", "Switch tab"),
    ("Lưu ảnh", "Save photo"), ("Xoá sticker đang chọn", "Delete selected sticker"), ("Xoá ảnh đang xem hoặc đang chọn", "Delete open or selected photos"), ("Chọn tất cả ảnh", "Select all photos"), ("Ảnh trước, ảnh sau", "Previous, next photo"),
    ("Phím cách", "Space"), ("{} đang dùng cho “{}”, hãy chọn phím khác", "{} is already used for “{}”, choose another"), ("Không dùng được {} làm phím tắt, hãy chọn phím khác", "{} can't be used as a shortcut, choose another"),
    ("{} dùng để sửa chữ, hãy chọn phím khác", "{} is used for editing text, choose another"),
    // Thư viện hiệu ứng
    ("Thư viện chưa có gì", "The library is empty"), ("Danh sách hiệu ứng không đọc được", "Couldn't read the effect list"),
    ("Danh sách hiệu ứng sai chữ ký nên đã bị từ chối", "The effect list has a bad signature and was rejected"),
    ("Hiệu ứng này vừa được sửa trên thư viện. Hãy thử lại sau vài phút.", "This effect was just changed in the library. Try again in a few minutes."),
    ("Hiệu ứng này cần bản app mới hơn", "This effect needs a newer version of the app"), ("Hiệu ứng này bị lỗi", "This effect is broken"),
    ("Không tải được: {}", "Couldn't download: {}"), ("Không dùng được NPU trên máy này. Ứng dụng tiếp tục chạy bằng CPU.", "The NPU can't be used on this PC. The app keeps running on the CPU."), ("Hình phẳng", "Flat"), ("1 người", "1 person"), ("bởi {}", "by {}"), ("{} người", "{} people"),
    ("thiếu item.json", "item.json is missing"), ("item.json sai cú pháp", "item.json has a syntax error"), ("công thức màu sai định dạng", "The color recipe has the wrong format"), ("nhóm bộ lọc không có: {}", "Unknown filter category: {}"),
    // Chỉnh máy ảnh
    ("Tự động ({} Hz)", "Auto ({} Hz)"), ("1/{} giây", "1/{} s"), ("{} giây", "{} s"), ("Máy ảnh không nhận lệnh này", "The camera didn't accept this command"),
    // Khởi động
    ("Đang khởi động", "Starting up"), ("Đang chuẩn bị AI", "Preparing AI"), ("Đang chuẩn bị bộ lọc và khung ảnh", "Loading filters and frames"), ("Đang mở máy ảnh", "Opening the camera"), ("Sẵn sàng", "Ready"),
    ("Phiên bản", "Version"), ("Hệ điều hành", "System"), ("Bộ xử lý", "Processor"), ("Card đồ hoạ", "Graphics"), ("Bo mạch chủ", "Motherboard"), ("Bộ nhớ (RAM)", "Memory (RAM)"), ("Máy ảnh đang dùng", "Camera in use"), ("Ổ lưu ảnh", "Photo drive"),
    ("{} luồng", "{} threads"), ("{} GB bộ nhớ riêng", "{} GB dedicated memory"), ("phóng {}%", "{}% scale"), ("còn trống {} trên {}", "{} free of {}"), ("Màn hình", "Display"), ("Chưa có camera", "No camera"), ("Không rõ", "Unknown"),
    ("Giao diện", "User interface"), ("Chạy model AI", "AI runtime"), ("Xử lý ảnh trên card đồ hoạ", "GPU image processing"), ("Tìm khuôn mặt", "Face detection"),
    ("Điểm mốc khuôn mặt, tách tóc và da", "Face landmarks, hair and skin"), ("Nhận dấu tay OK", "OK sign detection"), ("Tách nền", "Background separation"), ("Kiểu làm đẹp tự động", "Automatic makeup style"), ("Phông chữ", "Fonts"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn vietnamese(s: &str) -> bool {
        s.chars().any(|c| "ăâđêôơưĂÂĐÊÔƠƯ".contains(c) || ('\u{1EA0}'..='\u{1EF9}').contains(&c) || "àáãèéìíòóõùúýÀÁÃÈÉÌÍÒÓÕÙÚÝ".contains(c))
    }
    #[test]
    fn bảng_dịch_đủ_và_khớp() {
        for (i, (vi, en)) in EN.iter().enumerate() {
            assert!(EN[..i].iter().all(|e| e.0 != *vi), "trùng: {vi}");
            assert_eq!(vi.matches("{}").count(), en.matches("{}").count(), "{vi}");
            assert!(!en.is_empty() && (!vietnamese(&en.replace("Mây Booth", "")) || *en == "Tết"), "chưa dịch: {vi}");
        }
        let mut need: Vec<&str> = crate::params::DEFS.iter().map(|d| d.label).collect();
        need.extend(crate::filters::LOOKS.iter().map(|l| l.name));
        need.extend(crate::filters::CATEGORIES.iter().map(|c| c.1));
        need.extend(crate::compose::LAYOUTS.iter().map(|l| l.name));
        need.extend(crate::engine::Style::ALL.iter().map(|s| s.1));
        need.extend(crate::library::Sort::ALL.iter().map(|s| s.1));
        for n in need {
            assert!(find(n).is_some(), "thiếu bản dịch: {n}");
        }
    }
    /// Mọi câu đưa vào tr/trf/context trong mã nguồn đều phải có bản dịch.
    #[test]
    fn mã_nguồn_không_sót_câu_nào() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut dirs = vec![root.join("src"), root.join("../../app/src")];
        let mut n = 0;
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p.ends_with("lang.rs") || p.ends_with("selftest.rs") {
                    continue;
                }
                let s = std::fs::read_to_string(&p).unwrap();
                let s = s.split("#[cfg(test)]").next().unwrap();
                for open in ["tr(\"", "trf(\"", "anyhow!(\"", ".context(\"", "bail!(\"", "toast(\""] {
                    for part in s.split(open).skip(1) {
                        let text = part.split('"').next().unwrap();
                        if vietnamese(text) {
                            n += 1;
                            assert!(find(text).is_some() , "{}: thiếu bản dịch «{text}»", p.display());
                            assert!(open != "toast(\"", "{}: toast chưa gọi tr «{text}»", p.display());
                        }
                    }
                }
            }
        }
        assert!(n > 40, "{n}");
    }
    #[test]
    fn thay_chỗ_trống() {
        assert_eq!(trf("Đã lưu {} và {} tấm lẻ", &[&"a{}.png", &4]), "Đã lưu a{}.png và 4 tấm lẻ");
        assert_eq!(pick("Tim", ""), "Tim");
    }
}
