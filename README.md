# RustPulse（系统脉搏）

RustPulse 是一个面向 Windows 的轻量级任务管理器项目，计划提供进程管理、实时性能监控和系统信息查看功能。

当前版本提供三个可交互的页面。**页面上的进程、资源曲线和设备信息均为静态示例**，尚未接入系统采样，也不会操作本机进程。底栏显示 RustPulse 自身的实际进程 ID 和版本号。

| 页面 | 快捷键 | 可以尝试的操作 |
| --- | --- | --- |
| 进程管理 | `Ctrl+1` | 按 `Ctrl+F` 搜索名称或 PID，按 `Esc` 清除筛选。点击表头排序，点击行选中进程。 |
| 性能监控 | `Ctrl+2` | 切换 CPU、内存、磁盘或网络，选择 15、30 或 60 秒，悬停查看采样点。 |
| 系统信息 | `Ctrl+3` | 查看设备摘要、硬件配置和操作系统信息。 |

默认打开进程管理页。点击顶部资源卡片可直接进入对应的性能图表，返回时保留搜索和排序。左下角可以切换浅色和深色外观。缩小窗口时，左侧导航自动收为图标，进程列表优先显示名称、PID、CPU 和内存。

## 本地运行

在 Windows 上安装 Rust 稳定版（本地验证使用 Rust 1.100.1）、MSVC C++ 构建工具和 Windows SDK。首次构建需要下载依赖。在项目根目录运行以下命令。

```powershell
cargo run --locked
```

窗口默认居中打开，初始大小为 1200 × 800 逻辑像素，最小为 520 × 360。中文显示依赖系统中可用的中文字体。关闭窗口即可退出程序。

## 代码入口

- [src/main.rs](src/main.rs) 负责加载内嵌图标、配置原生窗口并启动 `eframe`。
- [src/app.rs](src/app.rs) 实现 `eframe::App`，协调页面状态、导航和快捷键。
- [src/ui/](src/ui/) 负责侧栏、主题、状态栏及关于弹窗，图标使用 [Phosphor Icons](assets/icons/PHOSPHOR-LICENSE.txt)。
- [src/ui/pages/](src/ui/pages/) 分别管理三个页面，[src/ui/components/](src/ui/components/) 提供资源卡片和图表等共用组件。
- [src/ui/preview.rs](src/ui/preview.rs) 集中保存静态示例，便于后续接入采集模块。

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
4. 钩子会检查暂存内容，提交成功后创建同名附注标签。用 `git tag --points-at HEAD` 核对标签。
5. 每次提交后用 `git push --atomic --follow-tags origin HEAD` 一并推送当前分支和附注标签，随后核对远端提交。钩子只负责本地校验和打标签。
