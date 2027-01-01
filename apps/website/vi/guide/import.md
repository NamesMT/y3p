# Nhập và xuất

## Nhập từ ứng dụng khác {#apps}

Mở **Cài đặt → Nhập và xuất → Nhập từ ứng dụng khác**.

- **Trên điện thoại,** nhấn biểu tượng bánh răng ở trên cùng, rồi chọn **Nhập và xuất** trong danh sách.
- **Trên màn hình rộng,** bạn cũng có thể nhấn **Nhập** bên cạnh ô tìm kiếm.
- **Trong cửa sổ bật lên của tiện ích,** hãy nhấn **Mở trang đầy đủ** trước.

Bạn sẽ thấy một danh sách trước khi bất cứ thứ gì được lưu. Danh sách nêu rõ những gì y3p không nhận được, chẳng hạn mã đếm số lần dùng (HOTP) và mã của Steam. Hãy giữ ứng dụng kia cho những mã này.

### Google Authenticator {#google-authenticator}

1. Trên điện thoại, mở trình đơn của ứng dụng, chọn **Chuyển tài khoản**, **Xuất tài khoản**. Mỗi lần chỉ chọn tối đa 3 tài khoản: như vậy mã QR dễ đọc hơn.
2. Trong y3p, chọn **Google Authenticator**, rồi nhấn **Bật camera** và cho phép dùng camera.
3. Giữ điện thoại trước camera, cách 15 đến 25 cm. Nếu có nhiều mã QR, hãy đưa lần lượt từng mã.

**y3p nằm trên cùng chiếc điện thoại đó?** Hãy chụp màn hình từng mã QR (nếu điện thoại cho phép), rồi nhấn **Mở hoặc dán ảnh**. Hoặc nhập trên máy tính rồi [đồng bộ](./sync.md).

### 2FAS {#2fas}

1. Trên điện thoại, mở **Settings** (Cài đặt), **2FAS Backup**, rồi xuất một tệp, tốt nhất là có mật khẩu. Chuyển tệp sang thiết bị có y3p.
2. Trong y3p, chọn **2FAS**, rồi nhấn **Mở tệp**. Nếu tệp có mật khẩu, hãy nhập mật khẩu rồi nhấn **Mở**.

### authenticator.cc {#authenticator-cc}

1. Trong tiện ích đó, mở **Cài đặt**, **Sao lưu**, rồi tải tệp xuống. Nếu bạn đã đặt mật khẩu ở đó, hãy lấy tệp có mật khẩu.
2. Trong y3p, chọn **authenticator.cc**, rồi nhấn **Mở tệp**.

Tệp tải xuống không có mật khẩu thường là tệp văn bản, không chứa được khóa dạng thập lục phân. Nếu y3p báo rằng những mục như vậy không được nhập, hãy đặt mật khẩu trong tiện ích đó rồi lấy tệp có mật khẩu.

### Bitwarden {#bitwarden}

1. Trong ứng dụng web của Bitwarden, mở **Cài đặt**, **Xuất**. Tiện ích và ứng dụng máy tính cũng xuất được.
2. Chọn định dạng **.json (Encrypted)** và kiểu **Mật khẩu đã được bảo vệ**, rồi nhập một mật khẩu mới cho tệp.
3. Trong y3p, chọn **Bitwarden**, rồi nhấn **Mở tệp**. Nhập mật khẩu của tệp và nhấn **Mở**.

Đừng chọn kiểu **Tài khoản bị hạn chế**: chỉ tài khoản Bitwarden của bạn mới mở được tệp đó. y3p cũng đọc được **.json** và **.csv**, nhưng các tệp này không được mã hóa: hãy sớm xóa chúng. Trong hai loại này, **.json** tốt hơn: tệp CSV chỉ có thông tin đăng nhập và ghi chú, thiếu khóa truy cập, các mật khẩu trước đây và quy tắc của trang web. y3p không mở được **.zip**.

JSON chuyển sang cả các khóa truy cập dùng ES256 trên P-256. Khóa đầu tiên ở lại cùng thông tin đăng nhập của nó, ngay cả khi không có mật khẩu. Mỗi khóa truy cập tiếp theo trở thành một mục riêng. Mã dùng một lần cũng có mục riêng nếu có mật khẩu hoặc khóa truy cập. Ghi chú cũng được nhập, và từ JSON thì cả các mật khẩu trước đây. Thông tin đăng nhập đã lưu trữ có trong danh sách nhưng ban đầu không được chọn.

