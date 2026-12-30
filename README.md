# RustPulse（系统脉搏）

RustPulse 是一个用 Rust 开发的 Windows 任务管理器。它使用 `sysinfo` 在后台每秒采集一次本机进程和资源数据，用 `egui` 和 `eframe` 显示桌面窗口。

**进程管理和性能监控已接入本机数据**。系统信息页仍标有「示例数据」。采样数据只保留在本机内存中，关闭窗口后清除。进程管理页可以查看详情、定位可执行文件，也可以在确认后强制结束单个进程。

| 页面 | 快捷键 | 可以尝试的操作 |
| --- | --- | --- |
| 进程管理 | `Ctrl+1` | 按 `Ctrl+F` 搜索名称或 PID，点击表头排序。右键打开操作菜单，双击查看详情。按 `Esc` 先关闭菜单或弹窗，再按一次可清除筛选。 |
| 性能监控 | `Ctrl+2` | 切换 CPU、内存、磁盘或网络，选择 15、30 或 60 秒，悬停查看采样点。 |
| 系统信息 | `Ctrl+3` | 预览设备摘要、硬件配置和操作系统信息的示例布局。 |

默认打开进程管理页。点击顶部资源卡片可进入对应的性能图表，返回时保留搜索和排序。点击标题旁的「实时 · 1 秒」可暂停两个页面的显示，再点「已暂停」就能看到最新数据。暂停期间后台仍在采集，只保留最新快照。曲线会在缺少采样的时段断开。

左下角可以切换浅色和深色外观。缩小窗口时，左侧导航自动收为图标，进程列表优先显示名称、PID、CPU 和内存。底栏显示 RustPulse 自身的 PID 和版本号。

## 进程右键菜单

右键点击任意进程行，菜单顶部会显示名称、PID 和状态。即使列表重新排序，菜单仍指向最初选中的实例。

- **查看进程详情** 会显示 CPU、内存、读写速率、父进程 PID、启动时间、运行时长、累计 CPU 时间和可执行文件路径。点击路径旁的复制按钮可复制完整路径。详情随列表刷新，进程退出后保留最后一次读数。
- **打开文件所在位置** 会在 Windows 文件资源管理器中选中对应的可执行文件。也可以从详情窗口打开。
- **结束进程** 会先显示确认框。请核对进程名称和 PID，保存好工作。选择「确认结束」会强制终止该进程，未保存的数据可能丢失。点击「取消」或按 `Esc` 可返回。

RustPulse 会重新核对进程的创建时间，避免 PID 被复用时误操作。RustPulse 自身、Windows 关键进程和身份无法核实的进程不能在这里结束。访问受限时，相应操作会禁用或显示错误原因，程序不会自动申请提权。

## 如何理解读数

- **CPU** 按整机算力折算。例如，8 个逻辑处理器中占满 1 个的进程约为 12.5%。首次采样或新进程出现时，需要等到下一次采样才能计算 CPU 和 I/O 速率。
- **内存** 显示 Windows 进程工作集，以 MiB 或 GiB 计。多个进程可共享内存，各行相加可能与整机已用物理内存不同。
- **读取 I/O 和写入 I/O** 显示进程在两次采样之间的平均读写速率，包含文件、网络和设备等 I/O。顶部磁盘卡片为整机磁盘读写合计，网络卡片为网络接口收发合计。
- **缺失数据** 用 `—` 标识。部分 Windows 受保护进程只能读取名称和 PID 等有限信息。运行状态根据 `sysinfo` 返回值显示，在 Windows 上可能无法识别挂起状态。列表略去 PID 为 0 的系统空闲项。

## 本地运行

在 Windows 上安装 Rust 稳定版（本地验证使用 Rust 1.100.1）、MSVC C++ 构建工具和 Windows SDK。首次构建需要下载依赖。在项目根目录运行以下命令。

```powershell
cargo run --locked
```

窗口默认居中打开，初始大小为 1200 × 800 逻辑像素，最小为 520 × 360。中文显示依赖系统中可用的中文字体。关闭窗口即可退出程序。

## 代码入口

- [src/main.rs](src/main.rs) 负责加载内嵌图标、配置原生窗口并启动 `eframe`。
- [src/app.rs](src/app.rs) 实现 `eframe::App`，协调页面状态、导航和快捷键。
- [src/model.rs](src/model.rs) 定义进程标识、资源指标和采样快照。
- [src/monitor/](src/monitor/) 负责后台线程、进程枚举、速率计算和最新快照交付。
- [src/actions/](src/actions/) 通过 Windows API 核对进程身份、查询可执行文件路径、定位文件和结束进程。
- [src/ui/pages/process_page/controls.rs](src/ui/pages/process_page/controls.rs) 管理进程菜单、详情、结束确认和操作结果提示。
- [src/ui/](src/ui/) 负责侧栏、主题、状态栏及关于弹窗，图标使用 [Phosphor Icons](assets/icons/PHOSPHOR-LICENSE.txt)。
- [src/ui/pages/](src/ui/pages/) 分别管理三个页面，[src/ui/components/](src/ui/components/) 提供资源卡片和图表等共用组件。
- [src/ui/live.rs](src/ui/live.rs) 管理刷新状态和最近 60 秒的资源采样。[src/ui/preview.rs](src/ui/preview.rs) 只保留系统信息页的示例。

## 开发检查

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Windows 测试会创建专用子进程来验证结束操作。测试不会结束开发者正在运行的应用。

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
