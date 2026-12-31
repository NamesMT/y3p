# Cách y3p bảo vệ bạn

Thiết bị của bạn mã hóa các mục trước khi lưu hoặc đồng bộ chúng. y3p không bao giờ gửi kho, mật khẩu chính hay bộ khôi phục cho chúng tôi.

[Những gì y3p không bảo vệ được](./guide/limits.md) · [Báo riêng cho chúng tôi một vấn đề](../../../SECURITY.md) (tiếng Anh)

## Ai xem được gì? {#who-can-see-what}

| Ai đó có | Họ làm được gì |
|---|---|
| **Một tệp từ nơi lưu trữ của bạn** | Không đọc được các mục, và không đoán được mật khẩu: họ thiếu [khóa bí mật](#master-password). |
| **Thiết bị của bạn, hoặc bản sao ổ đĩa của nó** | Không đọc được các mục khi kho đang khóa. Nhưng có thể đoán mật khẩu không giới hạn. |
| **Kho của bạn khi đang mở** | Đọc và thay đổi mọi thứ. Riêng các giá trị bí mật có [lớp khóa bổ sung](./guide/extra-lock.md) thì họ không đọc được, nhưng có thể thay thế hoặc xóa. |
| **Bộ khôi phục thường, và bản sao lưu hoặc một tệp từ nơi lưu trữ** | Đọc mọi thứ, không cần mật khẩu của bạn. |
| **Bộ khôi phục nghiêm ngặt, và bản sao lưu hoặc một tệp từ nơi lưu trữ** | Không đọc được các mục nếu thiếu mật khẩu vào thời điểm tạo tệp đó. Nhưng có thể đoán mật khẩu không giới hạn. |

**Người vận hành nơi lưu trữ của bạn** còn thấy được địa chỉ internet (IP) của bạn, bạn đồng bộ khi nào, bạn có bao nhiêu thiết bị và các tệp lớn bao nhiêu. Họ có thể xóa tệp, giữ lại tệp mới hoặc đưa ra tệp cũ. y3p báo cho bạn nếu thiếu tệp, hoặc có tệp cũ hơn những gì các thiết bị của bạn biết. y3p không báo được về tệp mới hơn mà chúng chưa biết. Mỗi thiết bị đều có toàn bộ kho.

[Chính sách quyền riêng tư](./privacy.md) (tiếng Anh) liệt kê mọi thứ được lưu và gửi đi.

## Ai có thể thay đổi ứng dụng? {#who-can-change-the-app}

- **Tiện ích từ một thư mục:** ai đã đưa tệp cho bạn, và ai có thể thay đổi các tệp đó trên máy tính của bạn.
- **Tiện ích từ Cửa hàng Chrome trực tuyến:** người phát hành tiện ích ở đó. Chrome kiểm tra chữ ký của tiện ích.
- **[Ứng dụng web](./guide/web.md):** ai kiểm soát máy chủ chứa trang web đó, mỗi khi ứng dụng cập nhật. Một bản đã bị chỉnh sửa có thể đọc mật khẩu của bạn. Ứng dụng không tải script nào từ các trang web khác.

Bạn có thể [kiểm tra các tệp của ứng dụng web](../../web/README.md#check-a-deployment) (tiếng Anh) bằng cách đối chiếu với các mã kiểm tra được công bố mỗi lần cập nhật trang. GitHub lưu chúng trong 90 ngày.

## Mật khẩu chính và khóa bí mật của bạn {#master-password}

**Argon2id** biến mật khẩu chính của bạn thành khóa. Mỗi lần đoán cần 64 MiB bộ nhớ.

Mỗi kho còn có một **khóa bí mật** ngẫu nhiên, và mật khẩu không mở được gì nếu thiếu khóa đó. Khóa nằm trên các thiết bị của bạn, trong bộ khôi phục **nghiêm ngặt** và trong mã ghép nối, nhưng không bao giờ nằm trong các tệp ở nơi lưu trữ của bạn.

**Bản sao ổ đĩa của thiết bị có thể chứa cả kho được mã hóa lẫn khóa bí mật của nó.** Khi đó chỉ có mật khẩu chính bảo vệ kho, nên hãy chọn mật khẩu dài, chẳng hạn 5 từ ngẫu nhiên.

Bộ khôi phục **thường** thì chứa một mã ngẫu nhiên để mở kho mà không cần mật khẩu. [Hãy cất nó tách khỏi bản sao lưu](./guide/backup.md#save-your-kit).

## Các mục của bạn {#entries}

Chúng được mã hóa bằng **XChaCha20-Poly1305**, với một khóa mới cho mỗi tệp. Nếu ai đó không có khóa của kho mà sửa tệp, y3p sẽ nhận ra và từ chối tệp đó.

[Phần đầu của mỗi tệp](../../../spec/format.md#3-file-layout) (tiếng Anh) không được mã hóa. Phần này chứa các ID ngẫu nhiên, số lần thiết bị đã lưu, thông tin có bộ khôi phục thường hay không, và thời điểm gần đúng khi mật khẩu hoặc bộ khôi phục được đổi lần gần nhất. Tệp lớn dần theo từng nấc 32 KiB, nên kích thước chỉ cho biết sơ bộ lượng dữ liệu bên trong.

## Khi hai thiết bị không khớp nhau {#two-devices}

Mỗi thiết bị chỉ ghi tệp của riêng mình và đọc tệp của các thiết bị khác. Nếu hai thiết bị cùng đổi một mật khẩu, mã, token hoặc ghi chú, y3p giữ cả hai phiên bản và cho bạn xem. Nếu cùng đổi một tên, tài khoản hoặc trang web, chỉ thay đổi sau cùng được giữ lại.

Thiết bị mà bạn đã gỡ không thể tự quay lại, và những gì nó lưu sau đó chỉ được y3p tiếp nhận khi bạn đồng ý. Nó vẫn giữ những gì đã có: sau khi bị mất cắp, hãy đổi cả các mật khẩu quan trọng trên những trang web tương ứng, và thiết lập lại mã xác thực hai yếu tố ở đó. [Xem đầy đủ các bước](./guide/sync.md#remove-a-device).

## Trang web, mã QR và việc nhập dữ liệu {#websites}

Tiện ích chỉ [điền](./guide/fill.md) khi bạn yêu cầu, chỉ trên các trang web bạn đã cho phép cho mục đó, luôn luôn hoặc một lần, và không bao giờ điền vào ô mà một trang hiển thị từ trang web khác.

Tiện ích chỉ đăng nhập bằng [khóa truy cập](./guide/passkeys.md) sau khi bạn nhấn một nút trong y3p, và chỉ trên trang web gốc hoặc [trang web liên quan](./guide/passkeys.md#related-origins) được trang web gốc cho phép rõ ràng. Trình duyệt mới là bên cho biết trang web nào đang yêu cầu, chứ không phải trang đó. Trang web chỉ nhận chữ ký, không bao giờ nhận khóa riêng tư.

Mã QR và tệp của ứng dụng khác được đọc tách biệt với phần còn lại, không có quyền truy cập mạng. Phần này không bao giờ nhận được mật khẩu chính hay một kho đang mở, và chỉ thấy bộ khôi phục của bạn nếu bạn quét nó hoặc mở ảnh của nó.

## Cách y3p được kiểm tra {#checked}

- Hàng nghìn bài kiểm thử tự động, kể cả trong trình duyệt thật.
- Dữ liệu ngẫu nhiên và bị hỏng được đưa vào mọi thành phần đọc kho, mã, ảnh và tệp của ứng dụng khác.
- Nhiều thiết bị giả lập thay đổi kho một cách ngẫu nhiên qua mạng kém. Không giá trị đã lưu nào được phép mất.
- [Một chương trình thứ hai](../../../tools/second-reader/README.md) (tiếng Anh), chỉ được viết dựa trên [định dạng công khai](../../../spec/README.md) (tiếng Anh), phải đọc và ghi ra đúng các byte giống hệt. Có sẵn [các tệp kiểm thử](../../../vectors/README.md) (tiếng Anh) cho chương trình của riêng bạn.
- Các mô hình AI từ nhiều nhà cung cấp xem xét mã nguồn độc lập với nhau.

**Còn thiếu:** một cuộc kiểm định bởi các chuyên gia bảo mật độc lập. [Bạn có thể giúp](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it) (tiếng Anh).

Định dạng này được công khai, nên dữ liệu của bạn không phụ thuộc vào ứng dụng này. Cho đến bản phát hành đầu tiên, định dạng vẫn có thể thay đổi. Từ đó trở đi, mọi bản y3p mới hơn đều mở được các kho cũ.
