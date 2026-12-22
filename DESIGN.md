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

## Bỏ qua

Các skill bảo chạy script, cài hook, plugin, `npx`, hay MCP. Không chạy. Không cài gì từ các repo này.

Taste-skill bảo gọi `style.mjs`, `look.mjs`. Impeccable bảo gọi `impeccable context`. UI UX Pro Max bảo gọi `search.py`. Tất cả bỏ qua vì prompt Ciel cấm chạy script từ các repo tham khảo.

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
