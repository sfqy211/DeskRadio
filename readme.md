# DeskRadio（工位电台）

DeskRadio（工位电台，原 BiliDanmu）是一款 B 站直播弹幕与听视频桌面客户端。把直播间收进一个常驻小窗，也可以只听声音、看实时字幕，或者把视频当播客听。当前发布 Windows / Linux 版本，macOS 可自行构建。

[发布页](https://sfqy211.github.io/LiveLoom-Docs/deskradio/) · [下载](https://github.com/sfqy211/DeskRadio/releases) · [文档站](https://sfqy211.github.io/LiveLoom-Docs/deskradio/) · [使用指南](https://sfqy211.github.io/LiveLoom-Docs/deskradio/guide/quick-start/)

## 简介

进入直播间后主窗口可以收起，只留一个置顶的弹幕小窗承载消息与输入框；不打开画面也能播放直播音频，并可选在本地做实时语音转字幕。听视频部分提供收藏夹 / 稍后再看播放列表、字幕跟随、迷你播放条和独立的视频弹幕窗。账号、房间、设置与缓存全部保存在本地 SQLite。

## 主要功能

- **弹幕小窗**：置顶、贴边自动收起、仅输入框、鼠标透传、隐身，透明度与字号可调；单窗口持续切换直播间，托盘常驻。
- **直播快照**：点击音量旁的相机即可查看当前直播画面，支持刷新和复制图片到系统剪贴板。
- **看直播**：多账号登录，观看与发送可使用不同账号；房间列表 / 封面两种视图；三栏消息（礼物 / 弹幕 / 活动）、发送礼物、表情、关键词与用户屏蔽、自动发送与自动点赞、快捷模板。
- **黑听直播**：直播音频流播放，可指定音频输出设备并选择设备断开时继续播放或断开音频流（Windows）；可选的本地实时语音转字幕（sherpa-onnx，不上传音频）。
- **听视频**：BV 号 / 链接 / 关键词搜索 / 收藏夹 / 稍后再看，分 P 与合集、双层队列、字幕逐句高亮跟随、迷你播放条。
- **视频弹幕窗**：与直播弹幕窗共用同一套窗口行为，字幕与视频弹幕共用时间轴，支持点击跳转、拖拽进度与发送弹幕。
- **AI 接入**：在弹幕窗「AI」页直接提问或追问，模型结合直播上下文回答。内置解读可按弹幕条数、热度峰值和时间自动总结，也可选择固定间隔。启用语音字幕后，声音、字幕和弹幕按播放进度同步，歌声片段用 ♪ 标记。AI 和弹幕窗共用同一份定稿。AI 会结合直播上下文纠正误听，弹幕少时也可根据持续发言总结。通过本地 MCP 服务，AI 客户端可读取直播上下文、弹幕、视频字幕与评论，抓取直播间当前画面，并在三档权限约束下执行发送、整理稍后再看等操作。
- **外观**：浅色 / 深色 / 跟随系统，多套主题预设与自定义强调色，全局快捷键与界面缩放。Windows 弹幕窗支持系统毛玻璃，整窗文字随背景明暗统一切换，并带轻微反色描边。

功能的完整说明见[功能介绍](https://sfqy211.github.io/LiveLoom-Docs/deskradio/guide/features/)。

## 下载

安装包在[下载页](https://sfqy211.github.io/DeskRadio/#download)提供，也可以在[发布页](https://github.com/sfqy211/DeskRadio/releases/latest)按版本查找。

| 平台 | 产物 | 要求 |
| --- | --- | --- |
| Windows x64 | `.exe`（NSIS）/ `.msi` | Windows 10+，需要 WebView2 运行时 |
| Linux x64 | `.AppImage` | 需要 webkit2gtk 4.1 |

macOS 版本暂停发布：GitHub Actions 的 macOS runner 持续排队后被取消，无法稳定出包。源码仍可在 macOS 上自行构建。

首次安装与登录步骤见[快速开始](https://sfqy211.github.io/LiveLoom-Docs/deskradio/guide/quick-start/)。

## 文档

文档站：<https://sfqy211.github.io/LiveLoom-Docs/deskradio/>

- [使用指南](https://sfqy211.github.io/LiveLoom-Docs/deskradio/guide/quick-start/)：安装、账号、直播间、弹幕窗、听视频、语音转字幕、AI 接入
- [技术架构](https://sfqy211.github.io/LiveLoom-Docs/deskradio/architecture/overview/)：前后端结构、数据流、窗口与协议实现
- [API 参考](https://sfqy211.github.io/LiveLoom-Docs/deskradio/api/ipc/)：IPC 命令、事件列表、MCP 工具
- 本地开发约定：`AGENTS.md`；测试手册：`tests/README.md`

## 开发

需要 Node.js 20.19+、Rust stable 与对应平台的 Tauri 系统依赖。

共享核心的两端都从官方源按版本安装，不需要同级仓库源码：Rust 侧 `danmaku-kit` 取自 crates.io（精确版本），前端 `@danmaku-kit/ui` 取自 npm。

```bash
npm ci
```

升级共享核心时同时改两处版本号：`src-tauri/Cargo.toml` 的 `danmaku-kit` 与 `package.json` 的 `@danmaku-kit/ui`，然后 `cargo update -p danmaku-kit --precise <version>` 与 `npm ci`，保证 Rust 与前端落在同一版契约上。

之后常用命令：

```bash
npm run dev          # 桌面端开发
npm run dev:mock     # 带虚拟直播间，无需真实房间
npm run typecheck    # 前端类型检查
```

Rust 侧在 `src-tauri/` 下运行 `cargo check`。更多命令与提交前验证要求见 `AGENTS.md`。

## 发布页与文档

DeskRadio 的发布页、下载入口与文档都在 LiveLoom Docs：

<https://sfqy211.github.io/LiveLoom-Docs/deskradio/>

文档源码：<https://github.com/sfqy211/LiveLoom-Docs>。LiveLoom Web 新项目仓库目前为空，见 <https://github.com/sfqy211/LiveLoom-Web>。旧 `docs/` Docusaurus 站保留作参考。

## 许可

本项目基于 [GNU Affero General Public License v3.0](LICENSE) 开源。

开发过程中参考了 [cc-switch](https://github.com/farion1231/cc-switch)、[BLSPAM](https://github.com/ADJazzzz/BLSPAM)、[PiliPlus](https://github.com/bggRGjQaUbCoE/PiliPlus)、[simple_live_app](https://github.com/xiaoyaocz/dart_simple_live)、[bilibili-api](https://github.com/Nemo2011/bilibili-api)、[fansMedalHelper](https://github.com/XiaoMiku01/fansMedalHelper)、[danmuai](https://github.com/PEPETII/danmuai)、[chatterbox](https://github.com/laplace-live/chatterbox)、[live-moyu](https://github.com/amount-chen/live-moyu)、[JLiverTool](https://github.com/Xinrea/JLiverTool)、[BilibiliApis](https://github.com/cv-cat/BilibiliApis) 等项目。

B 站接口文档参考自 [bilibili-API-collect](https://github.com/SocialSisterYi/bilibili-API-collect)（CC BY-NC 4.0），因此请勿将本项目用于商业用途。
