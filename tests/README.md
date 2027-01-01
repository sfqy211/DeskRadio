# 测试指南

面向人工与智能体的测试手册。新增测试脚本请放在本目录，命名建议 `test-<场景>.<sh|ps1|js>`。

## 1. 测试手段总览

| 手段 | 覆盖面 | 前置条件 |
| --- | --- | --- |
| 虚拟直播间（`npm run dev:mock`） | 全链路：协议解析 → 事件广播 → 前端渲染 | 环境变量 `BILIDANMU_MOCK=1` |
| 控制面 HTTP API | 断线/洪峰/延迟/上下播等场景注入 + 定向事件 | 虚拟直播间已启用（应用运行中） |
| `cargo test --lib bili::mock` | mock 服务器本身（协议回包/生成器/控制面/踢线） | 端口 23330/23331 空闲 |
| 共享核心 `cargo test --workspace --locked` | 协议解析、Protobuf 与事件 JSON 契约 | 在 `../DanmakuKit` 仓库运行 |
| `npm run typecheck` + `cargo check` | 静态验证（每次改动的最低要求） | 无 |
| 公共 UI `npm test` | 金额、配色、表情与主条目显示契约 | 在 `../DanmakuKit` 仓库运行 |

## 2. 虚拟直播间

```bash
npm run dev:mock
```

- 启动时读取环境变量 `BILIDANMU_MOCK=1`，应用内启动本地弹幕服务器（`127.0.0.1:23330`，与 B 站相同的二进制协议）和 HTTP 控制面（`127.0.0.1:23331`）。
- 房间列表顶部出现"测试直播间（虚拟）"卡片（保留房间号 **0**），点开即进。
- 不带该环境变量启动（`npm run dev`）或发布版完全不受影响，mock 代码不运行。

**默认事件节奏**：弹幕 1 秒/条；礼物族（礼物/SC/舰长轮换）8 秒/条；进场/关注/分享 12 秒；点赞 7 秒；在线人数 10 秒；连接即推送开播标记。

**已知限制（预期行为）**：无直播流 → 音频播放/STT 不可用；发送弹幕/表情、表情包拉取在虚拟直播间被跳过（避免对真实房间误发）。

## 3. 控制面 API（`http://127.0.0.1:23331`）

约定：仅 mock 启用时监听，仅绑定本地回环；请求/响应均为 JSON；未知路径返回可用端点列表。
PowerShell 下请用 `curl.exe`（`curl` 是 `Invoke-WebRequest` 的别名，参数不兼容）。

### 端点参考

| 端点 | 方法 | 作用 |
| --- | --- | --- |
| `/status` | GET | 查看当前模拟配置 |
| `/config` | POST | 调整频率与延迟（字段可省略） |
| `/live` | POST | 触发开播（窗口出现红色"开播了"） |
| `/preparing` | POST | 触发下播（灰色"下播了"，生成器暂停） |
| `/kick` | POST | 踢线：服务端主动断开，演练客户端重连退避（5/10/30/60 秒） |
| `/event` | POST | 手工注入单条事件 |
| `/burst` | POST | 消息洪峰 |

> 注：`/burst` 与开播状态无关，下播状态同样注入（纯压力测试）；`giftIntervalMs=0` 只停礼物族（礼物/SC/舰长），进场（12 秒）与点赞（7 秒）按固定节奏继续发送。

### 参数与示例

```bash
# 调频率：弹幕每 50ms 一条（≈20 条/秒），礼物每 2 秒，每条延迟 300ms 模拟网络抖动
curl.exe -X POST http://127.0.0.1:23331/config -d "{\"danmakuIntervalMs\":50,\"giftIntervalMs\":2000,\"delayMs\":300}"

# 静音：停掉全部自动生成器（弹幕/礼物/进场/点赞/在线人数），只保留手工注入的消息，
# 便于观察单条消息样式（截图时画面里只有自己造的那几条）
curl.exe -X POST http://127.0.0.1:23331/config -d "{\"silent\":true}"

# 手工注入：定向验证某类事件或指定内容
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"danmaku\",\"username\":\"测试用户A\",\"content\":\"指定内容\"}"
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"superChat\",\"content\":\"指定 SC 内容\"}"
# SC 可带 price 指定金额（默认 30）：配色按 B 站金额档位变化
# 30/50=蓝系、100=橙、500=红、1000=紫、2000+=深红
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"superChat\",\"price\":1000,\"content\":\"指定金额的 SC\"}"
# 双语 SC：一次注入同一笔 SC 的普通 + 日语两种下发（同 id），验证只显示一条、译文内联
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"superChatJpn\",\"content\":\"指定 SC 内容\"}"
# type 可选：danmaku / gift / superChat / superChatJpn / guard / entry / like / live / preparing

# 洪峰：500 条弹幕、间隔 10ms
curl.exe -X POST http://127.0.0.1:23331/burst -d "{\"count\":500,\"intervalMs\":10}"

# 踢线（客户端将按 5/10/30/60 秒退避重连）
curl.exe -X POST http://127.0.0.1:23331/kick
```