| Trong Bitwarden | Trong y3p |
|---|---|
| Trang web có quy tắc **Tên miền gốc** | Địa chỉ này và các tên miền phụ |
| **Máy chủ**, **Bắt đầu với** hoặc **Chính xác**, hoặc không có quy tắc riêng | Chỉ địa chỉ này. y3p xét tên máy chủ, không xét đường dẫn |
| **Biểu thức chính quy** hoặc **Không bao giờ** | Không được nhập |

Trang web không có quy tắc riêng sẽ theo thiết lập mặc định của bạn trong Bitwarden, và thiết lập đó không có trong tệp.

**Những thứ này ở lại Bitwarden:** khóa truy cập mà y3p không đọc được, trường tùy chỉnh, thẻ, danh tính, ghi chú bảo mật, khóa SSH, tệp đính kèm và mã của Steam. Danh sách nêu tên từng mục bị thiếu gì đó, và cho biết có thư mục hay bộ sưu tập nào không. Mục yêu thích và yêu cầu nhập mật khẩu chính trước khi mở một mục cũng không được nhập.

**Có tổ chức nào chia sẻ thông tin đăng nhập với bạn không?** Tệp xuất từ kho của riêng bạn không có chúng. Tổ chức có phần xuất riêng.

### Kiểm tra mã của bạn {#check-your-codes}

