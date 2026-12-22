# Ciel

A Windows desktop widget for lazy people: your Canvas deadlines, the work you left unfinished, your AI quota, and one **What now?** button that picks a single thing and opens what you need to do it.

<img src="docs/ciel.jpg" alt="The Ciel widget: a lapis sky with floating crystals, upcoming work, and quota bars" width="360">

## Features

* **Deadlines** from your Canvas Calendar Feed (ICS), refreshed every 30 minutes, with check off.
* **Work in progress**: drop a folder onto the window to track it, see its last commit and uncommitted files, and open it in your editor or terminal.
* **What now?** ranks overdue and near deadlines first, then your most recently edited project, and suggests the AI tool with the most quota left.
* **AI quota** for Codex, Antigravity and Claude Code.
* **English and Vietnamese**, switchable in Settings.
* Tray icon, global hotkey, collapsed pill mode, always on top, start with Windows, dark and light themes.

The default hotkey is `Ctrl+Alt+Space`. If another app already owns it, Ciel falls back to `Ctrl+Alt+C` and shows the active one on the main screen.

## Quota sources

| Tool | How Ciel reads it | What you need |
|---|---|---|
| Codex | `codex app-server` | Codex installed and signed in |
| Antigravity | `agy usage --json` | The `agy` CLI installed and signed in |
| Claude Code | Status line input | The setting below |

Claude quota only updates while you use Claude Code in a terminal. To connect it, add this to `~/.claude/settings.json`, with your own user name in the path:

```json
{
  "statusLine": {
    "type": "command",
    "command": "\"C:\\Users\\YOU\\AppData\\Local\\Ciel\\ciel.exe\" --claude-statusline"
  }
}
```

## Install

Run `Ciel_0.1.0_x64-setup.exe`. The installer is not code signed, so Windows SmartScreen may warn you: choose **More info**, then **Run anyway**, if you built it yourself or trust where it came from.

The installed app is a native Rust binary using the WebView2 runtime that ships with Windows 11. Node.js is not needed to run it.

## Build from source

You need Node.js, Rust and the Tauri 2 prerequisites.

```powershell
npm install
```

```powershell
npm run tauri build
```

The installer is written to `src-tauri/target/release/bundle/nsis/`.

With the `x86_64-pc-windows-gnu` toolchain, put the WinLibs `bin` folder (a path without spaces, such as `E:\mingw64\bin`) on `PATH` first.

## Status

Early personal project. The build and unit tests pass. Still to be checked by hand: a real Canvas feed link, start with Windows, drag and drop, and uninstall.

## Google Calendar (optional, two-way)

Ciel can show events from your `primary` Google Calendar for the next 60 days alongside Canvas deadlines, and create, edit or delete events from inside the widget. Because this repo is public, no OAuth client credentials are included.

To create your own Desktop OAuth client:

1. Open [Google Cloud Console](https://console.cloud.google.com/) and create or pick a project.
2. Go to **APIs & Services > Library**, search for **Google Calendar API**, and enable it.
3. Go to **APIs & Services > OAuth consent screen** (or **Google Auth platform**): choose **External**, fill in the app name and email, add the scope `https://www.googleapis.com/auth/calendar.events`, and add your own Google account under **Test users**.
4. Go to **Credentials > Create credentials > OAuth client ID**, choose **Desktop app**, and create it.
5. Copy the **Client ID** and **Client secret**, open **Ciel > Settings > Google Calendar**, paste both, click **Save keys**, then click **Connect**.

Ciel uses the system browser with loopback redirect (`http://127.0.0.1:<random port>`), PKCE `S256` and `state` verification. Client ID, Client secret and the refresh token are stored only in Windows Credential Manager (never in JSON, logs or git). Clicking **Disconnect** revokes the token at `https://oauth2.googleapis.com/revoke` and removes it locally.

## Security

* The Canvas feed link is stored in Windows Credential Manager, never in JSON, logs or git.
* Ciel reads no tokens or cookies from Claude, Codex or Antigravity.
* `git` runs with an argument list, not a shell string. Only `https://` links are opened.
* Calendar text is always rendered as plain text.

## More

Design direction is in [DESIGN.md](DESIGN.md) and the data source experiments are in [PHASE0.md](PHASE0.md) (both in Vietnamese).
