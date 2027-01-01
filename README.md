# <img src="assets/icons/rustpulse.png" width="32" height="32" alt=""> RustPulse（系统脉搏）

轻量级 Windows 任务管理器。实时查看资源占用，回看最近 10 分钟的性能变化，追踪已退出的进程。

**[下载绿色便携版（Windows x64）](https://github.com/duhaitao784-cmyk/rustpulse/releases/latest/download/rustpulse.exe)** · [所有版本](https://github.com/duhaitao784-cmyk/rustpulse/releases) · [使用指南](docs/usage.md) · [更新日志](CHANGELOG.md)

双击 `rustpulse.exe` 即可运行，无需安装。要带走已保存的设置、提醒历史和日报，退出后一起复制 EXE 和同目录下的 [`data` 文件夹](docs/usage.md#绿色便携版)。

在「关于」中点击[检查更新](docs/usage.md#检查更新)，可直接下载并重启升级。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/process-dark.png">
  <img src="docs/images/process-light.png" alt="RustPulse 进程管理界面，展示近 30 秒的资源趋势、峰值和各进程的 CPU 与内存占用（示例数据）">
</picture>

## 常用操作

- **占用很高的程序已经退出了？** 按 `Ctrl+6`，选择「已退出」，点开记录后选择[查看性能历史](docs/usage.md#已退出进程性能回溯)，回看最近 10 分钟内的采样。
- **一个程序的内存一直在涨吗？** 在进程列表中选中它，按 `Ctrl+H` 打开[历史曲线](docs/usage.md#单进程性能历史)，点「内存」和「10 分钟」，查看工作集曲线和变化量。
- **浏览器一共用了多少内存？** 按 `Ctrl+1`，切到[进程树](docs/usage.md#进程树)，右键点击主进程，选择[查看进程组历史](docs/usage.md#进程组性能历史)，对照内存曲线和进程数变化。
- **峰值时哪个子进程占用最多？** 在进程组历史中选择指标，点击[定位峰值](docs/usage.md#进程组峰值回溯与成员排行)。单击排行中的成员，可回看它当时的曲线，即使它已经退出。
- **浏览器的多个进程合计占用过高时能提醒我吗？** 按 `Ctrl+5`，打开「提醒设置」→「进程组」，开启 [CPU 或内存提醒](docs/usage.md#进程组资源超限提醒)。单击提醒记录可回看触发时的整组曲线。
- **编译时经常收到提醒？** 右键编译器进程，选择「设置应用提醒」。可以[单独提高阈值或加入静音名单](docs/usage.md#按应用自定义提醒规则与静音名单)，静音后仍能查看超限记录和峰值快照。
- **同一应用反复提醒？** 在提醒浮窗点「静音」可安静一段时间。也可以在高频应用排行点「规则」→「仅冷却」，[预览近 7 天能少收到多少提醒](docs/usage.md#资源提醒智能降噪与限时静音)。
- **收到提醒时不在电脑旁，曲线已经过期了？** 按 `Ctrl+5`，点击记录右侧的「快照」，[对比触发和峰值时的读数](docs/usage.md#提醒快照与峰值回溯)，查看当时占用最高的五个成员，还可以复制报告。
- **重启后想查昨天哪款应用超限了？** 按 `Ctrl+5`，在「提醒历史」中[开启本地保存](docs/usage.md#资源提醒历史保存与跨重启回溯)。以后可按日期、进程名或 PID 查找最近 30 天的提醒，最多保留 5,000 条。
- **最近一周哪个应用最常超限？** 按 `Ctrl+5` →「提醒历史」→「统计分析」，选择「近 7 天」查看[每日趋势与高频应用排行](docs/usage.md#资源提醒统计与高频应用排行)。点击峰值可直接查看那次提醒的快照。
- **刚才电脑卡了一下？** 按 `Ctrl+2`，点击性能曲线上的峰值，查看当时的 CPU 和内存占用排行。
- **谁占用了 8080 端口？** 按 `Ctrl+4`，在「本地端口」中输入 `8080`，查看对应的进程。
- **程序什么时候退出的？** 按 `Ctrl+6`，选择「已退出」，搜索进程名即可查看退出时间和父进程。

<details>
<summary>开发与贡献</summary>

在 Windows 上安装 Rust、MSVC 构建工具和 Windows SDK 后，运行 `cargo run --locked`。构建、测试和代码结构见[开发指南](docs/development.md)。

## 提交与版本

修复、文档或小改动递增补丁号，新增功能递增次版本号，不兼容的改动递增主版本号。详见[提交步骤与标签规则](docs/development.md#提交与版本)。

</details>
