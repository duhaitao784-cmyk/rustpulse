# RustPulse（系统脉搏）

RustPulse 是一个面向 Windows 的轻量级任务管理器项目，计划提供进程管理、实时性能监控和系统信息查看功能。

目前已用 `eframe` 和 `egui` 实现第一个原生桌面窗口。底部显示 RustPulse 自身的进程 ID 和版本号。点击「关于」可查看目标架构和界面框架，按 `Esc` 可返回主窗口。欢迎页的波纹是静态装饰，尚未接入系统性能采样。

## 本地运行

在 Windows 上安装 Rust 稳定版（本地验证使用 Rust 1.100.1）、MSVC C++ 构建工具和 Windows SDK。首次构建需要下载依赖。在项目根目录运行以下命令。

```powershell
cargo run --locked
```

窗口默认居中打开，初始大小为 1200 × 800 逻辑像素，最小为 520 × 360。中文显示依赖系统中可用的中文字体。关闭窗口即可退出程序。

## 代码入口

- [src/main.rs](src/main.rs) 负责加载内嵌图标、配置原生窗口并启动 `eframe`。
- [src/app.rs](src/app.rs) 实现 `eframe::App`，管理窗口内的状态和图标纹理。
- [src/ui/](src/ui/) 使用 `egui` 绘制欢迎页、状态栏和关于弹窗。

## 开发检查

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

使用 `cargo build --release --locked` 构建发布版。双击 `target\release\rustpulse.exe` 即可打开窗口，发布版不会额外弹出控制台。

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
