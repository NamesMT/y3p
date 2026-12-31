# Bộ khôi phục và bản sao lưu

**Bạn cần cả hai.** Tệp sao lưu chứa các mục của bạn, và chỉ bộ khôi phục mới mở được tệp đó trên thiết bị khác. Chỉ có mật khẩu chính thì không mở được. Hãy cất hai thứ ở hai nơi khác nhau, và đừng để thứ nào chỉ có trên thiết bị này.

**Mất thiết bị?** [Khôi phục bản sao lưu](#restore). **Quên mật khẩu?** [Xem những cách vẫn giúp được](#forgot-password).

## Lưu bộ khôi phục {#save-your-kit}

Bạn chọn bộ khôi phục khi tạo kho. Nếu bạn đã bỏ qua bước đó, hãy nhấn **Lưu bộ khôi phục** trong **Cài đặt → Sao lưu và khôi phục**. Mỗi kho cần bộ khôi phục và bản sao lưu riêng.

| Bộ khôi phục | Thứ mở được bản sao lưu |
|---|---|
| **Thường** | Chỉ riêng bộ khôi phục. Giúp được khi bạn quên mật khẩu chính, nhưng ai có cả bộ khôi phục và tệp đều mở được. |
| **Nghiêm ngặt** | Bộ khôi phục và mật khẩu chính vào thời điểm tạo bản sao lưu. Nếu bạn quên mật khẩu đó, bộ khôi phục không giúp được. |

1. Chọn một loại, rồi nhấn **Hiện bộ khôi phục của tôi**. y3p chỉ hiện bộ này đúng một lần.
2. Nhấn **In bộ khôi phục**, hoặc chép mã ra giấy. Chỉ quét mã bằng y3p: một số ứng dụng khác gửi nội dung quét được cho công cụ tìm kiếm.
3. Nhấn **Tôi đã lưu**, nhập nhóm ký tự mà y3p hỏi, rồi nhấn **Xác nhận**.

## Xuất bản sao lưu {#export}

1. Trong **Cài đặt → Sao lưu và khôi phục**, nhấn **Xuất bản sao lưu** hoặc **Xuất bản sao lưu mới**.
2. Nhấn **Xuất bản sao lưu được mã hóa**, rồi lưu tệp. Hãy giữ tên tệp mà y3p đề xuất, mỗi lần một tên mới.
3. y3p đọc lại tệp để kiểm tra. Chrome có thể cảnh báo rằng “trang web này có thể xem nội dung mà bạn chỉnh sửa”: trang web đó chính là y3p, nên hãy cho phép. Nếu thay vào đó bạn thấy **Chọn tệp**, hãy chọn bản sao lưu bạn vừa tải xuống.
4. Đợi đến khi hiện **Đã lưu bản sao lưu**. Chỉ khi đó mới tính là đã sao lưu. Nhấn **Xong**, rồi sao chép tệp vào ổ USB hoặc máy tính khác.

::: warning Đừng bao giờ lưu đè lên bản sao lưu cũ
Chrome làm trống tệp cũ trước. Nếu đúng lúc đó có sự cố, ví dụ kho bị khóa, bạn sẽ mất cả bản sao lưu cũ lẫn bản mới.
:::

Hãy xuất bản sao lưu ngay cả khi bạn có đồng bộ: những gì bạn xóa cũng bị xóa trên mọi thiết bị, và nơi lưu trữ có thể làm mất tệp.

## Khôi phục bản sao lưu {#restore}

Bạn cần tệp sao lưu và bộ khôi phục có vào thời điểm tạo bản sao lưu đó. Tên mà y3p đặt cho tệp kết thúc bằng tên ngắn của bộ khôi phục đó và `.y3p`. **Hãy thử làm việc này một lần trước khi cần đến**, trong một hồ sơ trình duyệt khác.

1. [Tải y3p](./start.md#choose-an-app) trên thiết bị mới. Ở trang đầu tiên, nhấn **Khôi phục bản sao lưu**, rồi nhấn **Chọn tệp**.
2. Nhập **Mã của bộ khôi phục** rồi nhấn **Mở bản sao lưu**, hoặc nhấn **Quét bộ khôi phục**. Với bộ khôi phục nghiêm ngặt, y3p sau đó sẽ hỏi mật khẩu chính vào thời điểm tạo bản sao lưu.
3. Đặt tên cho thiết bị. Với bộ khôi phục thường, hãy chọn thêm một mật khẩu chính mới.
4. Nhấn **Khôi phục kho này**, rồi xem mọi thứ có đủ không.

Nếu y3p đã có sẵn một kho trên thiết bị đó, **Khôi phục bản sao lưu** nằm trong **Cài đặt → Sao lưu và khôi phục**.

**Không có tệp sao lưu?** Nếu bạn có đồng bộ, bộ khôi phục mới nhất cũng có thể [mở kho trong nơi lưu trữ của bạn](./sync.md#no-device-left).

## Quên mật khẩu chính? {#forgot-password}

Không ai đặt lại được mật khẩu cho bạn. Những cách này vẫn có thể giúp:

- **Kho vẫn đang mở trên một thiết bị của bạn:** nhấn **Đổi mật khẩu** ở đó, trong **Cài đặt → Sao lưu và khôi phục**. Khi y3p hỏi mật khẩu cũ, nhấn **Sao chép mọi thứ sang kho mới**.
- **Kho đang bị khóa, và bạn có bộ khôi phục mới nhất (loại thường):** nhấn **Dùng mã của bộ khôi phục** trên màn hình khóa.
- **Bạn có bản sao lưu và bộ khôi phục thường của nó:** hãy [khôi phục](#restore) trên thiết bị khác hoặc trong một hồ sơ trình duyệt khác. Ở nơi vẫn còn kho, y3p sẽ hỏi mật khẩu của kho đó trước.

Bộ khôi phục nghiêm ngặt không giúp được nếu thiếu mật khẩu.

## Thay bộ khôi phục hoặc mật khẩu {#replace}

Trong **Cài đặt → Sao lưu và khôi phục**, nhấn **Tạo bộ khôi phục mới** hoặc **Đổi mật khẩu**. Sau đó hãy [xuất bản sao lưu mới](#export), vì các bản cũ không thay đổi:

- **Bộ khôi phục thường** chỉ mở được những bản sao lưu được xuất khi chính bộ đó đang được dùng. Hãy giữ nó chừng nào bạn còn giữ những bản sao lưu đó.
- **Bộ khôi phục nghiêm ngặt**, dù cũ hay mới, mở được mọi bản sao lưu của kho đó, nhưng chỉ khi có mật khẩu chính vào thời điểm tạo bản sao lưu đó.

**Nếu bạn thoát ra trước khi xác nhận bộ khôi phục mới,** hãy tạo ngay một bộ khác bằng nút **Lưu bộ khôi phục**. Cho đến lúc đó, bộ khôi phục cũ vẫn mở được kho trên thiết bị này, nhưng bộ khôi phục thường cũ sẽ không mở được bất kỳ bản sao lưu nào bạn xuất ra bây giờ.

## Có thể ai đó đã có bộ khôi phục hoặc mật khẩu của bạn {#someone-may-have-it}

**Chỉ tạo cái mới là chưa đủ.** Ai có một bản sao cũ của kho vẫn mở được bản sao đó. Và mọi bộ khôi phục nghiêm ngặt của một kho đều mở được kho đó mãi mãi, khi dùng cùng mật khẩu chính. Chỉ khi chuyển sang một kho mới, bạn mới chặn được họ, nhưng họ vẫn mở được những bản sao đã có trong tay:

1. Trong **Cài đặt → Sao lưu và khôi phục**, nhấn **Tạo bộ khôi phục mới** hoặc **Đổi mật khẩu**. Chọn **Có thể ai đó đã có bộ khôi phục** hoặc **Có thể ai đó đã biết mật khẩu**, rồi nhấn **Tiếp tục**.
2. Nhấn **Sao chép mọi thứ sang kho mới**. Kho mới cần một mật khẩu chính khác. Kho cũ vẫn giữ nguyên như trước.
3. Lưu bộ khôi phục của kho mới và xuất bản sao lưu của kho đó.
4. Sau đó y3p sẽ hiện **Những việc còn lại**: đồng bộ cho kho mới, các thiết bị khác của bạn và danh sách các mật khẩu, khóa truy cập cùng mã cần đổi trên các trang web. Hãy đổi những mục quan trọng trước. Với mỗi khóa truy cập của trang web, hãy đăng ký khóa thay thế rồi xóa khóa truy cập cũ trên trang web. Sau đó đánh dấu mục đó trong y3p. Với mã xác thực hai yếu tố, hãy thiết lập lại ở đó: các khóa thiết lập cũ vẫn tạo ra cùng những mã đó. Một mục sẽ được đánh dấu khi bạn lưu mật khẩu hoặc mã mới của mục đó trên thiết bị này, hoặc bạn có thể tự đánh dấu.

Bạn không cần làm hết cùng lúc: một thông báo phía trên danh sách mục sẽ đưa bạn quay lại **Những việc còn lại**. Cuối cùng, ở đó có tùy chọn ngừng đồng bộ kho cũ, xóa tệp của kho đó trên nơi lưu trữ và gỡ kho cũ khỏi thiết bị này.

Nếu một thiết bị bị đánh cắp, hãy [gỡ thiết bị đó khỏi đồng bộ](./sync.md#remove-a-device) nữa.
