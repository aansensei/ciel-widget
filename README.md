# Ciel

Widget desktop cho Windows, dành cho người lười: deadline Canvas, việc đang dở, quota AI và một nút **Làm gì giờ?** chọn đúng một việc rồi mở sẵn đồ để làm.

![Mẫu giao diện D, bản tối và bản sáng](docs/mau-d.png)

*Mẫu giao diện với dữ liệu giả.*

## Trạng thái

| Phần | Trạng thái |
|---|---|
| 0 Thử nguồn dữ liệu (Canvas, Claude, Codex, Antigravity) | Xong, xem [PHASE0.md](PHASE0.md) |
| 0.5 Giao diện | Đã chốt [mẫu D](mockups/d-ciel.html) |
| 1 Khung Tauri 2, tray, phím tắt, nhớ vị trí | Xong |
| 2 Deadline Canvas (ICS + Credential Manager) | Xong |
| 3 Quota 3 nguồn (Codex, Antigravity, Claude CLI) | Xong |
| 4 Việc đang dở (kéo thả thư mục, git, mở nhanh) | Xong |
| 5 Luật Làm gì giờ và gợi ý công cụ AI | Xong |
| 6 Bộ cài NSIS (`Ciel_0.1.0_x64-setup.exe`) | Xong (4.57 MiB) |

## Cài đặt và lưu ý

Bộ cài không ký số nên Windows SmartScreen có thể cảnh báo ("Windows protected your PC"). Bấm **More info** rồi **Run anyway** nếu bạn tự build hoặc tin tưởng nguồn tải.

Người dùng cài bộ `.exe` không cần Node.js. Toàn bộ logic chạy trong binary Rust đi kèm WebView2 của Windows 11.

## Build từ source

```powershell
npm install
npm run build
npm run tauri build
```

File cài nằm ở `src-tauri/target/release/bundle/nsis/Ciel_0.1.0_x64-setup.exe`.

Trên máy dùng toolchain Rust `x86_64-pc-windows-gnu` với WinLibs, hãy đảm bảo thư mục `bin` không chứa dấu cách có mặt trong `PATH` (ví dụ `E:\mingw64\bin`).

## Bảo mật

- Link Calendar Feed của Canvas được lưu trong Windows Credential Manager, không ghi vào JSON, log hay git.
- Không đọc token hay cookie của Claude, Codex hay Antigravity.
- Chạy `git` bằng mảng tham số, không ghép chuỗi shell. Liên kết chỉ mở `https://`.
- Nội dung sự kiện Canvas luôn hiển thị dạng text thuần.

## Tài liệu

| File | Nội dung |
|---|---|
| [PROMPT_CIEL.md](PROMPT_CIEL.md) | Yêu cầu đầy đủ |
| [PROMPT_ANTIGRAVITY.md](PROMPT_ANTIGRAVITY.md) | Bàn giao từ Cursor |
| [DESIGN.md](DESIGN.md) | Hướng thiết kế |
| [HANDOFF.md](HANDOFF.md) | Trạng thái bàn giao |
| [probes/README.md](probes/README.md) | Cách chạy script thử |
