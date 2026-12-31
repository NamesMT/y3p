# Những gì y3p không bảo vệ được

## Trên thiết bị của bạn {#on-your-device}

- **Máy tính có phần mềm độc hại.** Phần mềm đó đọc được những gì bạn gõ, sao chép và nhìn thấy, và cả kho khi kho đang mở.
- **Có người ngồi vào máy tính của bạn khi kho đang mở.** Họ thấy được mọi thứ, trừ các giá trị bí mật có [lớp khóa bổ sung](./extra-lock.md). y3p hỏi mật khẩu chính trước khi đổi mật khẩu, tạo bộ khôi phục mới, thêm thiết bị hoặc thay đổi việc đồng bộ. Điều đó chặn được người chỉ có ít thời gian, nhưng không chặn được người đọc khóa từ bộ nhớ trình duyệt. Hãy khóa kho hoặc khóa máy tính trước khi rời đi.
- **Ai đó mở khóa được thiết bị của bạn,** nếu bạn [mở khóa bằng sinh trắc học hoặc khóa truy cập](./start.md#passkey). Bất kỳ ai biết mã PIN, hoặc có vân tay hay khuôn mặt được lưu trên thiết bị, cũng đều có thể mở kho.
- **Bảng nhớ tạm.** Các chương trình khác đọc được bảng nhớ tạm. y3p không xóa được bảng nhớ tạm sau khi bạn đóng Chrome, hoặc đóng thẻ ứng dụng web nơi bạn đã sao chép. Ứng dụng web thường chỉ xóa bảng nhớ tạm khi bạn quay lại thẻ đó. Lịch sử bảng nhớ tạm của Windows cũng có thể giữ lại một bản sao.
- **Trình duyệt xóa kho của bạn.** Trình duyệt có thể xóa mọi thứ mà [ứng dụng web](./web.md#keep-your-vault) lưu. Hãy giữ [bản sao lưu và bộ khôi phục của nó](./backup.md) tách khỏi thiết bị này.

## Khi bạn đăng nhập {#signing-in}

- **Trang web giả mạo.** Tiện ích không điền ở đó trừ khi chính bạn cho phép. Tiện ích không ngăn được bạn sao chép mật khẩu hoặc mã vào đó.
- **y3p giả mạo.** Trang web có thể vẽ một ô trông giống y3p. y3p không bao giờ hỏi mật khẩu chính bên trong một trang web, mà chỉ hỏi trong cửa sổ riêng, cửa sổ bật lên và trang đầy đủ của chính nó.
- **Khóa truy cập có thể sao chép.** [Khóa truy cập trong kho của bạn](./passkeys.md) có mặt trên mọi thiết bị đồng bộ kho và trong các bản sao lưu của bạn. Ai mở được kho đều có thể đăng nhập bằng khóa đó. Một số ngân hàng từ chối loại khóa này. Khóa trên khóa bảo mật thì không sao chép được.
- **Trang web nhận ra y3p.** Khóa truy cập cho biết nó đến từ y3p, và trang web nơi y3p đang hoạt động có thể nhận ra điều đó. Bằng cách yêu cầu khóa truy cập, trang web cũng có thể biết liệu bạn có thể đang giữ khóa cho trang đó ở đây hay không.
- **Một kho cho cả hai.** Nếu mật khẩu và mã ở chung một kho, ai mở được kho đó sẽ có cả hai. Điều này cũng đúng với khóa truy cập, vốn thường không cần mã. [Hai kho](./start.md#first-run) với mật khẩu chính khác nhau thì an toàn hơn.

## Khi bị mất hoặc bị đánh cắp {#lost-or-stolen}

- **Mật khẩu chính dễ đoán.** Ai có thiết bị của bạn hoặc bản sao ổ đĩa của nó đều có thể đoán không giới hạn. Ai có bộ khôi phục nghiêm ngặt cùng với bản sao lưu hoặc một tệp từ nơi lưu trữ của bạn cũng vậy. Hãy chọn [mật khẩu dài](../security.md#master-password).
- **Bộ khôi phục thường và bản sao lưu cùng ở trong tay một người.** Hai thứ đó cùng nhau mở được kho, không cần mật khẩu. Bộ khôi phục và một tệp từ nơi lưu trữ của bạn cũng vậy. [Hãy cất chúng ở hai nơi khác nhau](./backup.md#save-your-kit).
- **Thiết bị có đồng bộ bị đánh cắp.** Thiết bị đó có toàn bộ kho, được mật khẩu chính của bạn bảo vệ. Ai mở được kho trên đó cũng có thể sửa hoặc xóa những gì ở nơi lưu trữ. Với Google Drive và OneDrive, họ có thể xóa các tệp mà không cần mở kho, nếu trình duyệt đang đăng nhập ở đó. [Cần làm gì sau khi bị mất cắp](./sync.md#remove-a-device).
- **Bản sao mà ai đó đã có sẵn.** Mật khẩu chính mới, bộ khôi phục mới hay việc gỡ thiết bị đều không thay đổi được các bản sao đó. Mật khẩu hoặc bộ khôi phục cũ vẫn mở được chúng. [Cần làm gì khi đó](./backup.md#someone-may-have-it).
- **Mất tất cả.** Không ai đặt lại được mật khẩu chính của bạn. Nếu mất hết mọi thiết bị, bạn cần bộ khôi phục và một [bản sao lưu](./backup.md#restore) hoặc các [tệp đã đồng bộ](./sync.md#no-device-left). Bộ khôi phục nghiêm ngặt còn cần thêm mật khẩu.
