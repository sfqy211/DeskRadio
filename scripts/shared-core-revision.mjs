// 输出共享核心的版本标识，供 CI 与本地开发检出源码。
//
// 用法：
//   node scripts/shared-core-revision.mjs          # 输出 crate 版本号，如 0.1.0
//   node scripts/shared-core-revision.mjs --ref    # 输出可 checkout 的 git ref，如 v0.1.0
//
// 依赖形态由 src-tauri/Cargo.toml 决定：
//   - `version = "=0.1.0"` → Rust 从 crates.io 拉包，但前端仍用 `file:` 链接，
//     因此 CI 仍需检出源码，检出点是同名 tag `v0.1.0`
//   - `git = "...", rev = "..."` → 旧形态，检出对应提交
//
// 前端包的本地 `file:` 依赖决定了「总是需要源码」，所以本脚本始终输出可检出的 ref。

import { readFileSync } from "node:fs";

const wantRef = process.argv.includes("--ref");

const manifest = readFileSync(
  new URL("../src-tauri/Cargo.toml", import.meta.url),
  "utf8",
);
const dependency = manifest.match(/^\s*danmaku-kit\s*=\s*\{([^}]+)\}/m)?.[1];
if (!dependency) {
  throw new Error("src-tauri/Cargo.toml 缺少 danmaku-kit 依赖声明");
}

const repository = dependency.match(/\bgit\s*=\s*"([^"]+)"/)?.[1];
const revision = dependency.match(/\brev\s*=\s*"([^"]+)"/)?.[1];
const version = dependency.match(/\bversion\s*=\s*"=?([^"]+)"/)?.[1];

if (repository || revision) {
  if (repository !== "https://github.com/sfqy211/DanmakuKit.git") {
    throw new Error("Cargo.toml 引用了非预期的 DanmakuKit 仓库");
  }
  if (!revision || !/^[0-9a-f]{40}$/.test(revision)) {
    throw new Error("Git 依赖必须固定到完整 40 位提交号");
  }
  process.stdout.write(`${revision}\n`);
  process.exit(0);
}

if (!version) {
  throw new Error(
    'danmaku-kit 依赖必须使用 `version = "=x.y.z"` 或 `git` + `rev` 两种形式之一',
  );
}

// 版本依赖：源码检出点是与 crate 版本对应的 tag。
process.stdout.write(wantRef ? `v${version}\n` : `${version}\n`);
