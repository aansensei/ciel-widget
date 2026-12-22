# Pha 0: probe nguồn dữ liệu

Ngày chạy: 22/12/2026. Script nằm trong `probes/`. Kết quả thật nằm trong `probes/out/` và không commit.

## Kết quả

| Nguồn | Kết quả |
|---|---|
| Canvas ICS | Lấy được feed thật. Parse bằng `node-ical` 0.27.7. |
| Claude | Status line chạy trong Claude Code terminal. Phiên trên máy này không gửi `rate_limits`. |
| Codex | Lấy được `account/rateLimits/read` thật qua `codex app-server`. |
| Antigravity | Lấy được `agy usage --json` thật sau khi cài CLI. |

## ICS: phân biệt assignment với sự kiện thường

Mở feed Canvas thật, không đoán.

- Assignment: `UID` dạng `event-assignment-{id}`. URL kết thúc bằng `#assignment_{id}`.
- Sự kiện thường: `UID` dạng `event-calendar-event-{id}`. URL kết thúc bằng `#calendar_event_{id}`.
- Feed này không có loại UID nào khác.
- `SUMMARY` của cả hai loại đều có thể kết thúc bằng `[mã lớp]`. Không dùng SUMMARY để phân loại.
- Assignment có hai dạng hạn: `DTSTART;VALUE=DATE` (cả ngày) và `DTSTART` UTC. Sự kiện thường trong feed này đều là UTC có `DTEND`.
- Feed này không có `RRULE`, không có `TZID`. Vẫn phải xử lý lặp và múi giờ vì chuẩn ICS cho phép.
- Canvas ghi trùng tham số: `DTSTART;VALUE=DATE;VALUE=DATE`.
- `X-ALT-DESC` là HTML. Chỉ render text.
- Feed không cho biết bài đã nộp hay chưa.

Máy đang ở múi `Eastern Standard Time`. Sự kiện cả ngày phải giữ đúng ngày lịch, không lấy nửa đêm UTC.

## Claude

- Claude Code 2.1.353, status line nhận JSON qua stdin.
- `~/.claude/settings.json` trước đó không có `statusLine`, nên đã gắn `probes/claude-statusline.mjs`.
- Sau phản hồi đầu tiên, JSON có `context_window`, `cost`, `model`, `prompt_cache`, không có `rate_limits`.
- Giao diện phiên ghi `API Usage Billing`. Docs nói `rate_limits` chỉ có với claude.ai Pro, Max, Ultra.
- Kết luận pha 0: chưa lấy được cửa sổ 5 giờ / 7 ngày. Không hiện 0%. Pha 3 sẽ ẩn Claude nếu vẫn không có số.

## Codex

Chạy `codex.exe` từ `%LOCALAPPDATA%\OpenAI\Codex\bin\...` vì CLI không có trên PATH.

Handshake: `initialize`, notification `initialized`, rồi `account/rateLimits/read`.

Response thật có:

- `rateLimits.primary.usedPercent`, `windowDurationMins`, `resetsAt`
- `rateLimits.secondary` cùng các field đó
- `rateLimitsByLimitId.codex` lặp lại cùng bucket
- `planType`, `credits`, `rateLimitResetCredits`

Trên máy này `primary.windowDurationMins` là 300, `secondary.windowDurationMins` là 10080. Đặt tên cửa sổ theo độ dài, không giả định primary luôn là 5 giờ.

`resetsAt` là Unix giây. Không thấy notification `account/rateLimits/updated` trong lúc probe.

## Antigravity

Lúc đầu không có `agy.exe` trên PATH và không có `%LOCALAPPDATA%\agy\bin\agy.exe`. Desktop Antigravity đã cài. Đã cài CLI chính thức, bản 1.6.2, rồi chạy `agy usage --json` trong thư mục tạm trống.

JSON thật:

- `status`: `SUCCESS`
- `command.data.groups[].buckets[]`
- Mỗi bucket: `id`, `name`, `window`, `remaining_fraction`, `reset_time`
- `window` trên máy này: `weekly` và `5h`
- `remaining_fraction` là phần còn lại, từ 0 đến 1
- `reset_time` là ISO UTC
- Nhóm trên máy này: `Gemini Models`

Parser phải đổi `remaining_fraction` thành phần trăm đã dùng. Không chép code từ quota-dahsboard.

## Cách chạy lại

```
npm install
$env:CIEL_CANVAS_ICS_URL = "<link Calendar Feed>"
npm run probe:ics
npm run probe:claude
npm run probe:codex
npm run probe:antigravity
```

Link feed là bí mật. Không đưa vào git, log, hay JSON của app.
