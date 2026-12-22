# Probe pha 0

Script thử riêng cho từng nguồn. Kết quả thật nằm trong `probes/out/` và không được commit.

## ICS

Cần link Calendar Feed của Canvas. Link là bí mật.

```
$env:CIEL_CANVAS_ICS_URL = "<link>"
npm run probe:ics
```

Hoặc parse file đã tải:

```
node probes/ics.mjs --file đường\dẫn\feed.ics
```

## Claude

Status line đọc JSON từ stdin và ghi quota ra file của Ciel:

```
node probes/claude-statusline.mjs
```

Xem trạng thái:

```
npm run probe:claude
```

Nếu `~/.claude/settings.json` chưa có `statusLine`, có thể gắn script này. Nếu đã có thì phải hỏi trước, không ghi đè.

Trên máy này, sau phản hồi đầu tiên của Claude Code, JSON status line không có `rate_limits`.

## Codex

```
npm run probe:codex
```

Chạy `codex app-server`, gửi `initialize`, `initialized`, rồi `account/rateLimits/read`. In response thật.

## Antigravity

```
npm run probe:antigravity
```

Tìm `agy.exe` trên PATH rồi `%LOCALAPPDATA%\agy\bin\agy.exe`, chạy `agy usage --json` trong thư mục tạm trống.
