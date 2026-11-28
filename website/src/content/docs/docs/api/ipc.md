---
title: "IPC 命令"
sidebar:
  order: 2
---
DeskRadio（工位电台）的前端通过 Tauri 的 `invoke` 调用后端命令。本章按前端命名空间列出全部已注册命令。

> **提示**：所有命令已封装在 `src/lib/tauri.ts` 的 `tauriCommands` 对象中，请通过该对象调用，而非直接使用 `invoke`。Rust 侧命令在 `src-tauri/src/lib.rs` 的 `generate_handler!` 中统一注册。

## 调用方式

```typescript
import { tauriCommands } from '@/lib/tauri'

const rooms = await tauriCommands.room.getRoomsLiveStatus()
const settings = await tauriCommands.settings.get()
```

参数名在 TS 侧用 camelCase，Tauri 会自动映射到 Rust 的 snake_case 形参。

## 账号命令 (`auth`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `login_by_tv_qr` | — | `{ url, authCode }` | 获取 TV 二维码登录 URL |
| `poll_tv_qr` | `authCode` | `QrPollResult & { accessKey? }` | 轮询 TV 二维码登录状态 |
| `restore_login` | — | `Credential \| null` | 恢复上次登录 |
| `remove_account` | `accountId` | `string \| null` | 移除账号，返回新的活跃账号 id |
| `switch_account` | `accountId` | `Credential` | 切换主账号 |
| `switch_sending_account` | `accountId` | `Credential` | 切换发送账号 |
| `get_sending_account_id` | — | `string \| null` | 获取发送账号 id |
| `list_accounts` | — | `Credential[]` | 列出所有账号 |
| `switch_to_anonymous` | — | `Credential` | 切换到匿名模式 |
| `refresh_account_info` | `accountId` | `Credential` | 刷新头像/昵称等元信息 |
| `refresh_cookie` | `accountId` | `Credential` | 续期 Cookie |

## 房间命令 (`room`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `search_room` | `query, mode` | `SearchRoomResult[]` | `mode` = `name` / `roomId` / `link` / `uid` |
| `add_room` | `roomId` | `RoomInfo` | 添加房间并落库 |
| `remove_room` | `roomId` | `void` | 移除房间 |
| `get_room_info` | `roomId` | `RoomInfo` | 获取房间信息 |
| `get_rooms` | — | `Room[]` | 获取房间列表（`state` 命名空间也封装了一份） |
| `get_live_time` | `roomId` | `number \| null` | 获取开播时间戳 |
| `reorder_rooms` | `roomIds` | `void` | 拖拽排序（按完整显示顺序重排） |
| `get_follow_lives` | — | `SearchRoomResult[]` | 关注列表中正在直播的主播（需登录） |
| `get_rooms_live_status` | — | `Record<uid, { isLive, title, liveStartTime }>` | 批量开播状态，**按 UID 键控** |
| `open_danmaku_window` | `roomId` | `void` | 打开弹幕窗（位置尺寸由后端恢复），隐藏主窗口并通知 `danmaku-entered` |
| `open_danmaku_home` | — | `void` | 打开「未选择直播间」的弹幕窗默认页 `/danmaku`；窗口已存在则仅显示，隐藏主窗口 |
| `close_danmaku_window` | — | `void` | 从默认页退出：销毁弹幕窗并恢复主窗口，不改动 `currentRoomId` |
| `switch_room` | `roomId` | `void` | 原地切换直播间，emit `room-switched`，不改变窗口可见性 |
| `exit_room` | `roomId` | `void` | 退出直播间：断开连接、销毁弹幕窗、恢复主窗口 |
| `room_entry_action` | `roomId` | `void` | 进入直播间上报（设置 `receive.entryAction` 开启时前端调用；失败不阻塞） |
| `get_emoticons` | `roomId, force?, accountId?` | `EmoticonPackage[]` | 获取表情列表 |
| `clear_emoticon_cache` | — | `void` | 清除全部表情缓存 |
| `clear_room_emoticon_cache` | `roomId` | `void` | 清除指定房间的表情缓存 |
| `clear_room_specific_emoticons` | — | `void` | 清除房间专属表情 |
| `get_favorite_emoticons` | `accountId` | `Emoticon[]` | 获取收藏表情 |
| `add_favorite_emoticon` | `accountId, emoticon` | `void` | 添加收藏表情 |
| `remove_favorite_emoticon` | `accountId, emoticonUnique` | `void` | 移除收藏表情 |
| `update_favorite_order` | `accountId, emoticonUnique, sortOrder` | `void` | 更新收藏排序 |
| `get_audio_stream_url` | `roomId` | `StreamInfo` | 获取直播音频流（含本地代理 URL） |
| `clear_audio_stream` | — | `void` | 清除直播音频流槽位 |
| `get_danmaku_input_only` | — | `boolean` | 弹幕窗是否处于仅输入框模式 |
| `set_danmaku_input_only` | `enabled` | `boolean` | 进出仅输入框模式（Rust 侧改尺寸/位置） |
| `set_danmaku_input_only_emotes` | `open` | `boolean` | 紧凑模式下临时展开/收起表情面板 |
| `sample_background_luminance` | — | `number \| null` | 采样当前调用窗口四周的屏幕平均亮度 0.0–1.0，直播与视频弹幕窗口分别跟随各自位置的背景 |
| `is_mock_enabled` | — | `boolean` | 是否启用了虚拟直播间 |

