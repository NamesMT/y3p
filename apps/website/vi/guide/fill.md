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
| **Bàn phím** | Nhấn <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. Nếu có đúng một mục phù hợp và mục đó không có [lớp khóa bổ sung](./extra-lock.md), y3p điền ngay. Nếu không, cửa sổ bật lên sẽ mở: gõ để tìm, chọn bằng phím mũi tên rồi nhấn Enter. |
| **Nút chuột phải** | Nhấp vào ô rồi chọn **Điền bằng y3p**. Cửa sổ bật lên sẽ mở: nhấp vào một mục. |

y3p không bao giờ gửi biểu mẫu: hãy tự nhấn nút trên trang web.

**Với nút chuột phải**, trước tiên hãy bật **Cài đặt → Điền vào trang web → Điền từ trình đơn chuột phải**.

**Trên Windows**, Alt+Shift cũng có thể đổi ngôn ngữ bàn phím. Hãy chọn phím khác tại `chrome://extensions/shortcuts`. Với Firefox, hãy xem [tại đây](./firefox.md#differences).

### Trên trang web mới {#new-website}

Bạn mở cửa sổ bật lên bằng bàn phím hoặc nút chuột phải, rồi chọn một mục chưa dành cho trang web này. Khi đó y3p sao chép mục đó và hỏi:

- **Cho phép và điền** thêm trang web vào mục. Nhấn Enter, hoặc nhấp vào mục lần nữa, cũng vậy.
- **Chỉ điền lần này** không thêm trang web. <kbd>Ctrl</kbd>+nhấp vào mục, hoặc <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, sẽ làm việc này ngay.

**Nếu mục đã thuộc về một trang web khác, hãy xem kỹ địa chỉ:** trang này có thể là giả mạo. Khi đó y3p chỉ điền khi bạn nhấn một trong hai nút này.

## Tại sao không điền được? {#why-not}

- **Địa chỉ không nằm trong danh sách trang web của mục.** Hãy so từng ký tự. Nếu bạn không biết địa chỉ đó, có thể đó là trang web giả mạo: đừng cho phép.
- **Trang không dùng https.** y3p không điền ở đó, vì người khác trên mạng có thể đọc được.
- **Ô đăng nhập thuộc về một trang web khác.** Một số trang hiển thị ô như vậy bên trong trang của mình. y3p không điền vào ô đó.
- **y3p không tìm thấy ô nào để điền.** y3p bỏ qua các ô mà nó không chắc chắn. Khi đó, hãy sao chép rồi dán.
- **Đó là trang của chính Chrome.** Các tiện ích không điền ở đó được.
- **Có nhiều mục phù hợp, kho đang khóa, hoặc mục có lớp khóa bổ sung.** Khi đó phím tắt sẽ mở cửa sổ bật lên để bạn mở khóa và chọn.

Sao chép thì lúc nào cũng được, kể cả trên trang web giả mạo. **Hãy xem kỹ địa chỉ trước khi dán.**
