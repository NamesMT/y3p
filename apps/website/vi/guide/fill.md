# Điền vào trang web

Chỉ tiện ích mới điền vào trang web được. Trong ứng dụng web, hãy sao chép rồi dán. Để đăng nhập không cần mật khẩu, xem [Khóa truy cập cho trang web](./passkeys.md).

## Cho phép một trang web {#allow}

Mỗi mục có các trang web riêng, và y3p điền ở đó. Trên trang web khác, [y3p hỏi trước](#new-website). Còn hai cách khác để thêm trang web:

- **Trong mục:** nhập địa chỉ ở phần **Trang web** rồi lưu. Ở mục **Phạm vi**, chọn **Cả các miền con** nếu mục đó cũng dùng cho những địa chỉ như `login.example.com`.
- **Trong cửa sổ bật lên:** sao chép một mã khi bạn đang ở trên trang web. Nếu y3p hỏi có được phép điền ở đó không, hãy xem kỹ địa chỉ rồi nhấn **Cho phép**.

## Điền thông tin đăng nhập {#fill}

| Bằng | Làm thế này |
|---|---|
| **Cửa sổ bật lên** | Nhấn **Điền trên** kèm tên trang web. |
| **Biểu tượng y3p** | Nhấp vào ô mật khẩu hoặc ô mã, nhấn biểu tượng bên cạnh rồi chọn một mục trong cửa sổ bật lên. |
| **Bàn phím** | Nhấn <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. Nếu có đúng một mục phù hợp và mục đó không có [lớp khóa bổ sung](./extra-lock.md), y3p điền ngay. Nếu không, cửa sổ bật lên sẽ mở: gõ để tìm, chọn bằng phím mũi tên rồi nhấn Enter. |
| **Nút chuột phải** | Nhấp vào ô rồi chọn **Điền bằng y3p**. Cửa sổ bật lên sẽ mở: nhấp vào một mục. |

y3p không bao giờ gửi biểu mẫu: hãy tự nhấn nút trên trang web.

**Với nút chuột phải**, trước tiên hãy bật **Cài đặt → Điền vào trang web → Điền từ trình đơn chuột phải**.

**Trên Windows**, Alt+Shift cũng có thể đổi ngôn ngữ bàn phím. Hãy chọn phím khác tại `chrome://extensions/shortcuts`. Với Firefox, hãy xem [tại đây](./firefox.md#differences).

### Nút thao tác nhanh {#quick-button}

**Hiện nút thao tác nhanh bên cạnh ô nhập** được bật sẵn. Trước tiên, hãy mở y3p trên trang từ thanh công cụ hoặc nhấn <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. Phím tắt này cũng có thể điền ngay một mục phù hợp. Để tạo mật khẩu mà không điền gì, hãy mở y3p từ thanh công cụ.

Khi có [quyền luôn truy cập các trang web](./passkeys.md#before), nút này tự động hiện ra. Bạn có thể thay đổi riêng từng cài đặt khi thiết lập hoặc trong **Cài đặt → Điền vào trang web**.

Biểu tượng hiện trên trang chính, bên cạnh ô mật khẩu hoặc ô mã mà bạn đã nhấp vào. Nhấn Esc để ẩn. Hãy chọn tài khoản trong cửa sổ bật lên của y3p, kể cả khi chỉ có một tài khoản phù hợp. Nếu chỉ có một mục phù hợp, phím tắt ở trên có thể điền trong một bước.

Để tạo mật khẩu, nhấn biểu tượng bên cạnh ô mật khẩu, rồi chọn **Tạo mật khẩu → Dùng mật khẩu này**. Hãy xem kỹ trang web, nhập tên tài khoản và nhấn **Lưu**. Một mục sẽ được tạo trong kho đã chọn. Tài khoản của bạn trên trang web không thay đổi. Nếu ô đó dành cho mật khẩu mới, hãy sao chép mật khẩu vừa tạo rồi dán vào biểu mẫu.

### Trên trang web mới {#new-website}

Bạn mở cửa sổ bật lên bằng nút thao tác nhanh, bàn phím hoặc nút chuột phải, rồi chọn một mục chưa dành cho trang web này. Khi đó y3p sao chép mục đó và hỏi:

- **Cho phép và điền** thêm trang web vào mục. Nhấn Enter, hoặc nhấp vào mục lần nữa, cũng vậy.
- **Chỉ điền lần này** không thêm trang web. <kbd>Ctrl</kbd>+nhấp vào mục, hoặc <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, sẽ làm việc này ngay.

**Nếu mục đã thuộc về một trang web khác, hãy xem kỹ địa chỉ:** trang này có thể là giả mạo. Khi đó y3p chỉ điền khi bạn nhấn một trong hai nút này.

## Lưu thông tin đăng nhập {#save}

Nhập tài khoản và mật khẩu trên trang web. Trước khi gửi, hãy mở y3p từ thanh công cụ và nhấn **Lưu thông tin đăng nhập trên trang này**. Kiểm tra biểu mẫu rồi nhấn **Lưu**.

**Để y3p tự động hỏi,** hãy bật [quyền luôn truy cập các trang web](./passkeys.md#before) và **Đề nghị lưu thông tin đăng nhập** khi thiết lập hoặc trong **Cài đặt → Điền vào trang web**. Sau khi bạn đăng nhập, đăng ký hoặc đổi mật khẩu, một thanh nhỏ trên trang sẽ hỏi có lưu thông tin đăng nhập không. Nhấn **Lưu** và y3p sẽ mở ra. Hãy cập nhật mục đã có hoặc chọn **Lưu thành mục mới**.

- **Khi y3p đang bị khóa,** nó vẫn hỏi, vì lúc đó không thể biết thông tin đã được lưu chưa. Hãy mở khóa để lưu.
- Sau khi bạn nhấn **Để sau**, y3p không hỏi nữa trên trang web đó cho đến khi bạn đóng trình duyệt.
- Nếu bạn không trả lời trong 5 phút hoặc một kho bị khóa, y3p sẽ quên thông tin đăng nhập.
- y3p không hỏi trong cửa sổ riêng tư hoặc với khung đăng nhập thuộc về trang web khác.

**Trình duyệt cũng hỏi?** Hãy tắt tính năng lưu trong cài đặt trình quản lý mật khẩu của trình duyệt.

## Tại sao không điền được? {#why-not}

- **Địa chỉ không nằm trong danh sách trang web của mục.** Hãy so từng ký tự. Nếu bạn không biết địa chỉ đó, có thể đó là trang web giả mạo: đừng cho phép.
- **Trang không dùng https.** y3p không điền ở đó, vì người khác trên mạng có thể đọc được.
- **Ô đăng nhập thuộc về một trang web khác.** Một số trang hiển thị ô như vậy bên trong trang của mình. y3p không điền vào ô đó.
- **y3p không tìm thấy ô nào để điền.** y3p bỏ qua các ô mà nó không chắc chắn. Khi đó, hãy sao chép rồi dán.
- **Đó là trang của chính Chrome.** Các tiện ích không điền ở đó được.
- **Có nhiều mục phù hợp, kho đang khóa, hoặc mục có lớp khóa bổ sung.** Khi đó phím tắt sẽ mở cửa sổ bật lên để bạn mở khóa và chọn.

Sao chép thì lúc nào cũng được, kể cả trên trang web giả mạo. **Hãy xem kỹ địa chỉ trước khi dán.**