## 弹幕命令 (`danmaku`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `send_danmaku` | `roomId, msg, color?, mode?, dmType?` | `BiliResponse` | 发送文字弹幕 |
| `send_emoticon` | `roomId, emoticonUnique, emoticonOptions?, color?, mode?, dmType?` | `BiliResponse` | 发送表情弹幕 |
| `send_like` | `roomId, anchorId, clickTime` | `BiliResponse` | 发送点赞 |
| `start_auto_send` | `roomId, entries, intervalMs, timeLimitSecs?` | `void` | 开始循环发送；`entries` 为 `{ message, dmType, emoticonOptions? }[]` |
| `stop_auto_send` | — | `void` | 停止循环发送 |
| `start_auto_like` | `roomId, anchorId, targetTotal, batchSize, intervalMs` | `void` | 开始自动点赞 |
| `stop_auto_like` | — | `void` | 停止自动点赞 |

## 礼物命令 (`gift`)

全部受 cargo feature `gift-send` 门控；未启用时一律返回错误。

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `gift_send_enabled` | — | `boolean` | 当前构建是否启用礼物打赏 |
| `get_room_gifts` | `roomId` | `GiftConfig[]` | 房间礼物面板列表 |
| `get_gift_bag` | `roomId` | `GiftBagItem[]` | 我的礼物背包 |
| `get_gift_wallet` | `roomId` | `WalletInfo` | 金瓜子 / 银瓜子余额 |
| `send_gift` | `roomId, ruid, giftId, giftNum, bagId?, coinType?, price?` | `BiliResponse` | 发送礼物（`bagId > 0` 走背包不扣费） |

虚拟直播间（房间号 0）下这四条数据命令返回固定 fixture，绝不触网。

## WebSocket 命令 (`ws`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `connect_danmaku_stream` | `roomId` | `void` | 连接弹幕流（虚拟房间号 0 连本地 mock） |
| `disconnect_danmaku_stream` | — | `void` | 断开弹幕流 |

## 视频命令 (`video`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `get_video_info` | `bvid` | `VideoInfo` | 视频信息（标题、UP 主、分 P、合集） |
| `get_video_audio` | `bvid, cid` | `AudioStreamInfo` | 解析 DASH 音轨并注册本地代理（Range/206） |
| `stop_video_audio` | — | `void` | 停止视频音频代理 |
| `list_fav_folders` | — | `FavFolder[]` | 我创建的收藏夹（需登录） |
| `list_fav_resources` | `mediaId, page?, size?` | `FavResourcePage` | 收藏夹内视频（分页） |
| `list_watch_later` | — | `WatchLaterItem[]` | 稍后再看（需登录） |
| `remove_watch_later` | `aid` | — | 从稍后再看移除一个视频（需登录） |
| `search_videos` | `keyword, page?` | `SearchVideoPage` | 视频关键词搜索 |
| `get_video_subtitle` | `bvid, cid` | `SubtitleLine[]` | 视频自带字幕 |
| `get_video_danmaku` | `cid, segment` | `VideoDanmaku[]` | 视频弹幕，6 分钟一段，`segment` 从 1 开始；条目为 `{ id: string, progress: number, content: string }`，`progress` 单位为秒 |
| `send_video_danmaku` | `bvid, cid, message, progress` | `VideoDanmaku` | 使用发送账号向指定分 P 发送弹幕，时间单位为秒，长度 1–100 字符 |
| `get_video_comments` | `aid, page?, sort?` | `CommentPage` | 评论列表（`sort` 0=按时间 1=按热度，默认 1） |
| `get_comment_replies` | `oid, root, page?` | `CommentPage` | 楼中楼回复 |
| `like_comment` | `oid, rpid, like` | `void` | 评论点赞/取消 |
| `add_video_comment` | `oid, message, root?, parent?` | `VideoComment` | 发表评论或回复 |

