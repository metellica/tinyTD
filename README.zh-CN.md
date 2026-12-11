**简体中文** | [English](README.md)

# tinyTD

> 小而美的 todo.txt 桌面待办 · Rust + Tauri 2 + 原生 JS（无前端框架）· Windows / macOS / Linux

为快节奏的 AI 工作流设计的极简任务速记本：打开即输入，回车即记录。不搞复杂的时间提醒，只为「快记、快清、可回看」。

<table>
  <tr>
    <td width="33%"><img src="docs/screenshots/zh-list.png" alt="任务列表"></td>
    <td width="33%"><img src="docs/screenshots/zh-archive.png" alt="归档"></td>
    <td width="33%"><img src="docs/screenshots/zh-done-dark.png" alt="已完成列表（深色）"></td>
  </tr>
  <tr>
    <td>进行中的任务置顶计时，暂停累计用时，<code>+项目</code> 一键筛选</td>
    <td>归档：不属于待办的总结、结论和决策，主要由 agent 通过 MCP 写入</td>
    <td>已完成列表记录实际用时；支持深色模式</td>
  </tr>
  <tr>
    <td colspan="3"><img src="docs/screenshots/zh-wide.png" alt="宽窗口：左边任务，右边笔记"><br>宽窗口：左边是任务，右边是笔记，带大纲、可勾选的任务框、代码块、表格和文件卡片</td>
  </tr>
  <tr>
    <td colspan="3"><img src="docs/screenshots/zh-note-window.png" alt="独立笔记窗口" width="60%"><br>独立笔记窗口：可以摆在 IDE 旁边对照；暂停分隔、代码块和文件同样在这里</td>
  </tr>
</table>

> 截图使用的是测试数据。

## 适用场景

- ✅ **适合**：在一台主力电脑上边工作边随手记下要做的事，做完就清，偶尔回看。任务存在时间短，通常是当天或本周的事。
- ✅ **适合**：喜欢纯文本、希望数据完全在自己手里，可以用任何编辑器或脚本处理数据的人。
- ❌ **不适合**：需要手机端、需要多台电脑同时使用并实时同步、需要团队协作或分派任务。
- ❌ **不适合**：需要提醒、截止日期、日程安排的长期计划管理。

