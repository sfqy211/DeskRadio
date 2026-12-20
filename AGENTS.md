# AGENTS.md

## Use these commands
- Shared UI/protocol core: **both ends come from published packages** — the Rust `danmaku-kit` crate from crates.io (exact version) and the React `@danmaku-kit/ui` package from npm. No sibling repo checkout or source build is required; `npm ci` is enough.
  ```bash
  npm ci
  ```
  Pin both versions together when upgrading: `danmaku-kit` in `src-tauri/Cargo.toml` and `@danmaku-kit/ui` in `package.json`. Keeping them in lockstep guarantees the Rust event contract and the React types agree.
- Full desktop dev: `npm run dev`.
- Mock live room dev: `npm run dev:mock` (see Testing).
- Gift-enabled dev: `npm run dev:gift`.
- Frontend-only dev: `npm run dev:renderer`.
- Frontend verification: `npm run typecheck`.
- Rust verification: `cargo check` from `src-tauri/`.
- Build release: `npm run build` (gift build: `npm run build:gift`).
- Release page and docs: the old `website/` page was removed. The release page and documentation live in `LiveLoom-Docs` (`https://sfqy211.github.io/LiveLoom-Docs/deskradio/`); the sibling `LiveLoom-Web` repo is the new LiveLoom Web（万象台）project placeholder. For public documentation changes, run `npm --prefix ../LiveLoom-Docs run build` (Docusaurus).
- After changing `src-tauri/icons/`: `touch src-tauri/build.rs` before rebuilding (cargo fingerprints don't watch icon files, so the embedded icon stays stale), then `ie4uinit.exe -show` to flush the Windows taskbar icon cache.
- Version bump: `.\scripts\bump-version.ps1 <version>`; the script updates `package.json`, `src-tauri/Cargo.toml`, `tauri.conf.json` and the legacy `docs/` landing copy. The deployed docs/release page is `LiveLoom-Docs` and links to GitHub Releases.
- No lite build variant — STT is always compiled in, toggled at runtime via settings. `src/pages/AIPage.tsx` manages MCP (service status/token, 三档权限), the optional built-in OpenAI-compatible interpreter (`ai/internal.rs`, config in `app_metadata` key `aiInternalConfig`, interval 10–600s) and global/per-room AI prompts (`ai_prompts` table, max 4000 chars). No bundled model or provider preset: built-in interpretation only calls the user's configured `/chat/completions` endpoint; external MCP clients remain a first-class path.
- 礼物打赏（发送礼物）由 cargo feature `gift-send` 门控，官方构建默认关闭：命令层 `ensure_enabled()` 硬校验 + 前端按 `gift_send_enabled` 隐藏入口；开发调试用 `npm run dev:gift`。
- There is no configured JS test/lint task in `package.json`; do not claim tests/lint passed unless you actually ran the available checks above.

## Required verification after code changes
- Default expectation: run `npm run typecheck` and `cargo check`.
- If you touched STT code, verify it still compiles.
- Shared core: the crate and the npm package are consumed as published artifacts, so protocol coverage lives in the DanmakuKit repo — run its `cargo test --workspace --locked` and `npm test` there. In this repo, `cargo test --lib` covers the client wiring (event contract, SC dedup, mock end-to-end).
- Window interaction regression: `npm run dev:renderer`, then `./tests/test-video-window.ps1` (needs `agent-browser`); details and coverage are in `tests/README.md`.

## Testing
- `tests/README.md` is the testing handbook — read it before driving any manual or scripted test; put new test scripts in `tests/`.
- `npm run dev:mock` starts the app with the mock virtual live room (env `BILIDANMU_MOCK=1`): local danmaku server on `127.0.0.1:23330` speaking the real bilibili binary protocol, HTTP control plane on `127.0.0.1:23331` (curl-driven scenarios: rates, live/preparing, kick, burst, delay, single-event injection), reserved room id `0` shows a "测试直播间（虚拟）" card in the room list. Without the env var the same binary is fully unaffected.
- `cargo test --lib bili::mock` (in `src-tauri/`) runs the mock end-to-end regression test; it binds ports 23330/23331, so close any running `dev:mock` instance first.
- Mock-room limitations are intentional: no audio/STT (no real stream), sending danmaku/emoticons/gifts and emoticon fetching are skipped (avoid touching real rooms).

## Release flow (CI)
- `.github/workflows/publish-tauri.yml`: pushing to `main` with a change to `src-tauri/tauri.conf.json` publishes a GitHub release tagged `app-v<version>`. The `check` job compares the version against the previous commit and only proceeds when the number actually changed, so `cargo update` or line-ending normalization touching that file no longer starts a build. A pre-existing `app-v<version>` tag still skips publishing. Treat version bumps as the only release trigger. Matrix: Windows x64, Linux x64 (Ubuntu 22.04). macOS was dropped from the release matrix because GitHub's macOS runners repeatedly queued then cancelled; `max-parallel: 1` serializes the two remaining platforms so they do not race to create the same GitHub Release (`Resource not accessible by integration`).
- Release changelog is parsed from conventional commit subjects (`feat:` / `fix:` / `refactor:`); anything else lands in "其他".
- CI gates on `npm run typecheck` and `cargo check` (in `src-tauri/`) before building, and deletes `src-tauri/target/sherpa-onnx-prebuilt` first (rust-cache leaves empty dirs that defeat sherpa-onnx-sys's "download if dir exists" check).
- Public documentation lives in `LiveLoom-Docs` and is deployed by its own Pages workflow. The old `docs/` Docusaurus site is legacy and no longer deployed; `website/` no longer exists.

## Shared core release flow (danmaku-kit)
- Both artifacts are published: the Rust crate `danmaku-kit` comes from **crates.io** and the React package `@danmaku-kit/ui` from **npm**. Neither is linked from a local path, so `npm ci` + `cargo fetch` fully reproduce a build.
- Version pins live in two files and must move together: `danmaku-kit = { version = "=0.2.0", features = ["full"] }` in `src-tauri/Cargo.toml` and `"@danmaku-kit/ui": "0.1.0"` in `package.json`. Use exact versions while the API is unstable.
- Upgrading the shared core: publish in DanmakuKit first, then bump both pins, run `cargo update -p danmaku-kit --precise <crate version>` and `npm install`, then `npm run typecheck` and `cargo check`.
- Publishing a new shared version is done **in the DanmakuKit repo**, not here: `./scripts/publish.sh --version x.y.z` (or `--dry-run` to validate). It updates both package versions, runs all tests, packages, publishes, commits and tags. Requires `cargo login` with a verified crates.io email.
- Mirror caveat: newly published crates may be missing from `mirrors.ustc.edu.cn` for hours. `rsproxy.cn` syncs in minutes; if `cargo` reports `no matching package named danmaku-kit found`, switch the registry source or wait.
- Full details: https://sfqy211.github.io/LiveLoom-Docs/danmaku-kit/release/

## Repo shape
- 产品显示名是 **DeskRadio**，中文名「工位电台」只出现在首页、发布页、文档和关于页等介绍性文案里。GitHub 仓库名和本地目录是 `DeskRadio`；共享核心仓库名和本地目录是 `DanmakuKit`（npm 包 `@danmaku-kit/ui` 与 Rust crate `danmaku-kit`）。`bilidanmu.db`、`BILIDANMU_MOCK`、`bilidanmu-theme` 存储键和 AppData 目录（由 identifier `com.sfqy.bilidanmu` 决定）保留旧标识——改这些会丢用户数据。
- `src/` is the Vite/React frontend. Vite root is `src`, output is `dist`, dev server is fixed to `http://localhost:3000` (`strictPort: true`, so a busy port fails instead of shifting).
- `src-tauri/` is the Tauri/Rust app. `tauri.conf.json` starts the renderer with `beforeDevCommand: npm run dev:renderer` and builds it with `beforeBuildCommand: npm run build:renderer`.
- Path alias `@/*` points to `src/*`.
- 本地参考项目在 `D:\AHEU\code\reference`（bilibili-API-collect 协议文档、live-moyu 悬浮输入框/紧凑窗、JLiverTool 协议解析/SEND_GIFT_V2、BilibiliApis 送礼接口等）；遇到协议或接口问题先查本地参考项目，再联网搜索。
- There is no `website/` directory in this repo. The release page and docs are in `LiveLoom-Docs`; the sibling `LiveLoom-Web` repo is the new LiveLoom Web（万象台）project placeholder.
- `../LiveLoom-Docs/docs/deskradio/` contains the active Docusaurus documentation. The docs site also reserves LiveLoom Web, Recorder and DanmakuKit sections.
- `docs/` is the legacy Docusaurus site, kept for reference only; it is no longer deployed. `docs/design/` holds per-feature design records.

## Routes and navigation
- `src/router.tsx`: `/rooms`, `/rooms/add`, `/accounts`, `/ai`, `/settings`, `/listen`, `/listen/add` (`/listen/search` redirects to it), `/listen/watchlater`, `/listen/fav/:mediaId`, `/listen/video/:bvid`, `/listen/video/:bvid/comments`, plus the standalone window routes `/danmaku/:roomId` (live danmaku) and `/video-danmaku` (video danmaku, loaded by the `video-danmaku` window).
- There is no "看直播 / 听视频" mode switch. Main-window navigation is the sidebar only: 直播 / 账号 / AI / 视频, with 设置 pinned at the bottom (`AppSidebar.tsx` → `WorkspaceSidebar.tsx`). The collapse toggle sits at the bottom of the sidebar, below 设置 (icon button; label 收起); it switches to an icon-only rail (`sidebarCollapsed` in selections). The brand logo/name stay in the title bar. Write docs against these exact labels.
- `AppLayout` supplies the sidebar; `WorkspaceLayout` owns the title bar, resizable sidebar, page area and the listen mini player.

## Architecture facts that affect edits
- Frontend boots from `src/main.tsx` (restores settings, view mode, sidebar width before first paint) with React Router + Zustand; `src/App.tsx` then restores login, settings, rooms, favorites and the saved room, and listens for `room-switched`, `rooms-updated`, `account-switched`, `settings-changed`, `danmaku-entered`, `room-exited`. Event listeners that only make sense in the main window are gated on `getCurrentWindow().label === "main"`.
- All frontend-to-Rust IPC goes through `src/lib/tauri.ts` (`tauriCommands` namespaces). When adding a new Tauri command, add the TS wrapper there instead of calling `invoke()` ad hoc.
- Rust commands are registered centrally in `src-tauri/src/lib.rs` via `tauri::generate_handler!`. New commands must be added there. (`commands::room::refresh_all_rooms` is a plain helper called from `setup()` and the AI `app.refresh_rooms` tool, not an IPC command.)
- Window permissions must be declared in `src-tauri/capabilities/default.json` (e.g., `core:window:allow-start-dragging`, `core:window:allow-set-always-on-top`). The capability applies to windows `main` + `danmaku` + `video-danmaku`.
- All windows use `decorations: false` — custom title bars. The main window is 960×680 (min 800×600, `transparent: true` + `shadow: false`, `visible: false` until setup decides); there is a single persistent live danmaku window with fixed label `danmaku`, created at runtime in `commands/room.rs` (`create_danmaku_window`) with `.transparent(true)` for opacity support, dock attachment, and no taskbar entry. It survives `switch_room` (never rebuilt on room switch), but `exit_room` **does destroy it** and restores the main window; re-entering a room creates it again. The separate `video-danmaku` window (听视频「弹幕模式」) is created on demand in `commands/video_window.rs` and destroyed by `close_video_danmaku_window`; it shares the shell/dock/stealth/geometry implementation with the live window.
- Startup windows: `startupView` ("danmaku" default / "main") and `silent_start` decide startup. In danmaku mode the live window opens directly at `/danmaku/:roomId` only when the saved `currentRoomId` still exists and that room is live on startup; otherwise (no saved room, room removed, offline, or no rooms) the main window opens. There is no room-picker/default page at `/danmaku`; `open_danmaku_home` / `close_danmaku_window` commands were removed.
- No `drawer-*` windows are created anywhere, and the old `close_drawer_windows` / `exit_room` prefix cleanup has been removed — don't document drawer windows as a feature.
- Fast room switching: `switch_room` (used by tray room menu and the danmaku-window RoomSwitcher popover) switches rooms in place inside the persistent window — it saves `currentRoomId`, refreshes the tray, updates the window title, and emits `room-switched`; the danmaku window listens for that event and navigates to `/danmaku/{room_id}` in place. Visibility is preserved (hidden stays hidden; visible stays visible without stealing focus). `open_danmaku_window` (RoomPage's enter-room path) shares the bookkeeping but additionally shows + focuses the window and hides the main window, and emits `danmaku-entered` to `main`.
- Both the tray room submenu and the RoomSwitcher popover list only currently-live rooms. Live status is cached in `AppState.live_status` by a 60s poll (`refresh_live_status_cache`, spawned in lib.rs setup); until the first successful fetch the tray falls back to listing all saved rooms. The popover fetches fresh status on open and shows a loading/empty hint. The status map is keyed by **UID** (from `get_status_info_by_uids`), not room id — always match via `room.uid` / `r.uid`.
- Danmaku window close (title-bar hide) hides to tray, not a disconnect; the live window's exit button calls `exit_room` (destroy + restore main), and the video window's exit button destroys `video-danmaku` and restores the video page.
- Tray single-click toggles the current window's visibility only (never swaps windows): the current window is chosen in this order: `video-danmaku` if it exists, otherwise the live `danmaku` window while a room is connected, otherwise `main`. Tray single-click and the global show/hide shortcut both use this same resolution, so an open video window is toggled rather than the main window. Danmaku and main windows are mutually exclusive — entering a room hides the main window, and `exit_room` (a real disconnect, via the danmaku window's exit button) immediately restores it; hiding the danmaku window to tray is display-only, not a disconnect. The tray left-click handler fires only on `button_state == Up` (a physical click emits both Down and Up `Click` events). There is no tray menu item for switching/summoning windows.
- Danmaku title-bar buttons (order): 置顶 / 锁定 / 仅输入框 / 窗口透传 / 隐身 / 隐藏到托盘 / 房间切换 / 退出直播间. Every button except 退出直播间 can be hidden via `appearance.titleBarButtons`; the settings grid lists them in a slightly different order — don't treat that as a bug.
- Danmaku window modes are Rust-driven where geometry/topmost/hit-testing matter: `set_danmaku_input_only` (240–520 × 48 logical, bottom-edge anchored, dock-exclusive), `set_danmaku_input_only_emotes` (temporary 360×400 panel), `set_danmaku_stealth`, dock commands (`dock_expand` / `dock_apply_expand` / `dock_collapse` / `dock_exit` / `get_dock_state`). Frontend only switches rendering shape and listens to `danmaku-input-only`, `danmaku-input-only-emotes`, `danmaku-stealth`, `dock-changed`.
- Video audio and live audio are mutually exclusive: entering a room emits `danmaku-entered`, which pauses the video player (queue and progress are kept; the mini player resumes it manually).
- Dual credential: `state.credential` (main, for WS/audio) + `state.sending_credential` (for sending danmaku/emoticons/gifts). `get_sending_credential()` helper in `commands/mod.rs` falls back to main.
- STT is always compiled in (no feature gates); `is_stt_available` always returns true and runtime toggles via settings control whether it's active.
- Video STT is a separate batch path from live STT: `src-tauri/src/stt/video_stt.rs` downloads the whole DASH audio (fMP4) → symphonia isomp4 demux → AAC decode → VAD segmentation → per-segment recognition, producing absolute-timestamp lines. Results live only in `AppState.video_stt_cache` (session memory, no DB), one job at a time; it never auto-starts (button click only) and is cancelled on video switch. The frontend only offers it when a video has no CC subtitles (`SubtitlePanel` / `VideoTimelinePane` action). Live pipeline behavior must stay untouched; shared helpers are `pipeline::BatchRecognizer` / `create_batch_vad` / `extract_f32_samples`.

## AI tool layer / MCP server

- `src-tauri/src/ai/` is the tool layer; `src-tauri/src/mcp/` is the local MCP server. They do NOT duplicate business logic — write tools call the same `#[tauri::command]` fns (`app.state::<AppState>()` supplies the `State`), so AI actions and UI actions share one code path (tray refresh, window exclusivity, routing included).
- **Single dispatch entry**: `ai::dispatch::call_tool(app, &AppState, name, args)` is the only place that runs a tool. Only the MCP handler calls it — permission gate, rate limiting and logging cannot be bypassed by adding a new caller.
- Tool calls are recorded in the AI-only log `ai.log` (`ai/audit.rs`, same dir as the main app log): startup writes the tool catalog, every `call_tool` writes one line (tool, ok, duration, summary, truncated args); over 1MB it rotates to `ai.log.old` at next startup. The AIPage shows neither tool list nor call history — there are no `ai_list_tools`/`ai_call_tool`/`ai_audit_*` commands and no `ai-tool-activity` event.
- Three permission modes (`aiPermissionMode` in `app_metadata`): `confirmAll` (every non-read op asks), `autonomous` (default; only `Costly`/`Destructive` ask), `full` (never asks). Risk levels live in each `ToolSpec` in `ai/registry.rs` — change them there, not in the frontend.
- Confirmation flow: dispatch generates an id → emits `ai-confirm-request` to `main` → `ConfirmRequestDialog` → `ai_confirm_response` wakes the waiter. Timeout is 55s and returns `NEEDS_CONFIRMATION` with a retryable id. The main window is temporarily shown if it was hidden, then restored.
- `live{action:"watch_start"}` 的 `withTranscript` 只对「当前正在收听且已开启 STT」的房间生效：转录来自当前房间音频流的 tee，后台其他房间没有音频源，会返回 `transcriptHint` 并只收集弹幕。
- `ai/context.rs` keeps a Rust-side ring buffer (danmaku 2000 / gifts 500 / activity 500 + metrics). The frontend zustand store is unreachable from Rust, so `bili/ws_client.rs` writes to this buffer next to each `emit`. `live{action:"get_context"}` is the main "understand the room" tool.
- AI interpretation pipeline: `ai/feed.rs` builds the anonymized, merged feed (identical text danmaku merged with counts, pure emoticons merged, gifts/SC/guards aggregated, entries counted only, **no uid/username/avatar**, plus global+room prompts and recent insights). `ai/insights.rs` keeps a per-room in-memory ring (50) in `AppState.ai_insights` and emits `ai-insight` to the danmaku window; `ai/prompts.rs` stores global/per-room prompts in the `ai_prompts` table (scope `global`/`room` + roomId). MCP tools: `live_feed_get` (`live.feed`), `live_insight_push` (`live.insight_push`), `prompt_get`/`prompt_set`/`prompt_list` (exposed under the `memory` domain). `ai/internal.rs` polls every second: when enabled, connected and new events exist, it POSTs the feed + both prompts to `{baseUrl}/chat/completions`, writes the reply as an `internal` insight, and may update prompts (emits `ai-prompt-changed`); status lives in `AppState.ai_internal_status`, config in `aiInternalConfig` (via `selections_store`). Frontend: AI tab renders the insight list in `AiInsightsPanel.tsx`; AIPage edits internal config and prompts.
- 实时画面抓帧：`live{action:"get_frame"}`（`ai/tools/live.rs` → `ai/frame.rs`）拉视频 playinfo 后走本地 `/live-video` 代理，emit `live-frame-request` 让前端隐藏 video 解码，前端调 `@danmaku-kit/ui` 的 `captureLiveFrame` 后经 `ai_submit_live_frame` 回传 JPEG；MCP 层把它作为 `image` content 返回，`structuredContent` 不含 base64。实时路径失败默认回退到 B 站 5 分钟更新的关键帧。B 站 playinfo/关键帧解析在 `danmaku-kit::live`，浏览器抓帧在共享 UI 包，不要复制回客户端。
- `send_queue.rs` is no longer dead code: AI sends go through `send_via_queue` (`SendPriority::Ai`) so they obey the user's send interval. `QueueItem` carries a `respond` oneshot for real results and a `seq` field for FIFO within the same priority (BinaryHeap is a max-heap, so `seq` compares reversed).
- MCP transport is Streamable HTTP on fixed `127.0.0.1:23332/mcp` with `Authorization: Bearer <token>` (`aiMcpToken` in `app_metadata`). Only `initialize` / `notifications/initialized` / `tools/list` / `tools/call` / `ping` are implemented — no SSE, no stdio (the single-instance plugin makes a client-spawned stdio process exit immediately).
- `settings_patch` only accepts a field whitelist (`sendInterval`/`rateLimit`/`riskControl`/`receive`/`filter`). Never widen it to the whole `Settings` struct — that walks into the `mergeSettings` one-level-deep merge trap and can crash old databases' settings page.
- Deliberately NOT exposed as tools: `proxy_image`, cache clearing, luminance sampling, `open_file_path`, `open_log_dir`, `download_file`, `check_update`, window geometry/dock/stealth internals.

## Data/contracts to keep in sync
- TS types in `src/types/` mirror Rust structs in `src-tauri/src/models/`; Rust models use `serde(rename_all = "camelCase")`. Keep field names aligned across both sides.
- New Tauri events should follow the existing pattern: emit in Rust (`app.emit` or `emit_to("main", ...)`), consume in frontend hooks/components via `useTauriEvent` / `listen`.
- Settings merge is **two levels** in the frontend (`mergeSettings` in `src/stores/settings-store.ts`): top-level keys via `DEEP_KEYS`, then a second pass for object-valued fields inside `appearance` (e.g. `priceColors`, `titleBarButtons`, `danmakuWindow`). Adding a new nested settings object without that second level makes old persisted data crash the settings page. Rust side mirrors this with field-level `#[serde(default)]`. Always sanity-check with an old database.
- Settings live in SQLite `app_metadata` (key `settings`), not `settings.json`; selections (`currentRoomId`, `favoriteRoomIds`, `roomViewMode`, `sidebarWidth`) and the danmaku window geometry (`window_state.rs` → `selections_store`) also live in `app_metadata`. Accounts/cookies use tauri-plugin-store (`credential.json`).
- localStorage holds only: `ui-scale`, theme key, divider ratios (`activity-divider-ratio`, `split-divider-ratio`), `lastUpdateCheck`, and emoticon package hidden lists.

## Docs conventions
- Guide pages must describe the UI that actually exists, using the exact on-screen labels. When a feature is absent (e.g. subtitle focus/cover toggle, drawer windows, mode switch), delete the claim rather than softening it.
- Feature lists in `README.md`, `../LiveLoom-Docs/docs/deskradio/guide/features.md` and the DeskRadio docs index (`../LiveLoom-Docs/docs/deskradio/index.md`) describe the same product — keep them consistent with each other and with the code.
- `../LiveLoom-Docs/docs/deskradio/api/{ipc,events,mcp}.md` must stay complete: every registered command and every emitted event name should be listed with payload fields matching the Rust/TS definitions; MCP tools are documented in `mcp.md` and their specs live (single source of truth) in `src-tauri/src/ai/registry.rs`.

## CSS conventions for danmaku window
- `[data-transparent]` on html element makes body background transparent.
- `.danmaku-bg-main`, `.danmaku-bg-bar`, `.danmaku-bg-panel` use `var(--bg-a)` CSS variable for dynamic opacity.
- `.danmaku-btn-active` for emerald background on active state buttons.
- Interactive regions that must keep mouse events during 窗口透传 carry `data-interactive`.
- 直播内容区（`LiveRoomContent.tsx`）：内容宽 ≥520px 时弹幕列（含活动栏）在左、礼物列在右并排，中缝为不可拖拽的 1px 分隔线；<520px 时单列，顶部「弹幕 / 礼物」按钮切换。三栏列表各自订阅 `danmaku-store` 的切片并由 `VirtualMessageList` 独立管理虚拟滚动与行高重测（只有容器宽度变化才重挂），消息到达不触发整页重渲染。

## Commit policy (hard rule, user-mandated)
- **NEVER run `git commit` unless the user explicitly asks for a commit in their current message.** Implementing, finishing, or verifying a task is NOT commit consent. Leave changes in the working tree; the user commits (or asks) themselves.
- When the user does ask for commits, use conventional commit subjects with Chinese descriptions, e.g. `feat(danmaku): 解析开播/下播消息并渲染为系统行`, `feat(settings): 新增关闭主窗口行为设置（询问/隐藏/退出）`. Single-line subject only — no body, no process narration.
