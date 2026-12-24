# Ciel

A Windows desktop widget for lazy people: your Canvas deadlines, the work you left unfinished, your AI quota, and one **What now?** button that picks a single thing and opens what you need to do it.

<img src="docs/ciel.jpg" alt="The Ciel widget with sample data: a COMP SCI 537 project due in one day, upcoming work, and quota bars" width="360">

## Features

* **Deadlines** from your Canvas Calendar Feed (ICS), refreshed every 30 minutes, with check off.
* **Work in progress**: drop a folder onto the window to track it, see its last commit and uncommitted files, and open it in your editor or terminal.
* **What now?** ranks overdue and near deadlines first, then your most recently edited project, and suggests the AI tool with the most quota left.
* **AI quota** for Codex, Antigravity and Claude Code. Hourly and weekly tabs with reset times.
* **Finished runs.** Shows when Claude Code, Codex or Antigravity finish, fail or wait for you.
* **Quota reset alerts.** A Windows notification when a 5 hour or weekly window of Claude, Codex or Antigravity resets. Ciel has to be running.
* **Four sizes.** Large, medium or small, where you pick which parts are shown, and a tiny square with only the AI quota rings.
* **English and Vietnamese**, switchable in Settings.
* Tray icon, global hotkey, a collapsed bar you resize by dragging its edges or with sliders, always on top, start with Windows, dark and light themes.

The default hotkey is `Ctrl+Alt+Space`. If another app already owns it, Ciel falls back to `Ctrl+Alt+C` and shows the active one on the main screen.

An unpinned widget lives on the desktop, behind your apps, and stays there when you show the desktop. The hotkey or tray icon brings it to the front until you click elsewhere. Turn this off in **Settings > General** to get an ordinary window.

The animated background has its own switch in **Settings > Display**. It only draws on the expanded widget, so collapsing Ciel stops it too.

## Install

You need Windows 10 or 11. Node.js and Rust are not needed.

1. Download `Ciel_0.1.0_x64-setup.exe` from the [Releases page](https://github.com/aansensei/ciel-widget/releases/latest).
2. Run it. The installer is not code signed, so Windows SmartScreen may warn you: choose **More info**, then **Run anyway**, only if you trust where the file came from.
3. Open **Ciel** from the Start menu. It appears as a widget near the top right of the screen.

The installer sets up the WebView2 runtime if your PC does not have it yet.

## First run

Ciel starts in Vietnamese. For English, click the gear, stay on the **Chung** tab and pick **English**.

* **Canvas deadlines:** in Canvas open **Calendar**, click **Calendar Feed** and copy the link. Paste it in **Settings > Calendar > Canvas**. Treat the link like a password.
* **Work in progress:** drag a project folder onto the widget. Commit information needs [Git](https://git-scm.com/download/win).
* **AI quota:** install and sign in to the tools you use (see [Quota sources](#quota-sources)). Tools you do not have stay empty.
* **Run alerts:** in **Settings > AI**, turn on Claude Code or Antigravity. Codex needs no setup.
* **Bring it back:** after hiding it, use the tray icon or the global hotkey.

## Uninstall

First turn off **Start with Windows** and the run alert switches in Settings, so nothing keeps pointing at the removed app. Then quit Ciel and remove it in **Windows Settings > Apps > Installed apps**.

## Quota sources

| Tool | How Ciel reads it | What you need |
|---|---|---|
| Codex | `codex app-server` | Codex installed and signed in |
| Antigravity | `agy usage --json` | The `agy` CLI installed and signed in |
| Claude Code | `claude -p /usage`, no model call | Claude Code signed in with a Pro or Max plan |

If Claude Code is signed in with an API key instead, Ciel can only read the numbers from the status line: set `statusLine.command` in `~/.claude/settings.json` to `ciel.exe --claude-statusline`.

## Finished run alerts

* **Claude Code and Antigravity:** turn them on in Settings. Ciel adds a Stop hook to that tool's own settings file and keeps a copy of the previous file beside it. Turning it off removes only Ciel's entry.
* **Codex:** nothing to set up, Ciel reads its local session files.
* Each run that ends while Ciel is running also raises a Windows notification. The switch is in Settings.
* The folder an agent worked in is added to work in progress, with the first line of its closing message. A next step you typed yourself always wins, and the switch is in Settings.
* The folder path, the outcome, the time and that one line are kept on this PC only. Lines that look like keys or calendar links are skipped.
* ChatGPT on the web has no way to report, so it is not covered.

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
3. Go to **APIs & Services > OAuth consent screen** (or **Google Auth platform**): choose **External**, fill in the app name and email, then press **Publish app** under **Audience**. While the app stays in Testing, Google expires the sign in after 7 days.
4. Go to **Credentials > Create credentials > OAuth client ID**, choose **Desktop app**, and create it.
5. Copy the **Client ID** and **Client secret**, open **Ciel > Settings > Google Calendar**, paste both, click **Save keys**, then click **Connect**.

Ciel uses the system browser with loopback redirect (`http://127.0.0.1:<random port>`), PKCE `S256` and `state` verification. Client ID, Client secret and the refresh token are stored only in Windows Credential Manager (never in JSON, logs or git). Clicking **Disconnect** revokes the token at `https://oauth2.googleapis.com/revoke` and removes it locally.

## Outlook Calendar (optional)

Every step below is also inside the app, under each field in Settings.

**Read only, easiest.** In Outlook on the web open Settings, Calendar, Shared calendars, publish a calendar with "Can view all details", and paste the ICS link into Ciel.

**Two-way.** Register an app in [Microsoft Entra](https://entra.microsoft.com/): pick account types that include personal Microsoft accounts, add the platform **Mobile and desktop applications** with redirect `http://localhost`, and add the delegated Microsoft Graph permission `Calendars.ReadWrite`. Paste the Application (client) ID into Ciel, save, then connect. No client secret is used. Some school tenants block app registration or consent.

## Apple Calendar (read only)

On iPhone open Calendar, Calendars, tap the i next to an iCloud calendar, turn on Public Calendar and share the link. Paste the `webcal://` link into Ciel. Anyone holding that link can read the calendar.

## Security

* Calendar links, OAuth client IDs and refresh tokens are stored in Windows Credential Manager, never in JSON, logs or git.
* Ciel reads no tokens or cookies from Claude, Codex or Antigravity.
* `git` runs with an argument list, not a shell string. Only `https://` links are opened.
* Calendar text is always rendered as plain text.
