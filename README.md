# RustPulse（系统脉搏）

RustPulse 是一个面向 Windows 的轻量级任务管理器项目，计划提供进程管理、实时性能监控和系统信息查看功能。

当前版本用于验证开发环境。运行后会在终端打印版本号并退出。下一步将使用 `eframe` 和 `egui` 创建第一个桌面窗口。

## 本地运行

开发环境需要支持 Rust 2024 的稳定版 Rust 工具链、MSVC C++ 构建工具和 Windows SDK。准备好后，在项目根目录运行以下命令。

```powershell
cargo run
```

终端会显示 `RustPulse v<版本号>`。版本号取自 [Cargo.toml](Cargo.toml)，程序入口是 [src/main.rs](src/main.rs)。

## 开发检查

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

使用 `cargo build --release` 构建发布版，默认输出为 `target\release\rustpulse.exe`。

## 提交与版本

每次提交都使用一个新版本，并在[更新日志](CHANGELOG.md)中写明改动。新克隆的仓库需要先查看 [Git 钩子](.githooks)，再在仓库根目录执行一次以下命令。

```powershell
git config --local core.hooksPath .githooks
git config --local push.followTags true
```

1. 递增 `Cargo.toml` 中的版本号。修复、文档或小改动递增补丁号，新增功能递增次版本号，不兼容的改动递增主版本号。
2. 运行 `cargo check` 同步 `Cargo.lock`。在 `CHANGELOG.md` 顶部添加 `## vX.Y.Z - YYYY-MM-DD` 和至少一条以 `- ` 开头的中文说明。
3. 将改动和上述三个文件一起暂存。提交标题使用 `vX.Y.Z 简短说明`，例如 `v0.1.1 补充 Windows 构建说明`。
4. 钩子会检查暂存内容，提交成功后创建同名附注标签。用 `git tag --points-at HEAD` 核对标签，执行 `git push` 时会一并推送。
