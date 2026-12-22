# DESIGN.md

Tài liệu này rút từ các repo trong `.design-refs/`. Đây là ghi chú áp dụng, không chép code hay hình. Khi xung đột, `PROMPT_CIEL.md` thắng.

## Đã đọc

| Repo | Lấy gì | Áp dụng cho Ciel |
|---|---|---|
| anthropics/skills `frontend-design` | Chọn một hướng thẩm mỹ rõ, chữ là nội dung, trạng thái trống và lỗi phải chỉ việc cần làm | Ba mẫu khác bố cục, không chỉ khác màu. Không lời chào. |
| pbakaus/impeccable | Soát craft: tương phản, trạng thái, không card lồng card, không glass trang trí | Một khối Làm gì giờ, các mục còn lại là danh sách. |
| Leonxlnx/taste-skill | Tránh giao diện kiểu AI, một ý chính trong 3 giây | Làm gì giờ là điểm nhấn duy nhất. |
| nextlevelbuilder/ui-ux-pro-max-skill | Tương phản 4.5:1, không emoji làm icon, focus rõ | Bảng màu trong prompt, kiểm tra cả bản sáng. |
| vercel-labs/agent-skills `web-design-guidelines` | Nút thật, `aria-label`, `tabular-nums`, reduced motion | Mockup dùng button, số tabular. |
| emilkowalski/skill | Không animate việc mở bằng phím tắt hàng trăm lần một ngày | Hiện widget gần như tức thì. Tick bài mới có chuyển động ngắn. |
| jakubkrehel/make-interfaces-feel-better | Giữ chỗ khi số đổi, thử empty/error, focus không mất | Thanh quota và hạn không nhảy layout. |
| ibelick/ui-skills | Repo này là registry. Luật component nằm ở playbook công khai: tabular nums, không glow CTA, một accent | Quota dùng thanh hoặc vòng, không glow. |
| raphaelsalaja/userinterface-wiki | Motion dưới 250ms theo prompt (wiki cho tối đa 300ms), bàn phím tức thì | Animation mở dưới 250ms, tắt khi reduced motion. |
| jakubkrehel/oklch-skill | Dải màu cùng hue bằng OKLCH, giữ H và C ổn định, chỉnh L để đạt tương phản, không để trôi hue > 10 độ | Sắc độ thêm mới (hover, pressed, focus, viền phụ) sinh từ biến gốc theo OKLCH, giữ nguyên dải lapis-cyan-aqua. |
| meodai/skill.color-expert | Cấu trúc token 2-3 tầng (gốc, ngữ nghĩa, component), màu theo vai trò, kiểm tra tương phản WCAG/APCA | Khai báo một chỗ bằng CSS custom properties. Hồng san hô chỉ dùng làm tín hiệu ngoại lệ cho việc gấp và quota sắp hết. |
| ArnavPuri/designskills `color-palette` | Quy tắc sáng tối theo thang L (dark không đảo ngược máy móc, giảm chroma nhẹ trên nền tối), tương phản AA 4.5:1 cho chữ thường và 3:1 cho UI | Hai bộ biến tối/sáng riêng theo mẫu D. Mọi cặp chữ/nền đều kiểm tra lại độ tương phản. |
| yetone/native-feel-skill | Ẩn cửa sổ đến khi WebView vẽ xong để tránh nháy trắng, `user-select: none` trên chrome, không `cursor: pointer` trên dòng danh sách, `overscroll-behavior: contain`, cắt view trực tiếp không fade chậm, nhấn nút có trạng thái `:active`, tôn trọng `prefers-reduced-motion` | Cửa sổ Tauri khởi tạo ẩn rồi hiện sau frame đầu; tắt bôi đen nhãn chrome; bỏ thanh cuộn Windows bằng `::-webkit-scrollbar` theo luật riêng của Ciel. |
| bergside/awesome-design-skills `fantasy` | Giữ thứ bậc rõ, trạng thái tương tác đầy đủ (default, hover, focus-visible, active, disabled, loading, error), ưu tiên khả năng đọc trước trang trí | Mọi nút và trạng thái trống/lỗi/đang tải theo đúng nhịp 8pt/4pt và hệ token xanh của mẫu D. |
| ckorhonen/claude-skills `evangelion-design` | Ngôn ngữ hình học sắc (góc cắt vát, thang chia vạch, thanh lặp đều), màu nóng rất hạn chế cho cảnh báo, luôn kèm nhãn/hình chứ không chỉ dựa vào màu | Giữ nút cắt góc và thanh quota 16 đoạn nghiêng của mẫu D; cảnh báo luôn kèm chữ (giờ nữa, sắp hết) và không dùng glow khắp nơi hay chữ Nhật trang trí. |
| omer-metin/skills-for-antigravity `game-ui-design` | Mỗi pixel đều có lý do, đọc trong tích tắc, điều hướng bàn phím rõ ràng, animation chỉ dẫn chú ý | Cố định đầu/nút/quota, chỉ cuộn danh sách khi cần; không trang trí làm chậm tốc độ đọc. |

## Bỏ qua

Các skill bảo chạy script, cài hook, plugin, `npx`, hay MCP. Không chạy. Không cài gì từ các repo này.

Taste-skill bảo gọi `style.mjs`, `look.mjs`. Impeccable bảo gọi `impeccable context`. UI UX Pro Max bảo gọi `search.py`. Designskills `color-palette` bảo gọi `palette.py`, `contrast.py`. Tất cả bỏ qua vì prompt Ciel cấm chạy script từ các repo tham khảo.

Ngoài ra bỏ qua các phần trái với luật đã chốt của Ciel: không đổi sang font fantasy hay màu vàng/đỏ/xanh lá của skill `fantasy`, không dùng nền đen tuyền hay neon cam của `evangelion-design`, không dùng Electron/WPF thay Tauri như `native-feel-skill` gợi ý, không dùng `scrollbar-width`/`scrollbar-color` để giữ thanh cuộn tự vẽ trên WebView2.

## Hướng đã chốt: mẫu D, trời lapis

Ciel là bảng trạng thái nhỏ trên desktop. Nhìn 3 giây là thấy: việc cần làm, hạn, việc dở, quota.

Chuẩn là `mockups/d-ciel.html`:

- Phần đầu là bầu trời lapis chuyển aquamarine, mảng phẳng biên rõ, có tinh thể lapis và sao.
- Số giờ còn lại là chữ to nhất. Nút chính cắt góc.
- Hạn sắp tới có ô ngày. Quota là thanh chia đoạn nghiêng, hiện phần còn lại.
- Một tông xanh. Hồng san hô chỉ cho hạn gấp và quota sắp hết.
- Thanh cuộn mảnh cùng tông, không dùng thanh mặc định của Windows.

## Chữ

Số lớn dùng Bahnschrift, chữ dùng Segoe UI Variable. Cả hai có sẵn trên Windows 11, không tải font lúc chạy.

Nhãn tiếng Việt, ngắn: Mở đồ làm, Sau đó, Đang dở, Quota còn lại.

## Trạng thái

Pha 1 chưa bắt đầu.