1. Xem qua danh sách rồi nhấn **Nhập**. Nút này cũng cho biết số mã sẽ nhập.
2. Nhấn **Xuất bản sao lưu** và [lưu tệp được mã hóa](./backup.md#export). Cho đến lúc đó, các mã mới chỉ có trên thiết bị này.
3. Mở **Mã** rồi so vài mã với ứng dụng kia. Cả hai phải hiện cùng một mã tại cùng một thời điểm.
4. Nếu mọi thứ đều đã được nhập, hãy xóa tệp xuất và mọi ảnh của các mã QR, kể cả trong thùng rác và trong dịch vụ đám mây đã sao chép chúng. Bất kỳ ai có chúng đều tạo được mã của bạn.

**Hãy giữ lại ứng dụng kia**, cùng các mã trong đó.

::: warning Có mục nào không được nhập?
Khi đó tệp xuất hoặc một ảnh có thể là bản sao duy nhất của mục đó. Hãy cất ở nơi an toàn, và chỉ xóa khi bạn không còn cần nữa.
:::

## Mật khẩu từ tệp CSV {#csv}

**Tệp CSV không được mã hóa.** Bất kỳ ai có tệp đều đọc được mật khẩu của bạn. Đừng lưu tệp trong thư mục được đồng bộ hoặc chia sẻ.

1. Trong trình duyệt hoặc ứng dụng kia, hãy xuất mật khẩu dạng CSV. Trong Chrome, mục đó nằm tại `chrome://password-manager/settings`.
2. Trong y3p, mở [phần nhập](#apps), chọn **Mật khẩu (CSV)**, rồi nhấn **Mở tệp**.
3. Xem qua danh sách rồi nhấn **Nhập**. Nút này cũng cho biết số mục sẽ nhập.
4. Nhấn **Xuất bản sao lưu** và [lưu tệp được mã hóa](./backup.md#export).
5. Đăng nhập vào một vài trang web bằng các mật khẩu vừa nhập vào y3p.
6. Nếu có gì không được nhập, hãy sao chép những gì bạn cần từ tệp CSV: tệp có thể là bản sao duy nhất. Sau đó, xóa tệp, kể cả trong thùng rác.

y3p đọc được các tệp của Chrome, Edge, Firefox, Safari, 1Password, LastPass, Bitwarden, Dashlane và Proton Pass. Với ứng dụng khác, dòng đầu tiên phải có các tên cột sau: `password`, và tên hoặc trang web. Với Bitwarden, [tệp JSON](#bitwarden) tốt hơn.

| Trong y3p | Cột trong tệp |
|---|---|
| Mật khẩu | `password` |
| Tên | `name` hoặc `title` |
| Trang web | `url` hoặc `website` |
| Tài khoản | `username`, hoặc `email` nếu cột đó trống |
| Ghi chú | `note`, `notes` hoặc `extra` |
| Một mã, dạng một mục riêng | `otpauth`, `totp` hoặc `otpsecret`, chứa liên kết thiết lập |

**Không có gì khác trong tệp được chuyển sang**, chẳng hạn thư mục và thẻ tín dụng. Danh sách sẽ cảnh báo về những cột đó. Danh sách cũng nêu tên các mục không có mật khẩu và những trang web mà y3p không nhận được, chẳng hạn những trang dùng `http`.

## Tệp từ y3p {#json}

Tệp JSON từ [**Xuất không mã hóa**](#move-out) có thể đưa trở lại. Mở [phần nhập](#apps), chọn **y3p (JSON)**, rồi nhấn **Mở tệp**. Tệp không được mã hóa: hãy xóa khi bạn không còn cần nữa.

**JSON không giữ lại lớp khóa bổ sung.** Sau khi nhập, hãy [thêm lại lớp khóa bổ sung](./extra-lock.md) cho từng mục cần bảo vệ. Để giữ nguyên các lớp khóa, hãy khôi phục bản sao lưu được mã hóa thay vào đó.

Các phiên bản trước cũng trở lại, nhưng mang ngày nhập. Những gì từng ở trong thùng rác có trong danh sách, và ban đầu không được chọn.

Tệp không có bộ khôi phục và không có các thiết bị. Để lấy lại cả kho, hãy [khôi phục bản sao lưu được mã hóa](./backup.md#restore).

## Một mã QR đơn lẻ {#qr-code}

- **Trên một trang web, bằng tiện ích:** mở cửa sổ bật lên ở đó rồi nhấn **Quét trang này để tìm mã QR**.
- **Trên giấy hoặc trên màn hình khác:** trong mục **Mã**, nhấn nút có dấu cộng **Thêm mã**, rồi nhấn **Đọc mã QR** và **Dùng camera**. Từ cửa sổ bật lên, thao tác này mở trang đầy đủ.
- **Trên chiếc điện thoại bạn đang cầm:** hãy chụp màn hình. Nhấn **Thêm mã**, **Đọc mã QR** và **Mở ảnh**.

Sau đó nhấn **Lưu**. Xóa ảnh chụp màn hình khi mã đã hoạt động.

## Chuyển sang ứng dụng khác {#move-out}

::: warning Những tệp này không được mã hóa
Bất kỳ ai lấy được tệp đều đọc được. Đừng lưu tệp trong thư mục được đồng bộ hoặc chia sẻ. Không tệp nào trong số này là bản sao lưu: chỉ [bản sao lưu được mã hóa](./backup.md#export) mới lấy lại được cả kho cùng bộ khôi phục và các thiết bị.
:::

| Chọn | Có | Thiếu |
|---|---|---|
| **Mọi thứ, dạng JSON** | Mật khẩu, khóa truy cập, mã, mã khôi phục, token, ghi chú, các phiên bản trước và thùng rác | Bộ khôi phục, các thiết bị và lớp khóa bổ sung |
| **Chỉ mật khẩu, dạng CSV** | Mật khẩu kèm tên, tài khoản, trang web và ghi chú | Khóa truy cập, mã, mã khôi phục, token, các phiên bản trước và thùng rác |
| **Chỉ mã, dạng liên kết thiết lập** | Một liên kết `otpauth://` cho mỗi mã, kèm tên và tài khoản của mã | Mọi thứ còn lại, kể cả ghi chú và trang web |

1. Mở **Cài đặt → Nhập và xuất → Xuất không mã hóa**.
2. Chọn một trong ba loại, nhập mật khẩu chính rồi nhấn **Tiếp tục**.
3. Đọc xem tệp sẽ có những gì, rồi nhấn **Lưu không mã hóa**.
4. Mở tệp trong ứng dụng kia. Ngay khi mọi thứ đã sang đó, hãy xóa tệp, kể cả trong thùng rác.

**Tệp CSV** dành cho hầu hết trình quản lý mật khẩu và trình duyệt, như Bitwarden, 1Password, Chrome và Firefox. Nếu ứng dụng kia hỏi tệp từ đâu ra, hãy chọn Chrome. Mục có nhiều trang web sẽ thành nhiều mục, mỗi trang web một mục.

**Các liên kết thiết lập** là văn bản mà nhiều ứng dụng xác thực đọc được. **Tệp JSON** có thể [đưa trở lại y3p](#json), và [định dạng](../../../../spec/export.md) (tiếng Anh) của tệp được mô tả bằng văn bản cho các chương trình khác.