## 视频语音字幕命令 (`videoStt`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `get_video_stt` | `bvid, cid` | `VideoSttTrack \| null` | 读取当前会话已生成的视频字幕轨道（没有则 null） |
| `start_video_stt` | `bvid, cid` | `void` | 开始整段识别；已有会话缓存时直接完成。单并发，开始新任务会取消旧任务 |
| `stop_video_stt` | — | `void` | 取消当前识别任务 |
| `clear_video_stt` | `bvid, cid` | `void` | 清除该视频的会话缓存；若它正在识别则一并取消 |

`VideoSttTrack` 包含 `bvid: string`、`cid: number`、`modelId: string`、`duration: number`（秒）与 `lines: SubtitleLine[]`。字幕只保存在进程内，重启应用即清空；前端只在视频没有官方 CC 字幕时调用这些命令，进度与增量字幕通过 `video-stt` 事件推送。

## 视频弹幕窗口命令 (`videoWindow`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `open_video_danmaku_window` | — | `void` | 打开唯一的 `video-danmaku` 窗口，隐藏主窗口，继续使用主窗口音轨。窗口按上次落盘的几何恢复尺寸与位置（无保存值用 440×680 默认），并恢复上次的仅输入框模式；几何与直播弹幕窗共用同一份记录，互相继承对方上次调整的结果 |
| `close_video_danmaku_window` | `restoreMain?` | `void` | 销毁视频弹幕窗口（销毁前落盘当前几何），默认显示主窗口；进入直播间时传 false |
| `publish_video_playback` | `snapshot` | `void` | 仅主窗口可发布播放快照，并定向通知视频弹幕窗口 |
| `get_video_playback` | — | `PlaybackSnapshot \| null` | 获取最新播放快照 |
| `control_video_playback` | `bvid, cid, control` | `void` | 向主窗口发送控制请求，匹配当前 bvid/cid 后执行。`control` 为 `{ action: 'togglePlay' }`、`{ action: 'seek' \| 'volume', value: number }` 或 `{ action: 'selectTrack', value: string }`，切换曲目的 value 使用曲目 key |

`PlaybackSnapshot` 包含 `revision: number`、`bvid: string | null`、`aid: number | null`、`cid: number | null`、`title: string`、`tracks: { key: string, title: string, bvid: string }[]`、`index: number`、`playing: boolean`、`loading: boolean`、`currentTime: number`、`duration: number`、`volume: number`、`error: string | null`。时间单位为秒，音量为 0–100，曲目下标从 0 开始。`revision` 单调递增，窗口忽略过期快照。

视频窗口仅特有外观（字幕区域比例、自动跟随、行内时间）通过 `load_selections` / `save_selections` 保存到 `videoDanmakuAppearance`；背景不透明度（`appearance.opacity`）与字号（`appearance.fontSize`，字幕与弹幕共用同一项，与直播弹幕窗相同）使用全局设置，不单独存储。

主题模式、背景亮暗跟随、强调色与标题栏按钮复用 `settings.appearance`。深浅主题预设和字体复用 `settings.visual`。视频窗口的旧外观数据缺少字号或不透明度时，从已有设置补齐默认值。

## 全屏弹幕输入 (`fullscreenInput`)

| 命令 | 参数 | 返回值 | 说明 |
|---|---|---|---|
| `begin_fullscreen_input` | `request` | `{ text: string, send: boolean } \| null` | 由直播或视频弹幕窗发起。Windows 同屏全屏时打开临时输入层并等待输入结束。返回 `null` 时使用原输入框 |
| `ready_fullscreen_input` | `id` | `boolean` | 临时输入层的编辑器就绪，返回是否取得了焦点 |
| `finish_fullscreen_input` | `id, result` | `void` | 临时输入层返回草稿和发送意图，由来源窗口执行发送 |
| `cancel_fullscreen_input` | — | `void` | 来源窗口取消当前输入会话 |

