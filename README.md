[简体中文](README.zh-CN.md) | **English**

# tinyTD

> A tiny, tidy todo.txt desktop app · Rust + Tauri 2 + vanilla JS (no frontend framework) · Windows / macOS / Linux

A minimal task notepad for fast-paced AI workflows: open it, type, press Enter. No reminders or scheduling, just quick capture, quick cleanup and easy review.

<table>
  <tr>
    <td width="33%"><img src="docs/screenshots/en-list.png" alt="Task list"></td>
    <td width="33%"><img src="docs/screenshots/en-archive.png" alt="Archive"></td>
    <td width="33%"><img src="docs/screenshots/en-done-dark.png" alt="Done list (dark)"></td>
  </tr>
  <tr>
    <td>The task in progress is pinned with a live timer, paused time accumulates, filter by <code>+project</code> in one click</td>
    <td>Archive: summaries, findings and decisions that aren't to-dos, mostly written by agents over MCP</td>
    <td>The done list records the actual time spent; dark mode included</td>
  </tr>
  <tr>
    <td colspan="3"><img src="docs/screenshots/en-wide.png" alt="Wide layout: tasks on the left, notes on the right"><br>Wide layout: tasks on the left, the note on the right with an outline, task boxes you can tick, code blocks, tables and file cards</td>
  </tr>
  <tr>
    <td colspan="3"><img src="docs/screenshots/en-note-window.png" alt="Note window" width="60%"><br>Note window: put it next to your IDE; pause dividers, code blocks and files live here too</td>
  </tr>
</table>

> Screenshots use test data.

## Who it's for

- ✅ **Good fit**: jotting down what to do while you work on one main computer, clearing it when done, looking back now and then. Tasks are short-lived, usually for today or this week.
- ✅ **Good fit**: people who like plain text and want their data fully in their own hands, editable with any editor or script.
- ❌ **Not a fit**: you need a mobile app, live sync across computers used at the same time, or team collaboration and task assignment.
- ❌ **Not a fit**: long-term planning with reminders, due dates or scheduling.

