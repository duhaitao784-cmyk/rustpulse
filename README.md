# RustPulse（系统脉搏）

RustPulse 是一个用 Rust 开发的 Windows 任务管理器。它使用 `sysinfo` 在后台每秒采集一次本机进程和资源数据，用 `egui` 和 `eframe` 显示桌面窗口。

**进程管理、性能监控和系统信息均使用本机数据。** 进程管理页可以查看详情、定位可执行文件，也可以在确认后强制结束单个进程。采样和设备配置只保留在本机内存中，关闭窗口后清除。

| 页面 | 快捷键 | 可以尝试的操作 |
| --- | --- | --- |
| 进程管理 | `Ctrl+1` | 按 `Ctrl+F` 搜索名称或 PID，点击表头排序。右键打开操作菜单，双击查看详情。按 `Esc` 先关闭菜单或弹窗，再按一次可清除筛选。 |
| 性能监控 | `Ctrl+2` | 查看每个逻辑处理器的负载、内存详情、磁盘读写和网络上下行曲线。 |
| 系统信息 | `Ctrl+3` | 查看设备型号、硬件配置、Windows 版本、上次启动时间和系统运行时间。点击「刷新配置」重新读取本机信息。 |

默认打开进程管理页。点击顶部资源卡片可进入对应的性能图表，返回时保留搜索和排序。点击标题旁的「实时 · 1 秒」可暂停两个页面的显示，再点「已暂停」就能看到最新数据。暂停期间后台仍在采集，只保留最新快照。曲线会在缺少采样的时段断开。

左下角可以切换浅色和深色外观。缩小窗口时，左侧导航自动收为图标，进程列表优先显示名称、PID、CPU 和内存。底栏显示 RustPulse 自身的 PID 和版本号。

## 进程右键菜单

右键点击任意进程行，菜单顶部会显示名称、PID 和状态。即使列表重新排序，菜单仍指向最初选中的实例。

- **查看进程详情** 会显示 CPU、内存、读写速率、父进程 PID、启动时间、运行时长、累计 CPU 时间和可执行文件路径。点击路径旁的复制按钮可复制完整路径。详情随列表刷新，进程退出后保留最后一次读数。
- **打开文件所在位置** 会在 Windows 文件资源管理器中选中对应的可执行文件。也可以从详情窗口打开。
- **结束进程** 会先显示确认框。请核对进程名称和 PID，保存好工作。选择「确认结束」会强制终止该进程，未保存的数据可能丢失。点击「取消」或按 `Esc` 可返回。

RustPulse 会重新核对进程的创建时间，避免 PID 被复用时误操作。RustPulse 自身、Windows 关键进程和身份无法核实的进程不能在这里结束。访问受限时，相应操作会禁用或显示错误原因，程序不会自动申请提权。

## 性能监控

按 `Ctrl+2` 进入性能监控，点击顶部卡片切换资源。主图默认显示最近 60 秒，可改为 15 秒或 30 秒。鼠标移到曲线上可以查看当时的采样时间和读数。当前值取自最新一次采样，平均值和峰值只统计所选时间段内的有效读数。

- **CPU** 主图默认展示整机使用率。每个逻辑处理器都有自己的百分比和小曲线，纵轴统一为 0% 至 100%。点击小图放大对应的曲线，再点一次或点击「查看总体」即可返回。处理器较多时可以在网格内滚动。
- **内存** 显示物理内存总量、已使用量和可用量。Windows 还会显示已提交内存及上限、提交峰值、系统缓存、分页池和非分页池。已提交量表示系统已承诺提供的虚拟内存，可能高于物理内存容量。悬停在详情行上可查看说明。相关字段见 [Windows 内存性能计数器](https://learn.microsoft.com/zh-cn/windows/win32/api/psapi/ns-psapi-performance_information)。
- **磁盘** 分别汇总本机各磁盘的读取和写入速率，只统计能取得有效计数器的设备。单位为字节每秒，如 KB/s、MB/s。
- **网络** 分别汇总各网络接口的接收（下载）和发送（上传）速率，以比特每秒为单位，如 Kbps、Mbps。统计可能包含局域网及虚拟接口的流量。

磁盘和网络的两张图各自调整纵轴，悬停时会同时标出同一时刻的两项读数。比较速率大小时请看数值和单位。顶部卡片显示两个方向的合计值。第一次采样、设备刚接入或计数器重置时，尚无有效差值的方向显示为 `—`。

## 系统信息

按 `Ctrl+3` 首次进入时，RustPulse 会在后台读取配置。切换页面会保留结果，接入新设备后可以点击右上角的「刷新配置」。运行时间按秒更新，不受进程和性能页暂停显示的影响。

- **设备与硬件** 显示计算机名、厂商和型号、处理器、物理核心数、逻辑处理器数、内存、显卡、主板、BIOS 和系统磁盘。多块显卡分别列出。鼠标悬停在被截断的长型号上可查看全文。
- **物理内存** 分别显示已安装容量和系统可用总量。后者是性能监控页计算使用率时采用的总容量。固件及驱动预留的内存可能使两个数字不同。详见 [Windows 已安装内存查询说明](https://learn.microsoft.com/zh-cn/windows/win32/api/sysinfoapi/nf-sysinfoapi-getphysicallyinstalledsystemmemory)。
- **操作系统** 显示 Windows 版本、版本号、内部版本及更新修订号、体系结构、系统分区、上次启动时间和当前 UTC 偏移。系统分区按 Windows 所在卷显示盘符、文件系统和分区容量。
- **运行时间** 从本次系统启动起计算。超过一天后显示天数，后面依次为时、分、秒。上次启动时间按本机时区显示。

个别硬件或驱动可能不提供某些字段，缺失值显示为 `—`，可用数据继续显示。窗口较窄时，两栏改为上下排列，可以向下滚动查看全部信息。

## 如何理解进程读数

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
- [src/model/system.rs](src/model/system.rs) 定义设备配置。[src/monitor/system.rs](src/monitor/system.rs) 按需采集系统信息，[Windows 实现](src/monitor/system/win.rs) 补充系统版本、内存、DXGI 显卡和系统盘信息。
- [src/actions/](src/actions/) 通过 Windows API 核对进程身份、查询可执行文件路径、定位文件和结束进程。
- [src/ui/pages/process_page/controls.rs](src/ui/pages/process_page/controls.rs) 管理进程菜单、详情、结束确认和操作结果提示。
- [src/ui/pages/performance_page/](src/ui/pages/performance_page/) 绘制逻辑处理器网格、内存详情和双向速率曲线，共用时间轴与悬停读数。
- [src/ui/](src/ui/) 负责侧栏、主题、状态栏及关于弹窗，图标使用 [Phosphor Icons](assets/icons/PHOSPHOR-LICENSE.txt)。
- [src/ui/pages/](src/ui/pages/) 分别管理三个页面，[src/ui/components/](src/ui/components/) 提供资源卡片和图表等共用组件。
- [src/ui/pages/system_page.rs](src/ui/pages/system_page.rs) 管理配置刷新、设备摘要和运行时间，[details.rs](src/ui/pages/system_page/details.rs) 绘制硬件和操作系统详情。
- [src/ui/live.rs](src/ui/live.rs) 管理刷新状态和最近 60 秒的资源采样。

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
