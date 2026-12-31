# Ứng dụng web

[web.y3p.app](https://web.y3p.app) hoạt động trên Chrome 157, Firefox 151, Safari 26 trở lên, cả khi ngoại tuyến. Ứng dụng có thể đồng bộ với [tiện ích](./start.md#choose-an-app). Chỉ tiện ích mới điền vào trang web hoặc đăng nhập bằng [khóa truy cập](./passkeys.md) được, và trình duyệt cũng ít có khả năng xóa kho của bạn ở đó hơn. Mục [Ai có thể thay đổi ứng dụng?](../security.md#who-can-change-the-app) nói rõ những điểm khác biệt còn lại.

## Cài đặt y3p {#install}

::: warning Trên iPhone hoặc iPad, hoặc trong Safari trên Mac, hãy cài đặt trước khi tạo kho
Trong trình duyệt, kho của bạn có thể bị xóa sau 7 ngày không truy cập. Ứng dụng đã cài đặt không có giới hạn đó, nhưng lúc đầu còn trống.
:::

Mở [web.y3p.app](https://web.y3p.app), sau đó:

| Ở đâu | Cách làm |
|---|---|
| **iPhone hoặc iPad** | Chọn **Chia sẻ → Thêm vào MH chính** |
| **Safari trên Mac** | Chọn **Tệp → Thêm vào Dock** |
| **Trình duyệt khác** | Nhấn **Cài đặt dưới dạng PWA** trên trang đầu tiên, hoặc tìm “Cài đặt” hoặc “Thêm vào màn hình chính” trong menu của trình duyệt |

Bây giờ hãy mở y3p từ biểu tượng mới, rồi [tạo kho đầu tiên](./start.md#first-run). Nếu bạn đã có sẵn một kho, hãy [khôi phục bản sao lưu](./backup.md#restore) hoặc tham gia kho đã đồng bộ, [bằng một thiết bị khác](./sync.md#another-device) hoặc [khi không còn thiết bị nào](./sync.md#no-device-left).

Nếu trình duyệt của bạn không cài đặt được ứng dụng, y3p vẫn hoạt động trong một thẻ. Khi đó bản sao lưu càng quan trọng hơn.

## Giữ kho của bạn {#keep-your-vault}

Trình duyệt có thể xóa mọi thứ mà một trang web lưu, ví dụ khi sắp hết dung lượng hoặc khi bạn xóa dữ liệu duyệt web. Chỉ có mật khẩu chính thì không lấy lại kho được.

Vì vậy, y3p hiện **Trình duyệt này có thể xóa kho này** cho đến khi một trong hai điều sau đúng:

- Bạn đã lưu bộ khôi phục, và y3p đã kiểm tra [bản sao lưu](./backup.md#export) của bạn. Trong Firefox và Safari, hãy chọn lại tệp vừa tải xuống để y3p kiểm tra.
- Bạn [đồng bộ](./sync.md), và y3p đã kiểm tra rằng bộ khôi phục bạn đã lưu mở được bản sao đã đồng bộ, hoặc một thiết bị khác cũng có kho này.

**Kho của bạn biến mất?** Ở trang đầu tiên, chọn [**Khôi phục bản sao lưu**](./backup.md#restore). Nếu bạn có đồng bộ kho, hãy chọn **Tham gia kho đã đồng bộ**, [bằng một thiết bị khác](./sync.md#another-device) hoặc [khi không còn thiết bị nào](./sync.md#no-device-left).

## Trong lúc làm việc {#while-you-work}

- Mỗi thẻ phải được mở khóa riêng.
- Tải lại một thẻ sẽ khóa thẻ đó.
- y3p chỉ xóa được bảng nhớ tạm khi thẻ nơi bạn đã sao chép còn mở, và thường chỉ khi bạn quay lại thẻ đó.
- Khi có phiên bản mới, nút **Cập nhật** sẽ lưu các biểu mẫu đang mở thành bản nháp và khóa các kho của bạn.

## Đồng bộ {#sync}

[Đồng bộ](./sync.md) hoạt động giống như trong tiện ích, với các điểm khác biệt sau:

- **Một máy chủ y3p** cho phép ứng dụng web theo mặc định. Nếu bạn đã đổi `--origins`, hãy thêm `https://web.y3p.app`.
- **Google Drive và OneDrive** yêu cầu bạn đăng nhập lại khoảng mỗi giờ một lần, mỗi dịch vụ trong một cửa sổ riêng. Cho đến khi bạn đăng nhập lại, các thay đổi vẫn ở lại trên thiết bị này. Trên iPhone, việc đăng nhập từ ứng dụng trên Màn hình chính có thể không thành công. Một máy chủ y3p hoặc S3 hoạt động ở đó mà không cần cửa sổ đó.
- **Nơi lưu trữ tương thích S3** cần quy tắc CORS này trên bucket. Bạn vẫn cần khóa của mình.

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```
