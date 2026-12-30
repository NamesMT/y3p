# Đồng bộ

Các thiết bị của bạn dùng chung một kho qua nơi mà bạn chọn. Mỗi thiết bị đều có toàn bộ kho.

**Mất thiết bị?** [Gỡ thiết bị đó](#remove-a-device). **Không còn thiết bị nào?** [Lấy lại kho của bạn](#no-device-left).

::: warning Đồng bộ không phải là sao lưu
Những gì bạn xóa cũng bị xóa ở mọi nơi, và nơi lưu trữ có thể làm mất tệp. Hãy giữ cả [bộ khôi phục và tệp sao lưu](./backup.md).
:::

## Chọn nơi đồng bộ {#where}

| Nơi | Bạn cần gì | Nếu mất tất cả thiết bị, bạn cần bộ khôi phục và |
|---|---|---|
| **Một máy chủ y3p** | Mã mời từ chủ máy chủ, hoặc [máy chủ của riêng bạn](../server.md) (tiếng Anh) | Mã thiết bị từ chủ máy chủ |
| **Nơi lưu trữ tương thích S3** | Một bucket, và một khóa chỉ truy cập được bucket này | Địa chỉ, vùng, bucket, thư mục và một khóa |
| **Google Drive** | Một tài khoản Google | Cùng tài khoản đó |
| **OneDrive** | Một tài khoản Microsoft | Cùng tài khoản đó |

Với S3, hãy ghi lại các thông tin cài đặt này ngay bây giờ, và cất tách khỏi các thiết bị của bạn.

Người vận hành nơi lưu trữ không đọc được kho của bạn. Họ có thể thấy bạn đồng bộ khi nào và từ đâu, bạn có bao nhiêu thiết bị, và các tệp lớn bao nhiêu.

**Với ứng dụng web,** trước tiên hãy xem [những điểm khác biệt ở đó](./web.md#sync): S3 cần quy tắc CORS, và việc đăng nhập Google hoặc Microsoft có thể không thành công trên iPhone. Bản y3p bạn tự xây dựng chỉ có Google Drive và OneDrive nếu bạn thêm client ID của riêng mình.

## Kết nối thiết bị đầu tiên {#first-device}

1. Mở **Cài đặt → Đồng bộ** rồi nhấn **Thiết lập đồng bộ**.
2. Chọn nơi lưu trữ, nhấn **Tiếp tục**, rồi điền những gì được hỏi.
3. Nhấn **Kết nối**. Nếu Chrome hỏi y3p có được truy cập địa chỉ đó không, hãy cho phép. Với Google Drive hoặc OneDrive, nút đó là **Kết nối với Google Drive** hoặc **Kết nối với OneDrive**: hãy đăng nhập, rồi cho phép y3p dùng các tệp của riêng y3p ở đó.
4. Đợi đến khi thấy **Đã kết nối**. Chỉ khi đó kho mới thực sự đã được tải lên và được y3p đọc lại.

Mỗi kho được đồng bộ riêng.

## Thêm thiết bị khác {#another-device}

**Trên thiết bị đầu tiên**

1. Nhấn **Thêm thiết bị khác**, hoặc về sau nhấn **Cài đặt → Đồng bộ → Thêm thiết bị**.
2. Gửi **Mã ghép nối** cho chính bạn, hoặc lưu thành tệp.
3. Để **mật khẩu ghép nối** trên màn hình. **Đừng bao giờ gửi mật khẩu này**, kể cả cho chính bạn.

**Trên thiết bị mới**

1. Nhấn **Tham gia kho đã đồng bộ** trên trang đầu tiên, hoặc trong **Cài đặt → Quản lý kho**.
2. Chọn **Bằng một thiết bị khác**. Nhập mã và mật khẩu ghép nối, rồi nhấn **Tiếp tục**.
3. Kiểm tra địa chỉ hoặc tài khoản mà y3p hiện: chỉ tiếp tục nếu bạn nhận ra địa chỉ hoặc tài khoản đó. Nhập mật khẩu chính của kho rồi nhấn **Tham gia**.

**Mã của máy chủ y3p** dùng được một lần, trong 10 phút. **Mã cho S3 không tự hết hạn**, và mã chứa khóa của nơi lưu trữ: hãy xóa tin nhắn hoặc tệp khi bạn làm xong. **Mã cho Google Drive hoặc OneDrive** không chứa thông tin đăng nhập: thiết bị mới tự đăng nhập vào cùng tài khoản đó.

## Kiểm tra xem có hoạt động không {#check}

y3p đồng bộ khi kho đang mở khóa và cửa sổ y3p đang hiển thị, không phải trong một thẻ nền. Đợi đến khi dòng chữ bên dưới tên kho cho biết đã đồng bộ, chẳng hạn “Đã đồng bộ 5 phút trước”. Nếu dòng đó là một nút, hãy nhấn vào đó: y3p đang cần bạn.

**Cài đặt → Đồng bộ** cho biết kho được đồng bộ lần gần nhất khi nào, và vì sao nếu hiện không đồng bộ được. Cho đến khi hoạt động trở lại, các thay đổi vẫn ở lại trên thiết bị này.

**Sau khi có mật khẩu chính hoặc bộ khôi phục mới,** các thiết bị khác của bạn sẽ hỏi cái mới. Cho đến khi bạn nhập cái mới ở đó, cái cũ vẫn mở được kho trên thiết bị đó.

**Nếu hai thiết bị trùng tên,** hãy đổi tên một thiết bị trong **Cài đặt → Đồng bộ**. Điều này cũng xảy ra sau khi bạn sao chép cả một máy tính hoặc hồ sơ trình duyệt của máy đó. Nếu bạn không sao chép và cũng không thêm thiết bị nào, có thể người khác đang có kho của bạn: hãy [gỡ thiết bị đó](#remove-a-device).

**Có mật khẩu, bộ khôi phục hoặc thiết bị mới không phải do bạn tạo?** Có thể người khác đang giữ một thiết bị của bạn. Hãy [gỡ mọi thiết bị](#remove-a-device) mà bạn không biết hoặc không còn giữ, đặt mật khẩu chính khác ngay lập tức, rồi đọc [cần làm gì thêm](./backup.md#someone-may-have-it).

## Không còn thiết bị nào? {#no-device-left}

Bạn cần **bộ khôi phục mới nhất** của kho. Bộ khôi phục thường tự mở được. **Bộ khôi phục nghiêm ngặt cần thêm mật khẩu chính hiện tại**, nhưng bộ nghiêm ngặt cũ hơn cũng dùng được. Chỉ có mật khẩu mà không có bộ khôi phục thì không đủ.

1. Chuẩn bị sẵn những gì [bảng trên](#where) nêu cho nơi lưu trữ của bạn. Với máy chủ y3p, hãy hỏi chủ máy chủ [mã thiết bị](../server.md#commands) (tiếng Anh) khi đến bước 3: mã dùng được một lần, trong 10 phút.
2. [Cài đặt y3p](./start.md) trên thiết bị mới. Ở trang đầu tiên, nhấn **Tham gia kho đã đồng bộ**.
3. Chọn **Bằng bộ khôi phục** rồi nhấn **Tiếp tục**. Chọn nơi đặt kho, điền những gì y3p hỏi hoặc đăng nhập, rồi nhấn **Tiếp tục** lần nữa.
4. Nhập **Mã của bộ khôi phục** rồi nhấn **Tham gia**. Với bộ khôi phục nghiêm ngặt, y3p sau đó sẽ hỏi thêm mật khẩu chính.
5. Nếu bạn quên mật khẩu chính, hãy khóa kho và nhấn **Dùng mã của bộ khôi phục** trên màn hình khóa. Với bộ khôi phục loại thường, y3p sẽ yêu cầu đặt mật khẩu mới.
6. [Gỡ thiết bị bị mất](#remove-a-device).

Bạn cũng có thể [khôi phục bản sao lưu](./backup.md#restore), với bộ khôi phục có vào thời điểm tạo bản sao lưu đó.

## Gỡ thiết bị bị mất hoặc bị đánh cắp {#remove-a-device}

::: warning Gỡ thiết bị không xóa những gì đã có trên đó
Ai giữ thiết bị đó đều có thể thử đoán mật khẩu chính của bạn không giới hạn. Hãy đổi các mật khẩu quan trọng trên những trang web tương ứng, và thiết lập lại mã xác thực hai yếu tố ở đó.
:::

1. Trên một thiết bị khác, mở **Cài đặt → Đồng bộ → Thiết bị**. Nhấn **Gỡ** bên cạnh thiết bị bị mất.
2. Chọn **Thiết bị bị mất hoặc bị đánh cắp** rồi nhấn **Gỡ**.
3. Chấm dứt quyền truy cập của thiết bị đó vào nơi lưu trữ của bạn, theo hướng dẫn dưới đây. Cho đến lúc đó, thiết bị vẫn có thể sửa hoặc xóa các tệp ở đó, và ai mở được kho trên thiết bị đó đều đọc được dữ liệu mới.
4. Nếu có thể ai đó biết mật khẩu chính của bạn, hoặc kho đang mở trên thiết bị đó khi bị mất, hãy [sao chép mọi thứ sang kho mới](./backup.md#someone-may-have-it).

| Nơi | Cần làm gì |
|---|---|
| **Một máy chủ y3p** | Không cần làm gì thêm: quyền truy cập của thiết bị đã hết. Nếu kẻ trộm đã gỡ thiết bị của bạn trước, chủ máy chủ có thể [chấm dứt toàn bộ quyền truy cập](../server.md#commands) (tiếng Anh). Sau đó [kết nối lại từng thiết bị của bạn](../server.md#connect-a-device-again) (tiếng Anh), bằng bộ khôi phục. |
| **Nơi lưu trữ tương thích S3** | Tạo khóa mới ở đó rồi [đưa cho y3p](#another-storage-or-a-new-key). Xóa khóa cũ ngay lập tức. |
| **Google Drive, OneDrive** | Đăng xuất thiết bị đó trong tài khoản [Google](https://myaccount.google.com/device-activity) hoặc [Microsoft](https://account.microsoft.com/devices) của bạn rồi đổi mật khẩu ở đó. Hoặc [chuyển kho](#another-storage-or-a-new-key) sang máy chủ y3p hoặc S3. |

## Google Drive và OneDrive {#google-drive-and-onedrive}

y3p tạo thư mục **y3p** trong Google Drive, hoặc **Apps/y3p** trong OneDrive. y3p không thấy được các tệp khác của bạn. Đừng đổi tên hay di chuyển thư mục này hoặc những gì bên trong.

**Nếu y3p yêu cầu bạn đăng nhập lại,** nhấn **Đăng nhập**. Điều này có thể xảy ra sau khi bạn đăng xuất ở đó trong trình duyệt này. Trong ứng dụng web, việc này sẽ diễn ra khoảng mỗi giờ một lần.

**Nếu thư mục nằm trong thùng rác ở đó,** y3p báo **Kho không còn ở đó nữa**. Các mục của bạn vẫn còn trên thiết bị này. Hãy xuất bản sao lưu, khôi phục thư mục, rồi nhấn **Thử lại**.

**Sau khi đặt mật khẩu chính mới,** Google và Microsoft có thể còn giữ các phiên bản trước của tệp một thời gian. Những phiên bản đó mở được bằng mật khẩu cũ. Nếu ai đó biết mật khẩu cũ và vào được tài khoản đó, hãy đổi cả các mật khẩu quan trọng trên những trang web tương ứng.

## Nơi lưu trữ khác, hoặc khóa mới {#another-storage-or-a-new-key}

Trên một thiết bị, mở **Cài đặt → Đồng bộ → Chuyển kho hoặc đổi quyền truy cập** rồi chọn:

- **Nơi lưu trữ hoặc máy chủ khác:** y3p đọc nơi cũ thêm một lần rồi chuyển mọi thứ sang. Với S3, hãy chọn một thư mục không có tệp nào của kho này. Nếu nơi cũ đã mất hẳn, hãy [ngừng đồng bộ](#stop) ở đây rồi thiết lập đồng bộ ở nơi mới.
- **Khóa khác cho cùng nơi lưu trữ** (S3): hãy tạo khóa mới trước. Xóa khóa cũ khi tất cả thiết bị của bạn đã có khóa mới, hoặc xóa ngay nếu người khác có thể có khóa cũ.
- **Cùng máy chủ nhưng có địa chỉ khác:** hãy làm việc này trên từng thiết bị.

Sau khi chuyển kho hoặc đổi khóa, hãy cho các thiết bị khác của bạn chuyển theo:

1. Trên thiết bị đầu tiên, chọn **Đưa mã cập nhật cho thiết bị khác** trong **Chuyển kho hoặc đổi quyền truy cập**. Với máy chủ y3p, mỗi thiết bị cần một mã riêng.
2. Trên thiết bị kia, chọn **Tôi có mã cập nhật** ở cùng chỗ đó. Đọc mật khẩu của mã trên màn hình của thiết bị đầu tiên, và **đừng bao giờ gửi mật khẩu này**.
3. Với S3, hãy xóa tin nhắn có mã: mã chứa khóa của nơi lưu trữ.

Cho đến khi một thiết bị chuyển theo, những gì bạn lưu trên đó vẫn ở lại trên đó, và sẽ đi theo về sau. Nếu một thiết bị bị đánh cắp trước khi chuyển, hãy [gỡ thiết bị đó](#remove-a-device), và chấm dứt cả quyền truy cập của nó vào nơi cũ. Khi tất cả thiết bị đã chuyển xong, y3p đề nghị **Xóa các tệp cũ**.

## Ngừng đồng bộ {#stop}

Mở **Cài đặt → Đồng bộ → Ngừng đồng bộ**. Mỗi thiết bị vẫn giữ kho mà nó đang có.

- **Chỉ trên thiết bị này:** các thiết bị khác vẫn tiếp tục.
- **Trên tất cả thiết bị** (máy chủ y3p): không ai vào được nữa, nhưng các tệp được mã hóa vẫn nằm ở đó.
- **Trên tất cả thiết bị, và xóa các tệp:** hãy xuất bản sao lưu trước. Với S3, Google Drive hoặc OneDrive, hãy ngừng đồng bộ trên các thiết bị khác trước, nếu không chúng có thể tải kho lên lại. Trong Google Drive và OneDrive, các tệp được chuyển vào thùng rác.

Nếu không còn thiết bị nào dùng Google Drive hoặc OneDrive nữa, hãy thu hồi quyền bạn đã cấp ở [Google](https://myaccount.google.com/connections) hoặc [Microsoft](https://account.live.com/consent/Manage). Hãy làm việc này sau cùng: nó làm ngừng đồng bộ trên tất cả thiết bị của bạn.