tinyTD has no built-in sync, no account and no cloud service (just an optional local MCP server that is off by default, see [MCP: let AI agents manage tasks](#mcp-let-ai-agents-manage-tasks)). If you really want to switch between several computers, read [Multiple computers](#multiple-computers) first.

## Download

Grab the installer for your platform from the [Releases](https://github.com/metellica/tinyTD/releases) page: Windows `.exe`, macOS `.dmg`, Linux `.deb` / `.AppImage`.

> The installers are not code-signed: Windows shows a SmartScreen prompt (click "More info → Run anyway"), and on macOS right-click the app and choose "Open" the first time.

## Features

| Action | How |
| --- | --- |
| Add a task | Type in the top input box, press `Enter` |
| Projects | Optional: put `+project` anywhere in the text (e.g. `Book hotel +JapanTrip`). Once any task has one, a filter bar (All / +Work / +JapanTrip …) appears under the input box; the selected filter is remembered. While filtering, new tasks without a `+project` are added to the current one. Click a task's `+project` to filter by it. When there are too many projects for one row, the bar fades at the edges and a ▾ button at the end opens an "All projects" list you can search. `+1`, `+5%`, `C++` and the like are not projects |
| Archive | The "Archive" tab holds things already worked out that aren't to-dos: summaries, findings, decisions and their reasons. Agents mostly write and search them over MCP (see below); you can also browse them newest first, rename, edit and delete them, or type a title in the input box, press `Enter` and write one yourself. The archive filters by `+project` too and shows the related tasks; the record count in a task's small text opens the latest one |
| Start / pause | Click the circle at the start of the row: ○ to do → ◉ in progress (highlighted, pinned to the top, live timer) → ⏸ paused (time accumulates) → click again to resume |
| Complete | `Shift` + click the circle; the task moves to "Done" with the actual time spent. Hold `Shift` while hovering the circle to preview ✓ |
| Edit / notes | Click a task (anywhere except the circle and row buttons) to open its notes, styled like the note window; the window size never changes. In a narrow window the note covers the list: click `← Tasks` at the top, press `Esc` or click `✕` to go back. In a wide window the note shows on the right of the list. Edit the big title at the top directly (`Enter` jumps to the notes, the modified time is recorded). A note with content is first shown as fully rendered Markdown (nested lists, `- [ ]` task boxes you can tick right there, tables, quotes); double-click, press `E` or click ✎ to edit, `Esc` to go back to reading. Editing is rich text, paste or drop screenshots and files, auto-saved; `Tab` / `Shift+Tab` indent list items, and what the editor can't represent (such as tables) is edited as source and saved back unchanged. In a wide window `↑` / `↓` switch tasks; the "Outline" on the right lists headings and dividers (click to jump), "Latest section only" and the note's files; drag the divider to resize, double-click to reset. Tasks with notes show a faint `≡` mark; in a narrow window the note's first line shows under the title and hovering `≡` previews the note |
| Narrow / wide | Click `◫` at the top right (or `Ctrl+\`) to switch the window between narrow (just the list) and wide (tasks on the left, notes on the right); widening grows the window toward the inside of the screen (to the left when it sits at the right edge). Each width remembers its own window size, and dragging the window wider or narrower switches the layout too; the last one is restored on launch. When the note is open in its own window, the notes on the right are read-only so the two never overwrite each other |
| Files in notes | Drop md, log, pdf or any other file into a note, paste a copied file, or click 📎 (at the bottom of the note and in the note window) to pick one: a **copy** is stored in the data directory (later changes to or deletion of the original don't matter) and shows up at the cursor as an inline file card, right next to the text around it. Click a card to open it: text, Markdown and code are previewed in-app, other files open with the system app; `Shift`+click shows it in its folder; executables and scripts are only shown in their folder, never opened. Backspace removes a card as a whole; files no longer referenced are cleaned up when the note is closed. Up to 50 MB per file |
| Long notes / code / screenshots | Click `⧉` at the bottom of the note to open it in its own window: resize it freely, put it next to your IDE; the size is remembered. One window per note, and pause dividers go there too. Type ` ``` ` (optionally with a language, e.g. ` ```js `) at the start of a line, then space or `Enter`, for a code block: no wrapping, `Enter` keeps indentation, `Tab` indents, `Ctrl+Enter` leaves it; multi-line code pasted from VS Code and similar editors becomes a code block automatically. Hover a code block to "Copy"; click an image to view it in-app: wheel to zoom, drag to pan, `←` / `→` to switch, double-click toggles fit / actual size, `Esc` closes |
| Pause / resume notes | Pausing shows a "Where did you stop?" line right under the task; press `Enter` and it goes to the top of the note under a `⏸ time` divider (press `Esc` or click elsewhere to skip, nothing is kept; if the note is open, the divider goes straight into it). Resuming a task with notes opens them so you can pick up the context (can be turned off in Settings) |
| Delete | Click `✕` at the end of the row, then click again to confirm |
| Reorder | Drag the `⠿` handle; drop on empty space to move to the end |
| Restore | Click `↩` in the Done list |
| Move to archive | Click the archive icon at the end of a to-do or done task: its id, title, note and files move to the Archive as they are, so links keep working; the timer, time spent and completion time are dropped |
| Clear done | "Clear" at the top right (asks for confirmation); while filtering by a project, only that project's completed tasks are cleared |
| Show / hide | Global hotkey (default `Ctrl+K`, configurable in Settings) or a click on the tray icon; launching the app again just brings up the running window (single instance) |
| Settings | ⚙ at the top right: global hotkey, close-button behavior (minimize to taskbar / hide to tray / quit; default is minimize), jot on pause / open notes on resume, light / dark / follow system, 中文 / English, font and font size, MCP server |
| AI agents | Optional: turn on the MCP server in Settings (off by default) and agents such as Claude Code, Codex or Copilot can create, read, update and delete tasks and notes, keep an archive of summaries, findings and decisions, and upload or read files in notes; the window refreshes live. Notes an agent changed that you haven't looked at yet get an accented `≡` with a dot (remembered for the current run only). Click a `tinytd://task/<ID>` link in an agent's reply to open that task. See [MCP: let AI agents manage tasks](#mcp-let-ai-agents-manage-tasks) |
| Quit | Depends on the close-button setting; right-click the tray icon → "Quit" always works |

- 🕒 **Timestamps**: every task records its created time and last-modified time, plus a completed time when done, shown in small text under the task.
- 🌗 **Light / dark**: follows the system theme by default, or pick one in Settings.
- 📄 **Plain-text storage**: your data is two todo.txt-style text files; notes are plain Markdown, with their images and files in a folder next to them. Edit them in Notepad, keep history in git, or search them with grep; backing up or moving is just copying the folder.

## Data format

Files live in the app data directory (use the "Data files" button at the bottom right to open it; hover to see the full path):

- Windows: `%APPDATA%\com.tinytd.app`
- macOS: `~/Library/Application Support/com.tinytd.app`
- Linux: `~/.config/com.tinytd.app`

It contains:

- `todo.txt`: active tasks, **line order is task order**
- `done.txt`: completed tasks (appended in completion order)
- `records.txt`: the archive: summaries, findings and decisions that are not to-dos (appended in creation order; the content of each is a note)
- `settings.json`: UI settings (maintained by the settings panel)
- `mcp.json`: MCP server settings including the API key (only after the MCP server has been turned on)
- `notes/<id>.md`: notes of tasks and records in Markdown (the line carries `note:<id>`); copies of the images and files in a note live in `notes/<id>/`. Deleting a task or record, or clearing Done, removes its notes too

> For a portable setup, or to keep the data somewhere else (a cloud drive folder, a git repo), set the `TINYTD_DATA_DIR` environment variable to point the data directory at any folder, for example:
> `$env:TINYTD_DATA_DIR = 'D:\sync\tinytd'`
>
> Before using it across computers, read [Multiple computers](#multiple-computers).

```text
todo.txt:
2026-11-25T16:09 Reply to the client's email id:3f9a1c
2026-11-25T16:12 Fix login page bug id:b72e04 mod:2026-11-25T18:02
2026-11-25T16:20 Refactor login module id:5c1d88 doing:2026-11-27T10:30 spent:45
2026-11-25T16:30 Tidy up meeting notes id:e0a6f2 spent:20
2026-11-25T16:40 Hook up payment callback id:91b3d7 spent:130 note:mi2x8k0a
2026-11-26T09:10 Book hotel +JapanTrip id:4d02ab

done.txt:
x 2026-11-25T20:15 2026-11-25T16:09 Write weekly report id:a8c5e9 spent:75 mod:2026-11-25T17:40

records.txt:
2026-11-28T11:05 Root cause of duplicate refunds +Payments id:7b2e0d note:mj0c3x1q task:91b3d7

notes/mi2x8k0a.md:
### ⏸ 2026-11-27 18:40
Waiting on Zhang for the /refund API doc, branch **feat/pay-cb**
Spec so far: [Refund API v2.md](mi2x8k0a/refund-api-v2.md)
![](mi2x8k0a/20261127-184012.png)
```

- Each line starts with the created time (`YYYY-MM-DDTHH:MM`, local time; classic date-only `YYYY-MM-DD` todo.txt lines are also accepted)
- `id:` is the task ID: a 6-character hex code generated on creation, unique across to-do and done, and unchanged by edits, reordering, completing or restoring. Hover a task to see `#3f9a1c` at the end of its small text; click it to copy `tinytd:3f9a1c` (Shift+click to include the title), then tell your agent "complete tinytd:3f9a1c". The `tinytd` part is what tells the agent to use tinyTD's tools. Lines you add by hand get one the next time the list is read
- `mod:` marks the last-modified time (only present after the text was actually changed)
- `doing:` means in progress and records when the current session started; `spent:` is the minutes accumulated before it. `doing:` present = in progress; only `spent:` = paused
- On completion the running session is added to `spent:`, so the time shown in Done excludes paused time; restoring a task clears both
- `note:` links the task to its notes file. Notes are Markdown and are shown fully rendered (headings, nested lists, `- [ ]` task boxes, tables, quotes, horizontal rules, bold, italic, strikethrough, code, links, images); the editor edits most of it directly, edits tables and the like as source, and keeps everything else as is; other formatting is dropped when pasting from web pages and the like. Files in a note are plain relative links `[original name](<id>/<file>)`, and where the link sits is where the file card appears. On disk the file name keeps only letters and digits (e.g. `Refund API v2.md` is stored as `refund-api-v2.md`); the original name is kept in the link text, and the links also work in VS Code and similar editors. In a note, `### ⏸ time` is a pause divider, `### 🤖 time` starts a section an agent added with `append_note`, and `### ⇄ My version time` holds your version kept after a conflict
- Completed lines start with `x <completed time>`, following the todo.txt convention
- `+project` is the todo.txt project marker: a whitespace-separated word starting with `+` followed by a letter (CJK included). It stays in the text; the list shows it in small text under the title
- Record lines are written like task lines (created time, title, `+tags`, `id:`, `note:`, `mod:`), plus a trailing `task:` with the ids of related tasks (comma-separated). Records and tasks share one id space, so ids never clash; a record stays when its related task is deleted
- One gotcha: avoid ending a task's text with something shaped exactly like `mod:<timestamp>`, `doing:<timestamp>`, `spent:<number>`, `note:<id>` or `id:<id>`, since it would be parsed as a marker

### Multiple computers

tinyTD is designed for use on one computer and has no built-in sync. Putting the data directory in a cloud drive or a git repo lets you carry the data between computers, but the app itself is not aware of syncing, so keep in mind:

- **Run tinyTD on only one computer at a time.** Before switching, quit it on the first computer (right-click the tray icon → "Quit") and wait for the cloud drive to finish syncing or for your git push.
- While running, the app **does not pick up external changes** (synced from the cloud drive, or made in Notepad); restart it to see them. Acting on a stale list may change the wrong task.
- If two computers change the files at the same time, the cloud drive may create conflict copies or simply overwrite; tinyTD will not merge them for you.
- With a cloud drive, set the data folder to "Always keep on this device". If the files are on-demand placeholders or locked by the sync client, reads may fail and, in the worst case, data can be lost.
- With git, todo.txt has one task per line, so line-based merges work well and you keep history; images and files in `notes/` will make the repo grow over time.

## MCP: let AI agents manage tasks

tinyTD has an optional built-in [MCP](https://modelcontextprotocol.io) server, so agents such as Claude Code, Codex, GitHub Copilot, Cursor or Claude.ai can create, read, update and delete tasks and notes. **It is off by default**; turn it on under Settings → MCP server.

- **URL**: `http://<listen address>:<port>/mcp`, by default `http://127.0.0.1:7711/mcp` (Streamable HTTP, POST only, no SSE stream)
- **Auth**: an API key, generated the first time you turn the server on. Clients send `Authorization: Bearer <key>` (or `X-API-Key: <key>`). You can copy or regenerate it in Settings; regenerating revokes the old key immediately
- **IP allowlist**: one IP or range (e.g. `192.168.1.0/24`) per line; requests from any other address are rejected with 403. By default only this computer (`127.0.0.1`, `::1`) is allowed. The check uses the TCP peer address and ignores `X-Forwarded-For`
- **Tools**: `list_tasks`, `add_task`, `update_task`, `set_task_status` (start / pause), `complete_task`, `restore_task`, `delete_task`, `archive_task` (move a to-do or completed task to the archive, keeping its id and note), `move_task`, `read_note` (includes the note's file list and version), `write_note` (rewrites the whole note; with the `base_version` from `read_note` it refuses to write if the note changed in the meantime), `append_note` (adds a section at the end, by default after a `🤖 time` divider, never overwriting your edits), `attach_file` (upload a file to a note as text or base64, max 20 MB; by default a link is appended to the note), `read_note_file` (read a file in a note: text comes back as text, images as images), `archive_record` (create a record: title, Markdown content, related tasks, tags), `list_records` (search records, newest first, by words that must all appear in the title or content, related task, tag or start date; returns the summary and the best-matching line). Tasks are referred to by their stable short `id` (e.g. `3f9a1c`); forms like `tinytd:3f9a1c`, `#3f9a1c` and `tinytd://task/3f9a1c` are accepted as is
- **Archive**: session summaries, investigation findings, decisions and their reasons, hand-offs: things already worked out are not to-dos, so agents save them with `archive_record`, and later sessions find them again with `list_records`. Record ids work like task ids: `read_note`, `write_note`, `append_note`, `attach_file` and `read_note_file` accept them to read and edit the content and files. The server tells agents to open the content with a one-sentence takeaway (used as the summary) and to search and extend an existing record on the same topic instead of creating a duplicate. Agents cannot delete records. In the app, the Archive tab lists them newest first (records an agent wrote or changed that you haven't opened are highlighted, as is the tab count); you can rename, edit and delete them, or create one from the input box; the record count in a task's small text opens the latest one. Link a record as `tinytd://record/<ID>`
- The window refreshes as soon as an agent changes something (it waits while you are dragging or confirming a delete). If an agent rewrites the note you have open, the new content is loaded unless you have unsaved edits; in that case nothing is overwritten and a bar above the note offers "Compare", "Use theirs", "Use mine" and "Keep both" (the agent's version first, yours after a `⇄ My version` divider). Closing the note or its window without choosing keeps both
- Files in a note are kept by their links in the text: when an agent rewrites a note with `write_note` it must keep the `![](<id>/<file>)` and `[name](<id>/<file>)` links as they are, or those files are cleaned up (the server's instructions to agents say so)
- The server only runs while tinyTD is running. Its settings, including the API key, live in `mcp.json` in the data directory; **exclude it if the data directory is in git or a cloud drive**

Client config example (while the server is running, click `{}` in Settings to copy it):

```json
{
  "mcpServers": {
    "tinytd": {
      "type": "http",
      "url": "http://127.0.0.1:7711/mcp",
      "headers": { "Authorization": "Bearer <your API key>" }
    }
  }
}
```

Codex (`~/.codex/config.toml`):

```toml
[mcp_servers.tinytd]
url = "http://127.0.0.1:7711/mcp"
bearer_token_env_var = "TINYTD_MCP_KEY"   # put the API key in this environment variable
```

**Remote access**: set the listen address to `0.0.0.0` (or the IP of one network adapter) and add the other side's IP or range to the allowlist. Your OS firewall may ask for permission the first time. The server speaks plain HTTP, so across the internet go through a VPN such as Tailscale or WireGuard, or an HTTPS tunnel such as Cloudflare Tunnel, rather than forwarding a port on your router. Cloud agents such as Claude.ai can only reach public HTTPS URLs, so they need a tunnel; requests forwarded by a local tunnel client come from `127.0.0.1`, which the allowlist cannot tell apart, so the API key is your only protection there. ChatGPT connectors only support OAuth and cannot connect yet.

## Build from source

Requirements: Rust stable, plus the WebView prerequisites for your platform:

- **Windows**: MSVC toolchain + WebView2 runtime (usually preinstalled on Win10/11)
- **macOS**: Xcode Command Line Tools
- **Linux**: `libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev` (Debian/Ubuntu package names)

```powershell
cd src-tauri
cargo build --release
# Output: src-tauri/target/release/tinytd (tinytd.exe on Windows)
```

During development run `cargo test` (unit tests for todo.txt parsing, settings and the MCP server). After installing tauri-cli, `cargo tauri build` produces installers: NSIS on Windows, app / dmg on macOS, deb / AppImage on Linux (see `src-tauri/tauri.*.conf.json`).

- `.github/workflows/ci.yml`: tests and builds on all three platforms for every push
- `.github/workflows/release.yml`: pushing a `v*` tag (e.g. `git tag v0.1.1 && git push origin v0.1.1`) builds the installers and publishes them to Releases; bump the version in `tauri.conf.json` and `Cargo.toml` first
- Building the macOS dmg locally needs `icons/icon.icns`; generate it with `cargo tauri icon src-tauri/icons/icon.png` (CI does this automatically)
- Global hotkeys may not work under Linux Wayland

```text
tinyTD/
├─ src/                    Frontend (no framework, embedded in the binary)
│  ├─ index.html           Main window
│  ├─ note.html            Standalone note window (note.js)
│  ├─ style.css
│  ├─ i18n.js              Chinese / English UI strings
│  ├─ md.js                Markdown rendering for reading, and Markdown ⇄ note editor HTML
│  ├─ editor.js            Note editor and reading view shared by both windows (paste, images, files, code blocks, image viewer, file preview, conflicts)
│  ├─ note.js
│  └─ app.js
├─ src-tauri/
│  ├─ tauri.conf.json      Tauri 2 config (window / assets / icons)
│  ├─ tauri.{windows,macos,linux}.conf.json   Per-platform bundle targets
│  ├─ capabilities/        Permission declarations
│  ├─ icons/               App icons
│  └─ src/
│     ├─ lib.rs            todo.txt parsing + invoke commands + unit tests
│     ├─ mcp.rs            optional MCP server (HTTP, API key, IP allowlist, tools)
│     └─ main.rs           Entry point
├─ .github/workflows/      CI and release
├─ docs/screenshots/       README screenshots
├─ scripts/make_icons.py   Generates icons with Pillow
└─ README.md / README.zh-CN.md
```

## Troubleshooting

### The exe crashes on launch (`Failed to setup app: Access is denied. (os error 5)`)

**Cause**: some enterprise antivirus products (observed with Athena EPP, with Windows Defender disabled) block **unsigned exes** from creating folders or writing files under `%LOCALAPPDATA%` / `%APPDATA%` / `%TEMP%`. On first launch Tauri 2 must create the WebView2 data folder `%LOCALAPPDATA%\com.tinytd.app`; when that is blocked, the app panics and exits.

**Why other locally built exes seem fine**: they are not whitelisted, they just never hit the trigger:
- Older Tauri apps already created their data folders on first launch and skip creation afterwards; their web data is written by the **Microsoft-signed** `msedgewebview2.exe`, which is not blocked.
- CLI tools that don't write to AppData are unaffected.
- Signed or reputation-whitelisted programs (such as PowerShell) are unaffected.

Observed on the same machine: an unsigned exe can write to `D:\` but every write to AppData fails with `Access denied`.

**Fixes** (pick one):

1. **Recommended**: add `tinytd.exe` to the trust list / whitelist of your antivirus.
2. Pre-create the folders once (PowerShell):

   ```powershell
   New-Item -ItemType Directory "$env:LOCALAPPDATA\com.tinytd.app"  # WebView2 data
   New-Item -ItemType Directory "$env:APPDATA\com.tinytd.app"       # app data
   ```

   Launching and saving data work normally afterwards.
3. To keep the data directory out of AppData entirely (portable / in a cloud drive folder), redirect it with the environment variable, but the WebView2 folder from option 2 still has to be pre-created:

   ```powershell
   $env:TINYTD_DATA_DIR = 'D:\sync\tinytd'
   ```

## Design choices

- **Not included**: reminders / notifications, priorities, due dates, or a project manager (no project settings, colors or nesting). In fast-paced work you need a place to jot something down in two seconds, not yet another planner.
- **No sync**: no account, no cloud server, no mobile app. It's a work notepad for one computer and the data is local text files; to move between computers, use a cloud drive or git, see [Multiple computers](#multiple-computers).
- **Included**: instant input, drag-to-reorder, edit timestamps, a reviewable and restorable done list, optional todo.txt `+project` markers to separate work / life / a trip without adding a step to input, and plain text you can move anywhere.

License: MIT