`request` 包含 `rect: { x, y, width, height }`、`text`、`maxLength`、`multiline`、`label`、可选的 `placeholder` 和 `style: Record<string, string>`。有发送按钮时还可以传入 `submit: { rect, label }`。矩形以来源 WebView 客户区为原点，单位为物理像素。`id` 标识当前输入会话，`result` 包含 `text` 和 `send`。

## 设置命令 (`settings`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `get_settings` | — | `Settings` | 获取设置 |
| `update_settings` | `settings` | `void` | 保存普通设置，保留数据库中的界面语言，并同步 `dock_enabled`、主题跟随等内存镜像 |
| `set_locale` | `locale: "zh-CN" \| "en"` | `"zh-CN" \| "en"` | 立即保存界面语言，语言实际变化后广播 `locale-changed` 并刷新原生界面 |
| `is_stt_available` | — | `boolean` | STT 是否可用（当前恒为 `true`） |
| `get_shortcut_errors` | — | `string[]` | 最近一次全局快捷键注册失败清单 |

`Settings.stt` 中的 `customModelDir: string \| null` 记录自定义模型目录（空 = 默认 `{appDataDir}/models/stt`），由 `set_stt_model_dir` 写入。

`Settings.locale` 是已保存的界面语言。旧数据库缺少该值或值无法识别时，`get_settings` 返回 `"zh-CN"`。调用 `set_locale` 时，不支持的语言返回 `INVALID_LOCALE`，落盘失败返回 `LOCALE_SAVE_FAILED`。

`Settings.audio.outputDeviceId` 保存选中的音频输出设备（WebView2 的 deviceId），空字符串表示跟随系统默认设备。

`Settings.audio.outputDeviceLostAction` 决定当前使用的输出设备被拔出时的行为：`"continue"`（默认）回退到系统默认设备继续播放；`"disconnect"` 停止播放——直播音频销毁播放器并调用 `clear_audio_stream` 断开流，视频音频暂停并保留队列与进度。仅在「正在使用的设备」消失时触发；新插入设备并把系统默认切过去不会触发。

## 音频设备命令 (`audio`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `set_live_audio_playback` | `play` | `void` | 经事件让直播弹幕窗播放或停止直播音频（AI/MCP 与全局快捷键使用） |
| `prepare_audio_device_list` | — | `void` | 为当前窗口的本地 origin 静默授予 WebView2 麦克风权限，让 `enumerateDevices()` 返回音频输出设备的 deviceId 与名称；不启动麦克风采集，也不显示权限弹框 |

`prepare_audio_device_list` 只接受应用本地页面（`tauri.localhost` / `localhost` / `127.0.0.1`）调用。设备列表与按设备路由（`HTMLMediaElement.setSinkId`）依赖 Chromium 内核，Linux 与 macOS 构建不显示该设置。

## 状态命令 (`state`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `get_rooms` | — | `Room[]` | 获取房间列表 |

## 选项持久化 (`selections`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `load_selections` | `keys` | `Record<string, unknown>` | 批量加载选项（不存在的键返回 `null`） |
| `save_selections` | `entries` | `void` | 批量保存选项 |

## Dock 命令 (`dock`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `dock_expand` | `label` | `void` | 展开（带动画，先发 `expanded` 再由前端触发 apply） |
| `dock_apply_expand` | `label` | `void` | 实际应用展开几何 |
| `dock_collapse` | `label` | `void` | 收起 |
| `dock_exit` | `label` | `void` | 退出吸附态，恢复自由窗口 |
| `get_dock_state` | `label` | `{ phase, side? }` | 当前吸附状态；`phase` = `normal` / `collapsed` / `expanded` / `collapsing`，`side` = `left` / `right` / `top` |

## 隐身命令 (`stealth`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `set_danmaku_stealth` | `enabled` | `boolean` | 开关发起调用窗口的隐身模式（直播弹幕窗与视频弹幕窗共用，按窗口分别判定互不串扰） |
| `get_danmaku_stealth` | — | `{ enabled, visible }` | 查询发起调用窗口的隐身状态 |

## 代理命令 (`proxy`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `proxy_image` | `url, persistent?` | `string` | 返回 base64 data URL |
| `clear_image_cache` | — | `void` | 清除封面与头像缓存（保留荣耀等级图标与表情图） |
| `get_cache_stats` | — | `{ imageSize, imageCount, emoticonPkgCount, emoticonCount, emoticonImageSize }` | 缓存统计 |

