# y3p trong Firefox

Tiện ích cũng hoạt động trên Firefox 153 trở lên, trên máy tính. Trang này chỉ nói về những điểm khác ở đó: phần còn lại, hãy xem [Bắt đầu](./start.md). Trên điện thoại, hãy dùng [ứng dụng web](./web.md).

## Cài đặt {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info Tiện ích chưa có trên cửa hàng của Mozilla
Trong lúc chờ, hãy dùng [ứng dụng web](./web.md#install) trong Firefox. Sau này bạn có thể đồng bộ kho với tiện ích.
:::

</div>

1. Mở <a :href="$frontmatter.firefoxStore">trang của y3p trên addons.mozilla.org</a>. Hãy nhìn địa chỉ: địa chỉ phải bắt đầu bằng `https://addons.mozilla.org/`.
2. Nhấn **Thêm vào Firefox**, rồi nhấn **Thêm**.
3. Nhấn vào biểu tượng mảnh ghép trên thanh công cụ, rồi nhấn bánh răng bên cạnh y3p, và chọn **Ghim vào thanh công cụ**.
4. Nhấn nút y3p trên thanh công cụ, rồi nhấn **Thiết lập y3p**, và [tạo kho đầu tiên](./start.md#first-run).

Firefox tự cập nhật y3p.

::: warning Đừng bao giờ xóa y3p
Nếu bạn xóa tiện ích khỏi Firefox, các kho của bạn và mọi thứ khác mà y3p có trong trình duyệt này sẽ bị xóa. Hãy [xuất bản sao lưu](./backup.md#export) trước.
:::

## Firefox hỏi bạn điều gì {#permissions}

- **Khi bạn cài đặt,** Firefox cho biết y3p có thể nhập dữ liệu vào bộ nhớ tạm, điều cần thiết để sao chép, và y3p không yêu cầu thu thập dữ liệu.
- **Khi bạn thiết lập [đồng bộ](./sync.md),** Firefox hỏi y3p có được truy cập địa chỉ nơi lưu trữ của bạn không, và có được thu thập thông tin xác thực và thông tin nhận dạng cá nhân không. Với Google Drive và OneDrive, Firefox chỉ hỏi câu thứ hai.
- **Khi bạn bật [Cho phép luôn truy cập các trang web](./passkeys.md#before),** Firefox hỏi quyền truy cập vào mọi trang web.
- **Khi bạn quét bằng camera,** Firefox hỏi y3p có được dùng camera không.

Firefox gọi như vậy mỗi khi dữ liệu rời khỏi trình duyệt, kể cả khi dữ liệu đi đến máy chủ của chính bạn. **Chúng tôi không nhận được gì.** y3p gửi kho đã mã hóa của bạn, và chỉ gửi đến nơi lưu trữ bạn đã chọn. Hãy nhấn **Cho phép**, nếu không y3p không đồng bộ được.

Để thu hồi quyền, mở `about:addons`, chọn y3p, rồi chọn **Quyền hạn và dữ liệu**. Khi đó y3p ngừng đồng bộ cho đến khi bạn cho phép lại. Khi bạn ngừng đồng bộ kho cuối cùng, y3p tự trả lại các quyền này.

## Khác với Chrome ở điểm nào {#differences}

- **Không mở khóa được bằng sinh trắc học hoặc khóa truy cập.** Firefox chưa hỗ trợ việc đó cho tiện ích, nên bạn nhập mật khẩu chính. [Ứng dụng web thì làm được](./start.md#passkey).
- **[Khóa truy cập cho trang web](./passkeys.md) cần thêm thao tác nhấn.** Nếu chưa bật quyền luôn truy cập các trang web, hãy mở lại y3p mỗi khi trang tải xong. Các yêu cầu mà trang web gửi trong khi tải cần có cài đặt này, còn ô đăng nhập của trang web khác nằm bên trong một trang thì không hoạt động.
- **Không dùng được trong cửa sổ riêng tư.** y3p không hoạt động ở đó, và cũng không hoạt động nếu Firefox được đặt để không bao giờ ghi nhớ lịch sử.
- **Bản sao lưu nằm trong thư mục tải xuống.** Sau đó hãy chọn lại tệp để y3p kiểm tra. Chỉ khi đó bản sao lưu mới được tính.
- **Đổi phím để điền:** mở `about:addons`, nhấn bánh răng rồi chọn **Quản lý phím tắt tiện ích mở rộng**.
- **Những trang y3p không điền được:** các trang của chính Firefox và một số trang của Mozilla, chẳng hạn addons.mozilla.org. Ở đó, hãy sao chép.
- **Ít được bảo vệ hơn trước các tệp độc hại.** Một phần riêng của y3p đọc các ảnh và tệp mà bạn nhập. Trong Chrome, trình duyệt tách phần đó khỏi mạng và khỏi các kho của bạn. Trong Firefox, y3p tự làm việc đó, và cách này yếu hơn. Chỉ nhập những tệp mà bạn tin cậy.