tinyTD 不内置同步，也没有账号和云端服务（只有一个可选、默认关闭的本机 MCP 服务，见「[MCP：让 AI agent 管理任务](#mcp让-ai-agent-管理任务)」）。如果确实要在几台电脑之间轮流使用，请先看「[多台电脑使用](#多台电脑使用)」。

## 下载

到 [Releases](https://github.com/metellica/tinyTD/releases) 页面下载对应平台的安装包：Windows `.exe`、macOS `.dmg`、Linux `.deb` / `.AppImage`。

> 安装包未做代码签名：Windows 会弹出 SmartScreen 提示（点「更多信息 → 仍要运行」），macOS 首次打开需右键选择「打开」。

## 功能一览

| 操作 | 方式 |
| --- | --- |
| 记任务 | 顶部输入框，`Enter` 添加 |
| 分项目 | 可选：在任务文字里任意位置写 `+项目`（如 `订酒店 +日本旅行`）。有项目后，输入框下方出现筛选条（全部 / +工作 / +日本旅行 …），选中的筛选会被记住；筛选时新加的任务没写 `+项目` 就自动归到当前项目；点任务下方的 `+项目` 也可直接筛选。项目多到一行放不下时，筛选条两端渐隐，末尾出现 ▾ 按钮，点开是「全部项目」列表，可搜索项目名。`+1`、`+5%`、`C++` 这类不算项目 |
| 归档 | 顶部「归档」页签：总结、结论、决策及其原因这类「已经想清楚、不是待办」的内容。主要由 agent 通过 MCP 写入和检索（见下文）；你也可以在这里按最新在前浏览、改名、编辑和删除，或在输入框里输入标题、回车后自己写一条。归档同样可按 `+项目` 筛选，会显示关联的任务；任务小字里的归档数点开就是最新一条 |
| 开始 / 暂停 | 单击行首圆圈：○ 待办 → ◉ 进行中（高亮置顶、实时计时）→ ⏸ 已暂停（累计用时）→ 再单击继续 |
| 完成 | `Shift` + 单击圆圈，任务移入「已完成」并显示实际用时；按住 `Shift` 悬停圆圈会预览 ✓ |
| 编辑 / 笔记 | 单击任务（圆圈和行尾按钮以外的位置），打开它的笔记，样式与独立笔记窗口一致，窗口大小不变：窄窗口时笔记盖住列表，点顶部「← 任务列表」、按 `Esc` 或点 `✕` 回到列表；宽窗口时笔记显示在列表右边。顶部大标题可直接修改（`Enter` 跳到笔记，自动记录修改时间）。有内容的笔记先按完整 Markdown 显示（多级列表、`- [ ]` 任务框可直接勾选、表格、引用都能看），双击、按 `E` 或点 ✎ 进入编辑，`Esc` 回到阅读。编辑是富文本，可直接粘贴 / 拖入截图和文件，自动保存；列表里 `Tab` / `Shift+Tab` 缩进，编辑器表示不了的内容（如表格）按原文编辑，存回时一字不改。宽窗口时 `↑` / `↓` 换任务；右侧「大纲」列出标题和分隔（点击跳转）、「只看最新一段」和笔记里的附件；中间的分隔条可拖动，双击恢复。写过笔记的任务右侧有一个淡灰 `≡` 标记，窄窗口时下方小字显示笔记第一句，悬停 `≡` 可预览笔记开头 |
| 窄 / 宽窗口 | 点右上角 `◫`（或 `Ctrl+\`）在窄窗口（只有列表）和宽窗口（左边列表，右边笔记）之间切换；加宽时往屏幕内侧扩（贴着屏幕右边就向左扩）。两种宽度各自记住窗口大小，直接拖宽、拖窄窗口也会跟着切换布局，下次启动沿用上次的。笔记已在独立窗口打开时这里只读，免得两处同时编辑 |
| 笔记里的文件 | 把 md、日志、pdf 等文件拖进笔记、复制后粘贴，或点 📎（笔记底部、独立窗口上都有）选择文件：文件会**复制一份**存进数据目录（之后原文件改了、删了都不影响），在光标处显示为一个行内文件卡片，跟前后文字放在一起。单击卡片打开：文本、Markdown、代码在应用内预览，其他交给系统程序；`Shift`+单击在文件夹中显示；exe、脚本这类可能被直接执行的文件只在文件夹中显示，不会打开。退格可整块删除卡片；正文里不再引用的文件在关掉笔记时清理。单个文件上限 50 MB |
| 长笔记 / 代码 / 截图 | 笔记底部点 `⧉` 在独立窗口打开笔记：可自由调整大小、与 IDE 并排，下次沿用上次的尺寸；每篇笔记一个窗口，暂停时分隔也记在那里。行首输入 ` ``` `（可带语言，如 ` ```js `）再按空格或回车变成代码块：不自动换行、回车沿用缩进、`Tab` 缩进、`Ctrl+Enter` 跳出；从 VS Code 等编辑器粘贴的多行代码自动成为代码块。鼠标移到代码块上可「复制」；单击图片在应用内查看大图：滚轮缩放、拖动、`←` / `→` 切换、双击在适应窗口与原始大小间切换、`Esc` 关闭 |
| 暂停 / 继续 | 暂停时任务下方出现一行「停在哪了？」，回车后带着「⏸ 时间」记到笔记最前面（不想写按 `Esc` 或点别处，不留痕迹；笔记正开着就直接在笔记里插入分隔）；继续有笔记的任务时打开它的笔记，接上当时的上下文（可在设置中关闭） |
| 删除 | 行尾 `✕`，再点一次确认 |
| 调整顺序 | 拖动行首 `⠿` 把手，拖到列表空白处即放末尾 |
| 恢复 | 已完成列表里点 `↩` |
| 移到归档 | 待办或已完成的任务行尾点归档图标：ID、标题、笔记和文件原样移进「归档」，链接照样能用；计时、用时和完成时间不保留 |
| 清空已完成 | 右上角「清空」（二次确认）；筛选某个项目时只清空该项目的已完成任务 |
| 唤起 / 收起 | 全局热键（默认 `Ctrl+K`，可在设置中修改），或单击托盘图标；重复启动程序也会唤起已运行的窗口（单实例） |
| 设置 | 右上角 ⚙：全局热键、关闭按钮行为（最小化到任务栏 / 隐藏到托盘 / 直接退出，默认最小化到任务栏）、暂停时记一句 / 继续时打开笔记、浅色/深色/跟随系统、中文/English、字体与字号、MCP 服务 |
| 交给 AI agent | 可选：在设置里开启 MCP 服务（默认关闭），Claude Code、Codex、Copilot 等 agent 就能增删改查任务和笔记，把总结、结论、决策存进归档并检索，还能往笔记里上传文件、读取笔记里的文件，界面实时刷新；agent 改过、你还没看的笔记，`≡` 标记会变成强调色并带一个圆点（只在本次运行内记着）。agent 回复里的 `tinytd://task/<ID>` 链接点一下就打开对应任务。见「[MCP：让 AI agent 管理任务](#mcp让-ai-agent-管理任务)」 |
| 退出 | 取决于「关闭按钮行为」设置；右键托盘图标 →「退出」随时可真正退出 |

- 🕒 **时间留痕**：每条任务记录「创建时间」与「最后修改时间」，完成时记录「完成时间」，都以小字显示在任务下方。
- 🌗 **明暗自适应**：默认跟随系统深浅色模式，也可在设置中手动指定。
- 📄 **纯文本存储**：数据就是两个 todo.txt 风格的文本文件，笔记是普通的 Markdown，引用的图片和文件就放在旁边的文件夹里，可以用记事本直接改、用 git 管理历史、用 grep 检索，备份或迁移只需复制整个文件夹。

## 数据格式

文件保存在应用数据目录（界面右下角「数据文件」按钮可一键打开；悬停可看到完整路径）：

- Windows：`%APPDATA%\com.tinytd.app`
- macOS：`~/Library/Application Support/com.tinytd.app`
- Linux：`~/.config/com.tinytd.app`

目录里有：

- `todo.txt` —— 进行中任务，**行序即任务顺序**
- `done.txt` —— 已完成任务（按完成先后追加）
- `records.txt` —— 归档：总结、结论、决策等不属于待办的沉淀（按创建先后追加，正文是一篇笔记）
- `settings.json` —— 界面设置（设置面板自动维护）
- `mcp.json` —— MCP 服务设置，含 API Key（开启过 MCP 服务后才有）
- `notes/<编号>.md` —— 任务和归档的笔记（Markdown，行上带 `note:<编号>`），笔记里的图片和文件复制一份存放在 `notes/<编号>/`；删除任务、归档或清空已完成时一并删除

> 需要便携，或想把数据放到其他位置（如网盘、git 仓库）时，设置环境变量 `TINYTD_DATA_DIR` 即可把数据目录指到任意文件夹，例如：
> `$env:TINYTD_DATA_DIR = 'D:\sync\tinytd'`
>
> 在多台电脑之间使用前，请先看「[多台电脑使用](#多台电脑使用)」。

```text
todo.txt:
2026-11-25T16:09 给客户回邮件 id:3f9a1c
2026-11-25T16:12 修复登录页显示 bug id:b72e04 mod:2026-11-25T18:02
2026-11-25T16:20 重构登录模块 id:5c1d88 doing:2026-11-27T10:30 spent:45
2026-11-25T16:30 整理周会纪要 id:e0a6f2 spent:20
2026-11-25T16:40 对接支付回调 id:91b3d7 spent:130 note:mi2x8k0a
2026-11-26T09:10 订酒店 +日本旅行 id:4d02ab

done.txt:
x 2026-11-25T20:15 2026-11-25T16:09 写周报 id:a8c5e9 spent:75 mod:2026-11-25T17:40

records.txt:
2026-11-28T11:05 支付回调重复退款的根因 +支付 id:7b2e0d note:mj0c3x1q task:91b3d7

notes/mi2x8k0a.md:
### ⏸ 2026-11-27 18:40
等张三给 /refund 接口文档，分支 **feat/pay-cb**
目前的约定见 [退款 API v2.md](mi2x8k0a/api-v2.md)
![](mi2x8k0a/20261127-184012.png)
```

- 每行开头是创建时间（`YYYY-MM-DDTHH:MM`，本地时间；也兼容纯日期 `YYYY-MM-DD` 的老式 todo.txt 行）
- `id:` 是任务 ID：6 位十六进制短码，创建时自动生成，在待办与已完成中唯一，改文字、排序、完成、恢复都不变。界面上悬停任务即可在小字末尾看到 `#3f9a1c`，单击复制为 `tinytd:3f9a1c`（Shift+单击连标题一起复制），发给 agent 说「完成 tinytd:3f9a1c」即可，带上 `tinytd` 字样 agent 才知道要用 tinyTD 的工具。手工添加的行会在下次读取时自动补上
- `mod:` 标记最后修改时间（只在内容真正改过之后出现）
- `doing:` 表示进行中，记录本段开始时间；`spent:` 是之前累计投入的分钟数。有 `doing:` 为进行中，只有 `spent:` 为已暂停
- 完成时把进行中的这一段计入 `spent:`，「已完成」显示的用时不含暂停时间；恢复为待办时两者都清除
- `note:` 关联任务笔记；笔记是 Markdown，按完整 Markdown 显示（标题、多级列表、`- [ ]` 任务框、表格、引用、分隔线、粗体、斜体、删除线、代码、链接、图片）；编辑器里能直接编辑其中的大部分，表格等按原文编辑，其他内容原样保留；从网页等处粘贴时其他格式会被去掉。笔记里的文件写成普通的相对链接 `[原文件名](<编号>/<文件名>)`，链接所在的位置就是文件卡片在笔记里的位置。磁盘上的文件名只保留字母数字（如 `退款 API v2.md` 存为 `api-v2.md`），原文件名记在链接文字里，在 VS Code 等编辑器里点链接同样能打开。笔记里的「### ⏸ 时间」是暂停分隔，「### 🤖 时间」是 agent 用 `append_note` 追加的段落，「### ⇄ 我的版本 时间」是冲突时保留下来的你的版本
- 完成行以 `x <完成时间>` 开头，符合 todo.txt 的完成约定
- `+项目` 即 todo.txt 的项目标记：空白分隔、以 `+` 开头且紧跟字母或汉字的词；它就留在任务文字里，列表中改为在标题下方以小字显示
- 归档行与待办行写法相同（创建时间、标题、`+标签`、`id:`、`note:`、`mod:`），行尾的 `task:` 是关联的任务 ID（多个用逗号分隔）。归档与任务共用一套 ID，不会重复；关联的任务删除后归档仍保留
- 唯一注意：任务文本结尾请避免恰好是 `mod:时间`、`doing:时间`、`spent:数字`、`note:编号` 或 `id:编号` 形式的字样（会被当作标记解析掉）

### 多台电脑使用

tinyTD 按「一台电脑使用」设计，不内置同步。把数据目录放进网盘或 git 仓库，可以在电脑之间搬运数据，但应用本身不感知同步，请注意：

- **同一时间只在一台电脑上运行 tinyTD**。换电脑前，先在原电脑上退出（托盘图标右键 →「退出」），并等网盘同步完成或 git 推送完成。
- 应用运行期间**不会自动读取外部修改**（网盘同步下来的变化、用记事本做的改动），需要重启应用才能看到。界面显示的还是旧内容时继续操作，可能会改到别的任务上。
- 两台电脑同时改动时，网盘可能生成冲突副本或直接覆盖，tinyTD 不会帮你合并。
- 使用网盘时，请把数据文件夹设为「始终保留在此设备上」。如果文件只是按需下载的占位文件或被网盘锁住，应用可能读取失败，严重时会丢失数据。
- 使用 git 时，todo.txt 一行一个任务，按行合并比较友好，还能保留历史；但 `notes/` 里的图片和文件会让仓库逐渐变大。

## MCP：让 AI agent 管理任务

tinyTD 内置一个可选的 [MCP](https://modelcontextprotocol.io) 服务，Claude Code、Codex、GitHub Copilot、Cursor、Claude.ai 等 agent 可以通过它增删改查任务和笔记。**默认关闭**，在「设置 → MCP 服务」中开启。

- **地址**：`http://<监听地址>:<端口>/mcp`，默认 `http://127.0.0.1:7711/mcp`（Streamable HTTP，只响应 POST，不提供 SSE 推送）
- **认证**：API Key，第一次开启时自动生成。客户端在请求头里带 `Authorization: Bearer <key>`（也可以用 `X-API-Key: <key>`）。设置里可以复制，也可以重新生成（旧 Key 立即失效）
- **IP 白名单**：每行一个 IP 或网段（如 `192.168.1.0/24`），名单以外的请求一律拒绝（返回 403）；默认只允许本机 `127.0.0.1`、`::1`。按 TCP 连接的来源地址判断，不看 `X-Forwarded-For`
- **工具**：`list_tasks`、`add_task`、`update_task`、`set_task_status`（开始 / 暂停）、`complete_task`、`restore_task`、`delete_task`、`archive_task`（把待办或已完成任务移到归档，ID 和笔记不变）、`move_task`、`read_note`（附带笔记里的文件列表和版本号）、`write_note`（整篇改写；带上 `read_note` 拿到的 `base_version`，笔记在此之后被改过就拒绝写入）、`append_note`（在末尾追加一段，默认先加一行「🤖 时间」分隔，不会覆盖你的修改）、`attach_file`（上传文件到笔记，文本或 base64，上限 20 MB，默认在笔记末尾加上链接）、`read_note_file`（读取笔记里的文件：文本返回内容，图片返回图像）、`archive_record`（新建归档：标题、Markdown 正文、关联任务、标签）、`list_records`（检索归档，新的在前：按关键词（标题和正文里都要出现）、关联任务、标签、起始日期筛选，返回摘要和命中的那一行）。任务用稳定的短 `id` 指代（如 `3f9a1c`）；`tinytd:3f9a1c`、`#3f9a1c`、`tinytd://task/3f9a1c` 等写法都能直接用
- **归档**：会话总结、调查结论、决策和理由、交接说明这类「已经得出的东西」不是待办，agent 用 `archive_record` 存进归档，以后的会话用 `list_records` 找回来接着用。归档的 ID 与任务通用：`read_note`、`write_note`、`append_note`、`attach_file`、`read_note_file` 都可以直接传归档 ID 读写正文和文件；服务给 agent 的说明里要求正文第一句写结论（作为摘要）、同一主题先搜再续写而不是重复新建。agent 不能删除归档。界面上「归档」页签按时间倒序列出（agent 新写或改过、还没看的，页签数字和条目会高亮），可以改标题、编辑正文、删除，也可以在输入框里手动新建；任务小字里的归档条数点一下打开最新一条。链接写作 `tinytd://record/<ID>`
- agent 改动后界面立即刷新（正在拖动或确认删除时会等操作结束再刷新）。正在看的笔记被 agent 改写时：没有未保存的编辑就直接载入新内容；有的话不会互相覆盖，笔记上方出现提示条：「查看差异」「用对方的」「用我的」「都保留」（agent 的版本在前，你的接在「⇄ 我的版本」分隔后面）。没处理就关掉笔记或关窗时，按「都保留」处理
- 笔记里的文件靠正文中的链接保留：agent 用 `write_note` 改写笔记时要原样保留 `![](<编号>/<文件>)` 和 `[名称](<编号>/<文件>)` 链接，否则对应的文件会被清理（服务给 agent 的说明里已写明这一点）
- 服务只在 tinyTD 运行时可用。配置（含 API Key）保存在数据目录的 `mcp.json`，**数据目录放进 git 或网盘时请把它排除**

客户端配置示例（服务运行时，在设置里点 `{}` 可直接复制）：

```json
{
  "mcpServers": {
    "tinytd": {
      "type": "http",
      "url": "http://127.0.0.1:7711/mcp",
      "headers": { "Authorization": "Bearer <你的 API Key>" }
    }
  }
}
```

Codex（`~/.codex/config.toml`）：

```toml
[mcp_servers.tinytd]
url = "http://127.0.0.1:7711/mcp"
bearer_token_env_var = "TINYTD_MCP_KEY"   # 在这个环境变量里放 API Key
```

**远程访问**：把监听地址改为 `0.0.0.0`（或某块网卡的 IP），再把对方的 IP / 网段加入白名单。首次监听非本机地址时，系统防火墙可能会弹出提示。服务本身是明文 HTTP，跨公网时请走 Tailscale、WireGuard 等 VPN，或 Cloudflare Tunnel 这类带 HTTPS 的隧道，不要直接在路由器上做端口映射。Claude.ai 等云端 agent 只能访问公网 HTTPS 地址，需要用隧道暴露；隧道程序从本机转发过来的请求来源是 `127.0.0.1`，这时白名单拦不住，安全全靠 API Key。ChatGPT 的连接器只支持 OAuth，暂时无法接入。

## 从源码构建

依赖：Rust stable，以及各平台的 WebView 运行环境：

- **Windows**：MSVC 工具链 + WebView2 运行时（Win10/11 一般自带）
- **macOS**：Xcode Command Line Tools
- **Linux**：`libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`（Debian/Ubuntu 包名）

```powershell
cd src-tauri
cargo build --release
# 产物：src-tauri/target/release/tinytd（Windows 为 tinytd.exe）
```

日常开发：`cargo test`（todo.txt 解析、设置逻辑与 MCP 服务的单元测试）。安装 tauri-cli 后运行 `cargo tauri build` 可生成安装包：Windows 为 NSIS，macOS 为 app / dmg，Linux 为 deb / AppImage（见 `src-tauri/tauri.*.conf.json`）。

- `.github/workflows/ci.yml`：每次推送在三个平台上跑测试与构建
- `.github/workflows/release.yml`：推送 `v*` tag（如 `git tag v0.1.1 && git push origin v0.1.1`）自动打包并发布到 Releases；发版前先同步修改 `tauri.conf.json` 与 `Cargo.toml` 的版本号
- 本地打 macOS dmg 需要 `icons/icon.icns`，可用 `cargo tauri icon src-tauri/icons/icon.png` 生成（CI 里已自动处理）
- Linux Wayland 下全局热键可能不可用

```text
tinyTD/
├─ src/                    前端（无框架，随二进制内嵌）
│  ├─ index.html           主窗口
│  ├─ note.html            独立笔记窗口（note.js）
│  ├─ style.css
│  ├─ i18n.js              中 / 英界面文案
│  ├─ md.js                笔记：Markdown 阅读渲染，以及 Markdown ⇄ 编辑器 HTML
│  ├─ editor.js            两个窗口共用的笔记编辑器与阅读视图（粘贴、图片、文件、代码块、看图、文件预览、冲突处理）
│  ├─ note.js
│  └─ app.js
├─ src-tauri/
│  ├─ tauri.conf.json      Tauri 2 配置（窗口/资源/图标）
│  ├─ tauri.{windows,macos,linux}.conf.json   各平台安装包类型
│  ├─ capabilities/        权限声明
│  ├─ icons/               应用图标
│  └─ src/
│     ├─ lib.rs            todo.txt 解析 + invoke 命令 + 单元测试
│     ├─ mcp.rs            可选的 MCP 服务（HTTP、API Key、IP 白名单、工具）
│     └─ main.rs           入口
├─ .github/workflows/      CI 与发布
├─ docs/screenshots/       README 截图
├─ scripts/make_icons.py   用 Pillow 生成图标
└─ README.md / README.zh-CN.md
```

## 常见问题

### 双击 exe 闪退（`Failed to setup app: Access is denied. (os error 5)`）

**原因**：本机企业杀软（Athena EPP，Windows Defender 已被禁用）会拦截**未签名 exe** 在 `%LOCALAPPDATA%` / `%APPDATA%` / `%TEMP%` 下新建目录或写文件。Tauri 2 首次启动必须创建 WebView2 数据目录 `%LOCALAPPDATA%\com.tinytd.app`，这一步被拦截后应用直接 panic 退出。

**为什么其他本地编译的 exe 没这个问题**：不是它们被放行，而是没踩到触发条件——
- 旧 Tauri 应用（如 ShuttleOne 等）的数据目录早在首启时就已建好，之后每次启动都跳过创建，且网页数据实际由**微软签名**的 `msedgewebview2.exe` 写入，不受影响；
- 不写 AppData 的 CLI 工具自然无感；
- 已签名/在信誉白名单里的程序（如 PowerShell）也不受影响。

实测对照：同一台机器上，未签名 exe 写 `D:\` 正常，写 AppData 全部 `Access denied`。

**解决**（任选其一）：

1. **推荐**：把 `tinytd.exe` 加入 Athena EPP 的信任/白名单；
2. 预建一次目录（PowerShell）：

   ```powershell
   New-Item -ItemType Directory "$env:LOCALAPPDATA\com.tinytd.app"  # WebView2 数据
   New-Item -ItemType Directory "$env:APPDATA\com.tinytd.app"       # 应用数据
   ```

   之后启动与数据写入均正常；
3. 数据目录想彻底避开 AppData（便携 / 放到网盘）时，用环境变量重定向，但 WebView2 数据目录仍需按上一条预建：

   ```powershell
   $env:TINYTD_DATA_DIR = 'D:\sync\tinytd'
   ```

## 设计取舍

- **不做**：提醒/通知、优先级、截止日期，也不做「项目管理」（没有项目设置、颜色、嵌套）——在快节奏工作里，你需要的是一个「2 秒记完一件事」的地方，而不是又一个日程管理软件。
- **不做同步**：没有账号、云端服务器和手机端。它是一台电脑上的工作速记本，数据就是本地文本文件；需要跨电脑时交给网盘或 git，见「[多台电脑使用](#多台电脑使用)」。
- **做了**：一键快速输入、拖拽排序、修改留痕、完成列表可回看/可恢复、可选的 todo.txt `+项目` 标记（区分工作 / 生活 / 某次旅行，记任务时不多一步）、纯文本随时可迁移。

License: MIT