### 场景剧本

**场景 A：上下播循环**（验证开/下播系统行、生成器暂停恢复、场次标记）

```bash
curl.exe -X POST http://127.0.0.1:23331/preparing   # 窗口：灰色"下播了"，弹幕停止
curl.exe http://127.0.0.1:23331/status               # 确认 live:false
curl.exe -X POST http://127.0.0.1:23331/live         # 窗口：红色"开播了"，弹幕恢复
```

**场景 B：洪峰压测**（配合虚拟滚动，验证数千条弹幕不卡顿、贴底跟随）

```bash
curl.exe -X POST http://127.0.0.1:23331/config -d "{\"danmakuIntervalMs\":20}"
# 观察结束后恢复
curl.exe -X POST http://127.0.0.1:23331/config -d "{\"danmakuIntervalMs\":1000}"
```

**场景 C：断线重连**（验证重连退避与"重连中"状态提示）

```bash
curl.exe -X POST http://127.0.0.1:23331/kick
# 观察：窗口出现连接状态变化，~5 秒后自动重连并重新收到开播快照
```

**场景 D：网络抖动**（验证消息延迟下 UI 不卡死）

```bash
curl.exe -X POST http://127.0.0.1:23331/config -d "{\"delayMs\":1500}"
# 恢复
curl.exe -X POST http://127.0.0.1:23331/config -d "{\"delayMs\":0}"
```

**场景 E：三栏布局**（验证活动栏与简化醒目留言）

```bash
# 进场/点赞进活动栏；SC 双重显示需先在设置中开启"弹幕栏简化醒目留言"
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"entry\"}"
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"like\"}"
curl.exe -X POST http://127.0.0.1:23331/event -d "{\"type\":\"superChat\",\"content\":\"双重显示测试\"}"
```

## 4. 自动化测试（cargo test）

事件模型、协议解析和 Protobuf 实现及其测试位于共享核心 DanmakuKit 仓库。客户端按发布版本消费这些包（crate 来自 crates.io，前端包来自 npm），所以那边的回归要在 DanmakuKit 仓库里跑：

```bash
cargo test --workspace --locked   # ../DanmakuKit 下
npm test                          # ../DanmakuKit 下，先构建包再跑 Node 内置测试
```

客户端保留共享类型与协议入口的接入回归、SC 去重和 mock 端到端测试：

```bash
cd src-tauri
cargo test --lib bili::protocol --locked
cargo test --lib bili::ws_client --locked
cargo test --lib bili::mock
```

覆盖：认证回包（code=0）→ 开播态快照 → 心跳人气值 → 生成器弹幕 → 控制面触发下播 → 踢线断开，共 6 项断言。
注意：测试会绑定 23330/23331 端口，若开发中的应用正在运行（`dev:mock`），测试会因端口占用失败——先关掉应用再跑。

## 5. 面向智能体的约定

1. 测试前置：`npm run dev:mock` 启动应用，确认日志出现 `[mock] 虚拟直播间已启用`。
2. 场景驱动：用控制面接口按上文剧本注入，观察点为弹幕窗口内容与应用日志（`[mock]` 前缀）。
3. 用后恢复：改过 `/config` 的测试结束前恢复默认（弹幕 1000ms、礼物 8000ms、延迟 0），并显式发送 `{"silent":false}` 重新启用自动生成器，避免污染下一个场景。
4. 新增回归断言：mock 服务器行为的回归写进 `src-tauri/src/bili/mock.rs` 的 `#[cfg(test)]` 模块；面向场景的脚本放本目录。

## 6. 直播与视频弹幕窗口回归

运行 `node --test tests/test-live-audio.cjs` 可单独验证直播音频切房，无需启动浏览器或连接真实直播间。测试覆盖手动收听后切房、连续折返、旧请求晚到、连接中取消、自动播放与字幕缓冲中切房。后端代理的过期请求和退房清理由 `cargo test --lib --locked audio_tests` 覆盖。