## STT 命令 (`stt`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `start_stt` | — | `void` | 开始语音识别 |
| `stop_stt` | — | `void` | 停止语音识别 |
| `switch_stt_model` | `modelId` | `void` | 切换模型 |
| `get_stt_model_dir` | — | `string` | 模型目录路径 |
| `set_stt_model_dir` | `dir?` | `void` | 设置自定义模型目录；不传或空串恢复默认。目录不存在时自动创建，STT 运行中会先停止 |
| `list_stt_models` | — | `string[]` | 列出可用模型目录 |
| `open_stt_model_dir` | — | `void` | 在文件管理器中打开模型目录 |
| `list_available_stt_models` | — | `SttCatalogEntry[]` | 精选可下载模型目录（内置清单，仅含当前管线可加载的流式模型） |
| `get_stt_model_download_status` | — | `string \| null` | 进行中的下载任务模型 id，无任务返回 null |
| `start_stt_model_download` | `modelId` | `void` | 开始下载精选模型（单并发，镜像优先自动回退直连，完成后自动解压安装） |
| `cancel_stt_model_download` | `modelId` | `void` | 取消进行中的模型下载 |

`SttCatalogEntry`：`{ id, filename, sizeBytes, description }`，`id` 即安装后的模型子目录名。

## 快捷消息命令 (`messageTemplate`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `list_message_templates` | — | `MessageTemplate[]` | 列出模板 |
| `create_message_template` | `title, content` | `i64` | 创建模板，返回新 id |
| `update_message_template` | `id, title, content` | `void` | 更新模板 |
| `delete_message_template` | `id` | `void` | 删除模板 |

## 更新与文件命令 (`update`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `check_update` | — | `UpdateInfo` | 检查 GitHub 最新 release |
| `download_file` | `url, filename` | `string` | 下载安装包，返回保存路径 |
| `open_file_path` | `path` | `void` | 用系统默认程序打开文件 |

## 日志命令 (`log`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `open_log_dir` | — | `void` | 打开日志目录 |

## 应用命令 (`app`)

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `quit_app_cmd` | — | `void` | 停止自动任务、断开连接、保存几何后退出 |
| `set_brand_accent` | `accent` | `void` | 主题应用后把强调色（`#RRGGBB`）同步给托盘与窗口图标；新建弹幕窗/视频窗时自动补色 |

## AI 命令 (`ai`)

「AI 接入」页使用的管理命令。外部 AI 客户端走的是本地 MCP 通道
（见 [MCP 工具参考](/DeskRadio/docs/api/mcp/)），最终进调度入口 `ai::dispatch::call_tool`，
权限与 AI 日志对两者一致。工具清单与调用记录不走前端，记在 AI 专用日志
`ai.log`（与主应用日志同目录）。

| 命令 | 参数 | 返回 | 说明 |
| --- | --- | --- | --- |
| `ai_get_permission_mode` | — | `"confirmAll" \| "autonomous" \| "full"` | 当前权限模式 |
| `ai_set_permission_mode` | `mode` | `void` | 切换权限模式，广播 `ai-permission-changed` |
| `ai_get_watch_max_minutes` | — | `number` | 长会话保底时长（分钟，0 = 不限） |
| `ai_set_watch_max_minutes` | `minutes` | `void` | 保存长会话保底时长，上限 1440 分钟 |
| `ai_memory_get` | `scope, roomId?` | `MemoryEntry \| null` | 读取指定范围（全局/直播间）的直播记忆 |
| `ai_memory_set` | `scope, roomId?, content` | `MemoryEntry` | 覆盖写入直播记忆，返回写入后的条目 |
| `ai_memory_delete` | `scope, roomId?` | `boolean` | 删除直播记忆，返回是否实际删除 |
| `ai_confirm_response` | `id, approved` | `boolean` | 回应确认请求；返回 false 表示该请求已超时失效 |
| `ai_mcp_status` | — | `McpStatus` | MCP 服务状态（`running`/`port`/`endpoint`/`error`） |
| `ai_mcp_start` | — | `McpStatus` | 启动 MCP 服务 |
| `ai_mcp_stop` | — | `McpStatus` | 停止 MCP 服务 |
| `ai_mcp_token` | — | `string` | 读取访问 token |
| `ai_mcp_regenerate_token` | — | `string` | 重新生成 token，旧 token 立即失效 |

