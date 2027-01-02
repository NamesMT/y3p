# Bắt đầu

## Chọn một ứng dụng {#choose-an-app}

| Ứng dụng | Dành cho ai |
|---|---|
| **Tiện ích Chrome** | [Chrome 157](../../../../docs/chrome-versions.md "Chrome 150 đến 156 cũng dùng được, nhưng ít tính năng hơn. Ví dụ, y3p không thể tự xóa mật khẩu đã sao chép khỏi bảng nhớ tạm.") trở lên trên máy tính. Tiện ích có thể [điền vào trang web](./fill.md) và [đăng nhập bằng khóa truy cập](./passkeys.md), và Chrome cũng ít có khả năng xóa kho của bạn ở đó hơn. [Cài đặt](#install) |
| **Ứng dụng web** | Lựa chọn nhanh cho mọi nền tảng, trên điện thoại và máy tính. Trên iPhone hoặc iPad, hoặc trong Safari trên Mac, hãy cài đặt **trước** khi tạo kho. [Cài đặt ứng dụng web](./web.md#install) |

**Dùng Firefox trên máy tính?** Cũng có tiện ích cho Firefox: [y3p trong Firefox](./firefox.md) nói rõ tiện ích đang ở giai đoạn nào và có gì khác.

**Bạn đã có sẵn một kho?** Hãy tải ứng dụng trước. Sau đó, ở trang đầu tiên của ứng dụng, chọn:

- **Khôi phục bản sao lưu**, nếu bạn có tệp sao lưu và bộ khôi phục của tệp đó. [Cách khôi phục](./backup.md#restore)
- **Tham gia kho đã đồng bộ**, nếu bạn đồng bộ kho. [Bằng một thiết bị khác](./sync.md#another-device), hoặc [khi không còn thiết bị nào](./sync.md#no-device-left)

## Cài đặt từ Cửa hàng Chrome trực tuyến {#install}

1. Mở [trang của y3p trên Cửa hàng Chrome trực tuyến](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Hãy nhìn địa chỉ: địa chỉ phải bắt đầu bằng `https://chromewebstore.google.com/` và kết thúc bằng `jdinbnhdmjdijmhglhphihcplkpapakl`.
2. Nhấn **Thêm vào Chrome**, rồi xác nhận.
3. Nhấn vào biểu tượng mảnh ghép trên thanh công cụ, rồi ghim y3p.
4. Nhấn nút y3p trên thanh công cụ, rồi nhấn **Thiết lập y3p**. Trang đầu tiên sẽ mở ra.

Chrome tự cập nhật y3p.

::: warning Đừng bao giờ xóa y3p
Nếu bạn xóa tiện ích khỏi Chrome, các kho của bạn và mọi thứ khác mà y3p có trong trình duyệt này sẽ bị xóa. Hãy [xuất bản sao lưu](./backup.md#export) trước.
:::

## Tải từ một thư mục {#load-it-from-a-folder}

Bạn chỉ cần cách này cho một phiên bản không có trên cửa hàng, hoặc phiên bản do bạn tự tạo. Khi đó, bạn phải tự cập nhật y3p. Hãy tải `y3p-extension-<version>.zip` từ [các bản phát hành của y3p](https://github.com/NamesMT/y3p/releases), hoặc [tự tạo tệp đó](https://github.com/NamesMT/y3p/blob/main/apps/extension/README.md) (tiếng Anh).

1. Giải nén tệp zip vào một chỗ cố định, chẳng hạn `C:\y3p` trên Windows. Chrome đọc các tệp ở đó mỗi lần khởi động.
2. Mở `chrome://extensions`, rồi bật **Chế độ dành cho nhà phát triển** ở trên cùng bên phải. Hãy để chế độ này luôn bật: nếu không, Chrome sẽ tắt y3p.
3. Nhấn **Tải tiện ích đã giải nén**, rồi chọn thư mục có tệp `manifest.json`.
4. Kiểm tra ID bên dưới tên “y3p authenticator - bản chính thức”. ID phải là `jdinbnhdmjdijmhglhphihcplkpapakl`. Dù thư mục nằm ở đâu, ID vẫn như vậy, và các kho của bạn gắn với ID này.
5. Nhấn vào biểu tượng mảnh ghép trên thanh công cụ, rồi ghim y3p.
6. Nhấn nút y3p trên thanh công cụ, rồi nhấn **Thiết lập y3p**. Trang đầu tiên sẽ mở ra.

## Tạo kho đầu tiên {#first-run}

Từ đây, tiện ích và ứng dụng web giống nhau.

1. Chọn giao diện, rồi nhấn **Tạo kho**.
2. Đặt tên cho kho và cho thiết bị này.
3. Nhấn **Gợi ý 5 từ ngẫu nhiên**, ghi lại các từ, rồi nhập chúng thêm một lần nữa. Hoặc nhập hai lần mật khẩu chính của riêng bạn, với ít nhất 8 ký tự. **Không ai đặt lại được mật khẩu này.**
4. Để tách riêng mã và mật khẩu, hãy bật **Tiếp theo, thiết lập một kho riêng cho mật khẩu**. Kho đó cần một mật khẩu khác, cùng bộ khôi phục và bản sao lưu riêng.
5. Nhấn **Tạo kho**.

## Lưu bộ khôi phục {#save-your-kit}

Bộ khôi phục là một mã trên giấy. Không có nó, bản sao lưu chỉ mở được trên thiết bị này, kể cả khi bạn biết mật khẩu chính.

1. Chọn **Thường** hoặc **Nghiêm ngặt**, rồi nhấn **Hiện bộ khôi phục của tôi**. Bộ khôi phục thường giúp được khi bạn quên mật khẩu. Bộ khôi phục nghiêm ngặt luôn cần có thêm mật khẩu. [So sánh hai loại](./backup.md#save-your-kit)
2. Nhấn **In bộ khôi phục**, hoặc chép mã ra giấy.
3. Nhấn **Tôi đã lưu**, nhập nhóm ký tự mà y3p hỏi, rồi nhấn **Xác nhận**.

## Mở khóa bằng sinh trắc học/khóa truy cập {#passkey}

Ứng dụng web và tiện ích Chrome cũng có thể mở khóa bằng sinh trắc học hoặc khóa truy cập. Khi đó chỉ cần vân tay, khuôn mặt hoặc mã PIN là đủ. Khóa truy cập có thể lưu trong Windows Hello, Trình quản lý mật khẩu của Google hoặc Chuỗi khóa iCloud chẳng hạn, hoặc trên khóa bảo mật.

Khóa truy cập này chỉ dùng để mở y3p. [Khóa truy cập cho trang web](./passkeys.md) là khóa khác: y3p giữ chúng trong kho và dùng chúng để đăng nhập vào trang web.

1. Mở **Cài đặt**, rồi **Mở khóa**, và bật **Mở khóa bằng sinh trắc học/khóa truy cập**.
2. Nhập mật khẩu chính của bạn, rồi nhấn **Bật**. Trình duyệt sẽ hỏi nơi lưu khóa truy cập, và yêu cầu vân tay, khuôn mặt hoặc mã PIN của bạn.

- **Bất kỳ ai mở khóa được thiết bị của bạn đều có thể mở kho,** kể cả các mục có [lớp khóa bổ sung](./extra-lock.md). Hãy để tùy chọn này tắt nếu người khác biết mã PIN của thiết bị hoặc của khóa truy cập, hoặc có vân tay lưu trên thiết bị.
- y3p thỉnh thoảng vẫn hỏi mật khẩu chính để bạn không quên.
- Tùy chọn này chỉ áp dụng cho một kho trên một thiết bị. Mật khẩu chính mới sẽ tắt nó đi.
- Nếu bạn tắt đi, một khóa truy cập tên “y3p” có thể vẫn nằm trong trình quản lý mật khẩu của bạn. Khóa đó không còn mở được gì nữa, và bạn có thể xóa nó ở đó.

Tính năng này cần trình duyệt và hệ điều hành mới, và không phải nơi lưu khóa truy cập nào cũng làm được. Nếu nơi bạn chọn không hỗ trợ, y3p sẽ báo cho bạn biết và bạn có thể chọn nơi khác.

## Thêm mục đầu tiên {#first-entry}

1. Nhấn nút có dấu cộng bên cạnh ô tìm kiếm.
2. Nhập **Tên** và **Khóa thiết lập** mà trang web hiển thị.
3. Nhấn **Lưu**.

Bạn cũng có thể [quét mã QR](./import.md#qr-code) hoặc [chuyển mã và mật khẩu từ ứng dụng khác sang](./import.md). Với mật khẩu, hãy mở **Mật khẩu** trước.

Để sao chép một mục, hãy nhấp vào mục đó trong cửa sổ bật lên của tiện ích, hoặc chạm vào mục đó trong danh sách trên điện thoại. Ở cửa sổ rộng, hãy nhấp vào mục đó rồi nhấn **Sao chép**.

## Lưu mã khôi phục của một trang web {#recovery-codes}

Nhiều trang web cho bạn các mã để đăng nhập khi không có bước xác minh thứ hai. Hãy giữ chúng cùng với mục:

1. Mở mục trong trang đầy đủ, nhấn **Sửa** rồi nhấn **Thêm mã khôi phục**.
2. Dán các mã, mỗi dòng một mã. Nếu chúng có số thứ tự hoặc nằm thành nhiều cột, hãy nhấn **Bỏ số thứ tự và tách cột**.
3. Nhấn **Lưu**.

Để xem và sao chép, hãy nhấn **Hiện** bên dưới **Mã khôi phục**. Đánh dấu **Đã dùng** bên cạnh mỗi mã bạn đã dùng.

**Hãy giữ thêm một bản ở nơi khác,** chẳng hạn trên giấy. Nếu bạn mất kho, những mã chỉ nằm trong đó sẽ không giúp được bạn. Chúng không phải là [bộ khôi phục](./backup.md#save-your-kit) dùng để mở y3p.

## Tạo bản sao lưu {#make-a-backup}

Hãy [xuất bản sao lưu](./backup.md#export) ngay bây giờ, trước khi bạn dựa vào y3p. Bạn làm xong khi thấy **Đã lưu bản sao lưu**. Hãy cất tệp và bộ khôi phục ở hai nơi khác nhau, tách khỏi thiết bị này.

Tiếp theo, bạn có thể [thiết lập đồng bộ](./sync.md).

## Thay đổi thêm cài đặt {#advanced}

**Cài đặt → Nâng cao** có những cài đặt mà hầu hết mọi người không cần thay đổi:

- **Thời gian chờ trước khi các nút khóa truy cập hoạt động:** ban đầu là nửa giây. Nhờ vậy, cú nhấp dành cho trang web không vô tình trả lời y3p. Chỉ có trong tiện ích.
- **Ẩn mật khẩu đang hiện sau:** ban đầu là 30 giây. Cũng áp dụng cho mã, token và ghi chú mà bạn cho hiện.
- **Nhắc tôi nhớ mật khẩu chính:** ban đầu là 7 ngày một lần. Áp dụng khi bạn mở khóa bằng sinh trắc học/khóa truy cập.
- **Xóa nội dung đã sao chép sau:** trong ứng dụng web. Trong tiện ích, cài đặt này nằm ở **Điền vào trang web**.

## Cập nhật tiện ích {#update}

Chrome tự cập nhật tiện ích cài từ cửa hàng. Chỉ khi bạn tải y3p từ một thư mục:

::: warning Đừng bao giờ nhấn Xóa
Nút **Xóa** trong Chrome sẽ xóa các kho của bạn và mọi thứ khác mà y3p có trên máy tính này.
:::

1. [Xuất bản sao lưu](./backup.md#export).
2. Thay các tệp trong thư mục của y3p bằng các tệp của [bản phát hành](https://github.com/NamesMT/y3p/releases) mới.
3. Mở `chrome://extensions`, rồi nhấn mũi tên tròn trên thẻ của y3p.
