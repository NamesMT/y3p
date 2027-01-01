# Khóa truy cập cho trang web

Với khóa truy cập, bạn đăng nhập vào trang web mà không cần mật khẩu. Tiện ích có thể tạo khóa truy cập, giữ chúng trong kho của bạn và đăng nhập bằng chúng.

Trang này nói về khóa truy cập cho trang web. Khóa truy cập dùng để [mở khóa chính y3p](./start.md#passkey) là một khóa khác: thiết bị hoặc trình duyệt của bạn giữ nó, không phải kho.

## Trước khi bắt đầu {#before}

Trang web có thể yêu cầu khóa truy cập bất cứ lúc nào. y3p nhận biết việc đó theo một trong hai cách:

| | Việc bạn làm | Nơi hoạt động |
|---|---|---|
| **Một cú nhấp** | Mở y3p trên trang, trước khi nhấn nút khóa truy cập của trang web | Chrome: trong thẻ này, chừng nào bạn còn ở cùng trang web. Firefox: chỉ cho đến khi trang được tải lại |
| **Tự động** | Chọn **Cho phép luôn truy cập các trang web** khi thiết lập hoặc sau đó trong **Cài đặt → Điền vào trang web** | Trên mọi trang web. Hãy tải lại những trang đang mở |

Ban đầu, quyền luôn truy cập các trang web đang tắt. Khi bạn bật, trình duyệt sẽ hỏi quyền truy cập vào mọi trang web. y3p dùng quyền đó cho các yêu cầu khóa truy cập, kiểm tra tên miền và các thông báo về khóa truy cập của bạn. Nhờ đó, [nút thao tác nhanh](./fill.md#quick-button) cũng tự động hiện ra nếu đang được bật. [Những gì y3p đọc](../privacy.md#websites-screen-and-camera) được ghi trong chính sách quyền riêng tư (tiếng Anh).

Nếu bạn tắt đi, y3p trả lại quyền này. Nếu bạn [đồng bộ](./sync.md) qua máy chủ hoặc S3, trình duyệt có thể hỏi lại về địa chỉ của nơi đó. Hãy cho phép, nếu không việc đồng bộ sẽ tạm dừng.

## Tạo khóa truy cập {#create}

1. Đăng nhập vào trang web và tìm mục khóa truy cập trong phần cài đặt tài khoản, thường ở mục “Bảo mật”.
2. Trên trang đó, mở y3p từ thanh công cụ và mở khóa kho của bạn. Nếu quyền luôn truy cập đang bật và kho của bạn đang mở, bạn có thể bỏ qua bước này.
3. Trên trang web, chọn thêm khóa truy cập.
4. Một cửa sổ nhỏ của y3p sẽ hỏi **Tạo khóa truy cập?** Hãy xem kỹ trang web và tài khoản, chọn một kho nếu bạn có nhiều kho, rồi nhấn **Tạo khóa truy cập**.

Khóa truy cập là một mục riêng, nằm trong **Mật khẩu**. Nếu bạn cũng có mật khẩu cho tài khoản này, mỗi mục sẽ hiện mục kia ở phần **Cùng tài khoản**.

**Hãy giữ một cách đăng nhập khác,** ít nhất cho đến khi bạn đã đăng nhập được một lần bằng khóa truy cập. Và hãy [xuất bản sao lưu mới](./backup.md#export): các bản cũ không có khóa truy cập này.

## Đăng nhập {#sign-in}

1. Nếu chưa bật quyền luôn truy cập các trang web, trước tiên hãy nhấn nút y3p trên thanh công cụ.
2. Nhấn nút khóa truy cập trên trang web.
3. Cửa sổ của y3p mở ra. Hãy xem kỹ trang web, chọn tài khoản nếu có nhiều, rồi nhấn **Đăng nhập**.

- **Kho của bạn đang mở?** Chỉ cần nhấn **Đăng nhập**, kể cả khi trang web bắt buộc xác minh danh tính. y3p báo cho trang web rằng bạn đã được xác minh, vì bạn đã mở khóa kho. Vì vậy, khi kho đang mở, bất kỳ ai dùng máy tính của bạn đều có thể đăng nhập vào đó. Hãy thêm [lớp khóa bổ sung](#extra-lock) cho khóa truy cập nếu bạn muốn y3p hỏi mỗi lần.
- **y3p đang khóa?** Cửa sổ sẽ yêu cầu bạn mở khóa, nếu một trong các kho của bạn có khóa truy cập. Nếu không, trình duyệt sẽ xử lý.
- **Bạn muốn dùng khóa truy cập khác,** chẳng hạn khóa trên điện thoại hoặc trên khóa bảo mật? Nhấn **Dùng trình duyệt hoặc khóa bảo mật**.
- **Một số trang web yêu cầu ngay khi trang đang tải,** để gợi ý khóa truy cập trong ô đăng nhập. Nếu y3p đang mở khóa và có khóa phù hợp, một con số sẽ hiện trên nút của y3p: hãy mở y3p và nhấn **Đăng nhập bằng khóa truy cập**. Nếu chưa bật quyền luôn truy cập các trang web, hãy mở y3p một lần trên trang này, sau đó mở lại và nhấn **Tải lại trang**. Trong Firefox, bạn phải bật cài đặt này.

::: warning y3p không bao giờ hỏi mật khẩu chính bên trong một trang web
y3p chỉ hỏi trong cửa sổ riêng, cửa sổ bật lên và trang đầy đủ của chính nó. Nếu một trang web hiện ô trông giống y3p, đừng nhập gì vào đó.
:::

## Với lớp khóa bổ sung {#extra-lock}

Khóa truy cập cũng có thể có [lớp khóa bổ sung](./extra-lock.md). Khi đó y3p sẽ hỏi mỗi lần bạn đăng nhập bằng khóa đó. Trong Chrome, nếu bạn đã thiết lập [sinh trắc học hoặc khóa truy cập để mở khóa y3p](./start.md#passkey), nút **Đăng nhập** sẽ bắt đầu ngay bước xác minh đó. Hãy hủy bước này nếu bạn muốn dùng mật khẩu chính hoặc bộ khôi phục thông thường. Trong Firefox, hãy dùng một trong hai cách này.

**Hãy kiểm tra cả mật khẩu lẫn khóa truy cập.** Nếu nằm chung trong một mục đã nhập, một lớp khóa sẽ bảo vệ cả hai. Nếu là hai mục riêng, hãy khóa từng mục. y3p gợi ý các mục tương ứng khi tài khoản và trang web trùng khớp, nhưng có thể bỏ sót nếu phần đăng nhập dùng một địa chỉ khác.

## Trên các thiết bị khác {#devices}

[Đồng bộ](./sync.md) đưa khóa truy cập đến các thiết bị khác của bạn, như mọi thứ trong kho. Bạn có thể đăng nhập bằng chúng ở bất cứ đâu có tiện ích. [Ứng dụng web](./web.md) hiện chúng nhưng không dùng chúng để đăng nhập vào trang web được, nên trên điện thoại thì chưa dùng được.

## Xóa khóa truy cập {#remove}

**Nếu đây là cách đăng nhập duy nhất, trước tiên hãy thêm cách khác trên trang web.**

1. Xóa khóa truy cập trên trang web, trong phần cài đặt tài khoản.
2. Chuyển mục của khóa đó trong y3p vào thùng rác.

Chỉ chuyển vào thùng rác thì chưa đủ: trang web vẫn chấp nhận khóa này, và người có bản sao cũ của kho có thể dùng nó.

## Một khóa truy cập cho nhiều tên miền {#related-origins}

Một công ty có thể cho phép bạn dùng khóa truy cập của `example.com` trên `https://shop.example.org`. Khi bật quyền luôn truy cập các trang web, y3p sẽ kiểm tra danh sách công khai tại `https://example.com/.well-known/webauthn` trước khi đề nghị tạo hoặc dùng khóa truy cập đó. Danh sách phải có đúng địa chỉ của trang yêu cầu, kể cả cổng đặc biệt nếu có.

Hãy kiểm tra cả hai tên trong cửa sổ y3p trước khi đồng ý. Nếu bạn không nhận ra tên nào, hãy hủy.

Tính năng này chỉ hoạt động trên trang HTTPS cấp cao nhất. Trong Firefox, bạn cũng cần cấp các quyền dữ liệu dành cho đồng bộ. Nếu việc kiểm tra thất bại hoặc mất quá lâu, trình duyệt sẽ xử lý yêu cầu.

## Khi trang web báo có thay đổi {#signals}

Một số trang web báo cho trình duyệt khi họ ngừng chấp nhận một khóa truy cập hoặc đổi tên của tài khoản. Trên những trình duyệt hỗ trợ thông báo này, hãy mở y3p trên cùng trang web đó trong vòng 15 phút và mở khóa kho tương ứng. Nhấn **Xem lại** để xem mục hoặc **Đóng** để bỏ qua thông báo. Bản thân thông báo không bao giờ tự đổi tên hay xóa thứ gì.

Hãy kiểm tra tài khoản trên trang web trước khi xóa khóa truy cập. Đảm bảo bạn còn cách đăng nhập khác.

## Những gì không dùng được {#limits}

- **Yêu cầu bắt đầu trước khi bạn mở y3p.** Hãy đóng cửa sổ khóa truy cập của trình duyệt, mở y3p một lần, rồi nhấn lại nút trên trang web.
- **Địa chỉ khác của cùng trang web.** Nếu chưa bật quyền luôn truy cập các trang web, khi chuyển từ `example.com` sang `login.example.com` bạn phải nhấn y3p thêm một lần.
- **Ô đăng nhập của trang web khác nằm bên trong một trang.** Chỉ dùng được trong Chrome, chỉ khi bật quyền luôn truy cập các trang web, và chỉ để đăng nhập.
- **Trình quản lý mật khẩu thứ hai.** Trên một trang chỉ có một trình trả lời được. Nếu y3p báo **Tiện ích khác đang xử lý khóa truy cập ở đây**, hãy tắt khóa truy cập ở tiện ích đó.
- **Trang web đòi một thiết bị nhất định.** Một số ngân hàng và công ty từ chối khóa truy cập có thể sao chép, và khóa trong y3p thuộc loại này.
- **Ứng dụng ngoài trình duyệt,** và những trang mà tiện ích không được phép chạy, như Chrome Web Store.
- **Khóa truy cập từ nơi khác.** y3p có thể nhập chúng từ [Bitwarden](./import.md#bitwarden) và từ [tệp JSON của y3p](./import.md#json). Với mọi khóa khác, hãy tạo khóa mới trên trang web.

Nếu y3p không làm được việc gì, y3p để trình duyệt xử lý yêu cầu. Khi đó bạn có thể dùng khóa truy cập lưu ở đó, trên điện thoại hoặc trên khóa bảo mật.

## Trang web biết được gì {#websites-learn}

- **Khi bạn tạo hoặc dùng khóa truy cập,** trang web nhận được khóa công khai hoặc chữ ký, và mã tài khoản do chính trang web chọn. Trang web không bao giờ nhận được khóa riêng tư. Một số ít trang web còn yêu cầu một giá trị bí mật tạo từ khóa truy cập, để mã hóa thứ gì đó.
- **Trang web có thể biết bạn dùng y3p.** Mỗi khóa truy cập đều cho biết nó do y3p tạo ra. Trang web nơi y3p đang hoạt động có thể nhận ra điều đó ngay cả khi không có khóa truy cập.
