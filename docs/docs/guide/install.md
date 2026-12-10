# 安装与启动

本章介绍如何从零开始安装依赖并启动 BiliDanmu 的开发环境。

## 获取 BiliDanmu

### 方式一：下载发布版（推荐普通用户）

前往 [GitHub Releases](https://github.com/sfqy211/bilidanmu/releases) 下载对应平台的安装包：

| 平台 | 产物 |
| --- | --- |
| Windows x64 | `.exe`（NSIS）或 `.msi` |
| Linux x64 | `.AppImage` |

双击安装即可使用。

macOS 版本暂停发布：GitHub Actions 的 macOS runner 持续排队后被取消，无法稳定出包。需要 macOS 版本的用户可以从源码自行构建。

### 方式二：从源码构建（开发者）

前端 UI 与 Rust 协议层依赖同级的公共仓库 `danmaku-kit`，先把它放到客户端同级目录，再安装依赖：

```bash
git clone https://github.com/sfqy211/bilidanmu.git
cd bilidanmu
git clone https://github.com/sfqy211/danmaku-kit.git ../danmaku-kit
git -C ../danmaku-kit checkout --detach "$(node scripts/shared-core-revision.mjs --ref)"
npm --prefix ../danmaku-kit ci
npm --prefix ../danmaku-kit run build
npm ci
```

`scripts/shared-core-revision.mjs` 从 `src-tauri/Cargo.toml` 读取公共核心版本：默认输出 crate 版本号，加 `--ref` 输出可检出的 tag。Rust 依赖从 crates.io 安装，前端通过 `file:` 链接使用同一版本的源码。

## 环境要求

| 组件 | 最低版本 | 说明 |
| --- | --- | --- |
| Node.js | 20.19+ | 前端构建与包管理（Vite 8 要求） |
| Rust | 最新 stable | 通过 [rustup](https://rustup.rs/) 安装 |
| Windows | 10+ | 需要 WebView2 运行时（Win11 自带） |
| 包管理器 | npm | 仓库带 `package-lock.json`，统一用 `npm ci` |

> **提示**：首次安装 Rust 后，请确保已添加目标三元组：
>
> ```bash
> rustup target add x86_64-pc-windows-msvc
> ```

Linux 需要 `libwebkit2gtk-4.1-dev`、`libssl-dev`、`libayatana-appindicator3-dev` 等系统依赖（CI 使用的完整列表见 `.github/workflows/publish-tauri.yml`）。

## 安装依赖

```bash
npm ci
```

该命令会按锁文件安装前端依赖。Rust 依赖在首次 `tauri dev` / `tauri build` 时由 Cargo 自动下载编译。

前置条件是同级目录已有 `danmaku-kit`（见上节）。之后 `typecheck`、`dev:renderer`、`build:renderer` 会自动重新构建共享 UI，Cargo 也会按锁文件拉取固定修订的公共核心，无需手动更新。

## 启动开发

```bash
npm run dev
```

该命令会同时启动：

1. **Vite 前端开发服务器**（固定 `localhost:3000`，`strictPort`，支持热更新）
2. **Tauri 桌面窗口**（加载前端并桥接 Rust 后端）

启动后你将看到一个原生桌面窗口，即可开始开发与调试。

## 常用命令速查

| 命令 | 说明 |
| --- | --- |
| `npm run dev` | 完整开发模式（前端 + Tauri） |
| `npm run dev:mock` | 同上，并启用虚拟直播间（无需真实直播间） |
| `npm run dev:gift` | 同上，并开启礼物打赏编译特性 |
| `npm run dev:renderer` | 仅启动前端（Vite），适合纯 UI 调试 |
| `npm run typecheck` | TypeScript 类型检查 |
| `npm run build` | 构建发布包（前端 + Tauri 安装包） |
| `npm run build:gift` | 构建带礼物打赏的发布包 |
| `cargo check` | 在 `src-tauri/` 下运行 Rust 编译检查 |
| `.\scripts\bump-version.ps1 <version>` | 更新所有版本号 |

## 构建发布包

```bash
npm run build
```

构建产物位于 `src-tauri/target/release/bundle/`，包含当前平台的安装包与可执行文件。

> **提示**：推送 `main` 分支且 `tauri.conf.json` 版本号变更时，GitHub Actions 会自动构建 Windows / Linux 安装包并发布到 [Releases](https://github.com/sfqy211/bilidanmu/releases)，标签为 `app-v<version>`。版本号未变化的提交不会触发构建。

## 文档站

```bash
cd docs
npm ci
npm run dev     # 本地预览
npm run build   # 构建静态站点到 docs/build
```

推送到 `main` 且改动 `docs/**` 时，GitHub Actions 会自动部署到 <https://sfqy211.github.io/bilidanmu/>。

## 故障排除

### WebView2 运行时缺失

若启动报错 `WebView2 not found`，请安装 [WebView2 运行时](https://developer.microsoft.com/microsoft-edge/webview2/)。

### Rust 编译失败

- 确认已安装 [Microsoft C++ 生成工具](https://visualstudio.microsoft.com/visual-cpp-build-tools/)（Desktop development with C++）
- 确认 `rustup` 已配置 `stable` 工具链
- 链接阶段报 `sherpa-onnx-c-api` 找不到时，删除 `src-tauri/target/sherpa-onnx-prebuilt` 让其重新下载（CI 每次构建都会做这一步）

### 端口占用

Vite 配置了 `strictPort: true`，`localhost:3000` 被占用时会直接启动失败而不是换端口。请先释放该端口。

继续阅读 [功能总览](/guide/features) 了解 BiliDanmu 的全部功能。
