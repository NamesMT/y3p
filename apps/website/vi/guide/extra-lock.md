# Lớp khóa bổ sung

Lớp khóa này dành cho những mục quan trọng nhất, như ngân hàng và email của bạn. y3p mã hóa thêm một lần nữa các giá trị bí mật của chúng: mật khẩu, khóa truy cập, khóa thiết lập, token, mã khôi phục và ghi chú. Từ đó, y3p hỏi mỗi lần trước khi dùng các giá trị này, ngay cả khi kho đang mở. Vì vậy, người thấy kho của bạn đang mở cũng không đọc được chúng.

Không mục nào có lớp khóa này cho đến khi bạn thêm vào.

## Thêm vào một mục {#add}

1. Mở mục đó trong trang đầy đủ, rồi nhấn **Thêm lớp khóa bổ sung** ở bên dưới. Trong cửa sổ bật lên của tiện ích, hãy nhấn **Mở trang đầy đủ** trước.
2. Đọc xem lớp khóa làm gì và không thay đổi được gì, rồi nhấn **Tiếp tục**.
3. Nhập mật khẩu chính của bạn, rồi nhấn **Thêm lớp khóa bổ sung**. Bạn cũng có thể dùng bộ khôi phục thường, hoặc [sinh trắc học/khóa truy cập](./start.md#passkey) nếu đã bật.

Sau đó:

- **[Xuất một bản sao lưu mới](./backup.md#export),** và để các thiết bị khác của bạn [đồng bộ](./sync.md). Các tệp cũ hơn vẫn có các giá trị bí mật không có lớp khóa này.
- **Trước đây có ai khác từng mở kho của bạn không?** Nếu có, hãy đổi cả mật khẩu trên trang web, và thiết lập lại mã ở đó.
- **Nếu y3p không khóa được một bản sao trước trên thiết bị này,** y3p sẽ báo cho bạn. y3p đề nghị xóa bản sao đó, trừ khi kho vẫn còn mở bằng mật khẩu hoặc bộ khôi phục cũ.
- **Tài khoản có cả mật khẩu và khóa truy cập?** Nếu nằm chung trong một mục, một lớp khóa sẽ bảo vệ cả hai. Nếu là hai mục riêng, hãy khóa từng mục. y3p đề nghị [khóa cả hai](./passkeys.md#extra-lock) khi tài khoản và trang web trùng khớp. Hãy kiểm tra từng mục ngay cả khi không có gợi ý.
- **Nếu bạn thấy “Một phần của mục này chưa được khóa”,** một thiết bị khác đã lưu mục này trước khi biết về lớp khóa. Hãy nhấn **Khóa cả phần này**.

Để thôi dùng, hãy nhấn **Gỡ lớp khóa bổ sung** ở cùng chỗ đó. y3p cũng hỏi khi bạn làm việc này. Các phiên bản trước của giá trị bí mật vẫn bị khóa.

## Khi nào y3p hỏi {#when}

Mỗi lần bạn hiện, sao chép, điền hoặc thay đổi một giá trị bí mật của mục, cả với từng mã và mỗi lần bạn đăng nhập bằng [khóa truy cập](./passkeys.md) của mục đó. Mật khẩu chính, bộ khôi phục thường hoặc sinh trắc học/khóa truy cập sẽ mở được. Chỉ có bộ khôi phục nghiêm ngặt thì chưa đủ.

- **y3p không ghi nhớ câu trả lời của bạn.** Chỉ khi bạn đang sửa mục hoặc xem các phiên bản trước, một lần trả lời mới đủ cho đến khi bạn đóng lại.
- **Trước khi điền,** y3p nêu tên mục và trang web. Chỉ tiếp tục nếu cả hai đều đúng. Phím tắt không bao giờ điền ngay một mục như vậy: nó mở cửa sổ bật lên để bạn nhấp vào mục.
- **Với nhiều mục cùng lúc,** chẳng hạn khi xuất không mã hóa, y3p chỉ hỏi một lần. Tệp đó có các giá trị bí mật mà không có lớp khóa nào.
- **y3p không hỏi** khi bạn đổi tên hoặc tài khoản, hay xóa mục. Nhưng y3p có hỏi khi bạn thêm một trang web.

## Những gì vẫn đọc được {#readable}

Khi kho đang mở: tên, tài khoản, biểu tượng và trang web, thời điểm token hết hạn, và thời điểm từng giá trị bí mật được thay đổi. Với khóa truy cập, cả trang web, tài khoản và thời điểm được tạo. Với mã khôi phục, có bao nhiêu mã đã dùng. Bạn cần chúng để tìm mục, còn y3p cần chúng để điền. Vì vậy, đừng ghi điều gì bí mật vào tên hoặc tài khoản.

## Những gì lớp khóa này không bảo vệ được {#limits}

- **Các tệp cũ.** Các bản sao lưu và tệp đã xuất trước đây, các phiên bản cũ trong nơi lưu trữ và những thiết bị chưa đồng bộ từ đó vẫn có các giá trị bí mật không có lớp khóa này.
- **Những gì ai đó đã thấy từ trước.**
- **Mật khẩu chính dễ đoán.** Người có kho đang mở của bạn có thể đoán mật khẩu không giới hạn số lần. Lớp khóa chỉ mạnh bằng [mật khẩu này](../security.md#master-password).
- **Mật khẩu cũ hoặc bộ khôi phục thường nằm trong tay người khác.** Cùng với một tệp của kho từ thời đó, nó mở được cả những mục này, kể cả các mục sau này. Chỉ [một kho mới](./backup.md#someone-may-have-it) mới giúp được.
- **Người dùng được sinh trắc học hoặc khóa truy cập của bạn.** Trên nhiều máy tính, chỉ cần mã PIN của thiết bị là đủ.
- **Các thay đổi.** Người vào được kho đang mở của bạn không đọc được các giá trị bí mật này, nhưng có thể thay thế hoặc xóa chúng. Họ cũng có thể đổi tên hoặc trang web. Vì vậy, hãy xem kỹ y3p đang hỏi gì.
- **Phần mềm độc hại.** Nó đọc được những gì bạn gõ, và các giá trị bí mật khi bạn mở mục.
- **Một mục quay trở lại.** Nếu một thiết bị khóa một mục và thiết bị khác xóa hẳn mục đó, một thiết bị thứ ba chưa biết cả hai việc này có thể đưa mục trở lại mà không có lớp khóa.

Nếu bạn mất cả mật khẩu chính lẫn bộ khôi phục, cũng không ai mở được những mục này.