先运行 `npm run dev:renderer`，再执行 `./tests/test-video-window.ps1`。脚本需要已安装的 `agent-browser`，使用 `video-window.html` 和 `video-window-fixture.tsx` 在本地模拟 IPC，覆盖时间轴联动、连续粗调与精调、长视频精调范围、松开提交与取消、分段加载、发送与失败重试、输入法回车、旧设置补全、窗口模式、分 P 切换和主窗口控制桥。先完成共享包构建，再运行浏览器回归，避免构建触发热更新打断断言。

用 `./tests/test-video-window.ps1 -EmotesOnly` 可单独检查发送账号恢复、切号时旧请求晚到、同一充电表情的解锁状态、收藏发送参数和自动发送选择。测试使用模拟 IPC，不会发送真实弹幕。SQLite 的账号与房间隔离、刷新回滚和旧缓存升级由 `cargo test --lib --locked` 覆盖。

原生窗口另行检查视频页右侧「弹幕模式」、直播窗的 48px 仅输入框与完整尺寸恢复、置顶、隐身、隐藏唤起，以及退出后主窗口恢复。视频弹幕发送使用测试替身验证。

窗口外观回归包含深浅色、系统与跟随背景切换、毛玻璃启停、冷暖配色、跨深浅分界时整窗字色统一和反色描边、榜前三徽章独立配色、拖动时持续取色与停稳后降频、隐身暂停和恢复采样、采样失败与关闭恢复、独立强调色、主窗口配色与字体的继承、标题栏显隐与持久化请求，并检查 10% 不透明度下的窗口边框、阴影与圆角裁切。

直播会话回归还会检查紧凑模式前后复用同一个播放器、字幕时间轴保留、切房时旧表情请求和音频错误晚到、切换发送账号后的缓存隔离，以及取色时空闲控件不启动颜色过渡。Windows 原生回归应在「跟随背景」已生效后连续放大、缩小弹幕窗，并核对采样网格随客户区尺寸变化。分别在直播窗和视频窗用鼠标按住标题栏空白处来回拖动，检查按下、移动、松开、重新聚焦、切换置顶和拉伸边缘时的画面，确认没有系统标题栏、重复的窗口按钮或灰色边框。仅用代码修改窗口位置不能覆盖系统拖动时的重绘。

「跟随背景」回归会在深浅双向过渡的中间帧检查玻璃覆色、标题栏、进度条、图标、字幕、输入框、光标和占位符，并确认减少动态效果时直接换色。实机还需保持窗口静止，交替切换下方的黑白背景，检查旧字色是否滞留。

跨屏回归时，在 100% 和 125% 缩放的显示器之间反复拖动直播和视频弹幕窗，包含快速折返和按住鼠标停留。逻辑尺寸为 348 × 576 时，原生窗口与完整裁剪区域应同时在 348 × 576 和 435 × 720 像素之间切换。确认右上角按钮、底部输入框和四角完整，切换至普通主题或隐身后不重新应用裁剪。

视频分割栏回归覆盖拖动到顶端与底部、折叠后重新拖开、方向键与 Home/End 调整、设置面板的 0%–100% 范围、端点比例保存与重新读取，以及双击恢复均分。

`?surface=live` 挂载真实的 `DanmakuPage`，验证公共 `DanmakuWindow` 的标题栏与音量控件、公共外观设置、`DanmakuInput` 的输入法保护，以及直播事件渲染、发送、紧凑模式、原地切房与退出命令。两个页面通过内容区、底栏和行为回调接入公共窗口，新增窗口通用能力时同步回归这两个入口。

## 7. 界面语言回归

运行 `npm run dev:renderer`，使用 `?surface=settings&locale=en` 等夹具参数和模拟 IPC 验证主窗口首帧语言、保存失败、语言独立保存和两种弹幕窗的热切换。Rust 存储回归从 `src-tauri/` 运行 `cargo test --lib settings_store::tests`，覆盖旧设置、陈旧快照和写入失败。原生托盘、窗口标题与重启恢复使用隔离配置验证。

运行 `npm run check:locales` 检查中英文词条键、插值参数和复数形式。新增词条时先写完整的句子，再按目标语言的复数形式补齐词条。Rust 托盘词条通过同一个 `NativeMessages` 类型约束两个语言的字段。
