# RustPulse 开发指南

[返回首页](../README.md) · [开发检查](#开发检查) · [提交与版本](#提交与版本) · [自动发布](#自动发布) · [代码入口](#代码入口) · [标志与图标](#标志与图标)

RustPulse 使用 `sysinfo` 和 Windows API 每秒采集一次本机进程、资源和网络连接数据，用 `egui` 和 `eframe` 显示桌面窗口。

## 本地运行

在 Windows 上安装 Rust 稳定版（本地验证使用 Rust 1.100.1）、MSVC C++ 构建工具和 Windows SDK。首次构建需要下载依赖。在项目根目录运行以下命令。

```powershell
cargo run --locked
```

窗口默认居中打开，初始大小为 1200 × 800 逻辑像素，最小为 520 × 360。中文显示依赖系统中可用的中文字体。关闭窗口即可退出程序。

## 开发检查

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Windows 测试会创建专用子进程来验证结束操作、启动及退出时间、父 PID 和兼容模式追踪，不会结束开发者正在运行的应用。在可查询本机 WMI 的环境里，可用 `cargo test lifecycle -- --include-ignored` 额外比对 WMI 和进程句柄的创建时间。网络测试在本机回环地址上使用系统分配的临时端口，核对 TCP 监听、连接两端和 UDP 绑定的所属进程以及关闭后的变化。

`cargo test --locked -- alerts::archive:: alerts::statistics:: app::tests::alerts::history::` 使用临时目录验证提醒历史保存与恢复、容量和日期边界、写入失败、多窗口互斥、清空和关闭，并检查跨日统计、同名应用分组、排序、日期与峰值回溯、小窗口交互及规则编辑。

`cargo test --locked -- monitor::alerts::tests::quiet:: settings::quiet_tests:: app::tests::alerts::quiet::` 检查同名应用跨 PID 冷却、限时静音到期、静音重叠、配置兼容、失败提示和各入口的交互。用上面的统计与归档测试一并覆盖预览、分类与旧记录回读。

`cargo test --release update::` 在临时目录测试便携版替换、启动失败回退和数据保留。需要验证真实的 GitHub 接口及下载时，运行 `cargo test --release live_github_release -- --ignored --nocapture`。该测试仅下载并校验，不安装。

在仓库根目录运行 `cargo build --release --locked` 构建发布版。Windows MSVC 目标通过 [Cargo 配置](../.cargo/config.toml) 启用 `+crt-static`。只需分发 `target\release\rustpulse.exe`，双击即可打开窗口，发布版不会额外弹出控制台。

## 提交与版本

每次提交都使用一个新版本，并在[更新日志](../CHANGELOG.md)中写明改动。新克隆的仓库需要先查看 [Git 钩子](../.githooks)，再在仓库根目录执行一次以下命令。

```powershell
git config --local core.hooksPath .githooks
git config --local push.followTags true
```

1. 递增 `Cargo.toml` 中的版本号。修复、文档或小改动递增补丁号，新增功能递增次版本号，不兼容的改动递增主版本号。
2. 运行 `cargo check` 同步 `Cargo.lock`。在 `CHANGELOG.md` 顶部添加 `## vX.Y.Z - YYYY-MM-DD` 和至少一条以 `- ` 开头的中文说明。
3. 将改动和上述三个文件一起暂存。提交标题使用 `vX.Y.Z 简短说明`，例如 `v0.1.1 补充 Windows 构建说明`。
4. 钩子会检查暂存内容，提交成功后创建同名附注标签。用 `git tag --points-at HEAD` 核对标签。
5. 每次提交后用 `git push --atomic --follow-tags origin HEAD` 一并推送当前分支和附注标签，随后核对远端提交。钩子只负责本地校验和打标签。

## 自动发布

推送新的 `vX.Y.Z` 标签后，[GitHub Actions](https://github.com/duhaitao784-cmyk/rustpulse/actions/workflows/release.yml) 自动构建并发布对应版本。仅推送分支不会发布。沿用上面的提交流程即可，无需配置个人令牌。

1. [构建脚本](../tools/build-portable.ps1) 在 Windows 上核对标签、包版本和更新日志，使用锁定的依赖编译 x64 MSVC 发布版。脚本会运行设置、提醒降噪、提醒历史与统计、日报和离线更新测试，并检查 EXE 版本和动态运行库依赖。
2. [发布任务](../.github/workflows/release.yml) 复核远端标签，使用本次更新日志生成中文说明，向 [Releases](https://github.com/duhaitao784-cmyk/rustpulse/releases) 添加 `rustpulse.exe` 和更新清单 `rustpulse-update.json`，并核对两个附件的 SHA-256。只有这个任务有仓库写权限。首页的[下载链接](https://github.com/duhaitao784-cmyk/rustpulse/releases/latest/download/rustpulse.exe)始终使用相同的附件名。

从 v0.17.0 起，客户端先查看 `/releases/latest` 指向的正式版标签。发现更高版本时，才读取该标签下的更新清单。清单包含 `tag`、`file`、`size`（字节）和 `sha256`，程序自行构造固定版本的附件地址。用户只需下载 EXE，无需保存清单或提供 GitHub 令牌。

**本地验证** 在仓库根目录用 PowerShell 7.3 或更高版本运行 `./tools/build-portable.ps1 -Tag v0.16.0`，将示例标签换成当前版本。输出位于 `target\x86_64-pc-windows-msvc\release`，仅在本地构建和检查。

**失败重试** 在 Actions 中打开对应记录，选择「Re-run all jobs」。如果没有运行记录，打开[发布工作流](https://github.com/duhaitao784-cmyk/rustpulse/actions/workflows/release.yml)，选择「Run workflow」，保留 `main` 分支并填写已推送的标签（从 `v0.16.0` 起）。构建使用该标签对应的代码和更新日志。

已发布且附件齐全的版本会跳过，补跑旧版本不会替换最新版。若有同名草稿、预发布版或缺少附件的 Release，请先检查该记录。需要修改代码时按正常流程提交新版本，保留原标签。

## 代码入口

- [src/ui/about.rs](../src/ui/about.rs) 显示版本和更新进度。[src/update/](../src/update/) 从本仓库最新正式版读取 `rustpulse.exe` 的大小和 SHA-256，按固定版本地址下载。重启前核对 x64 架构、产品名称、版本和磁盘文件校验值。新版等待旧进程退出后，再清理内容匹配的备份并加载日报和提醒历史。
- [src/main.rs](../src/main.rs) 负责加载内嵌图标、配置原生窗口并启动 `eframe`。
- [src/app.rs](../src/app.rs) 实现 `eframe::App`，协调页面状态、导航和快捷键。
- [src/model.rs](../src/model.rs) 定义进程标识、资源指标和采样快照。
- [src/model/history.rs](../src/model/history.rs) 分别选出 CPU 和内存占用前 5 名，并按单调时钟淘汰过期记录。
- [src/model/process_group.rs](../src/model/process_group.rs) 为实时进程树和历史采样提供相同的父链、断环和自底向上汇总规则，按指标分别累计有效成员数。
- [src/model/process_history.rs](../src/model/process_history.rs) 按 PID 和完整启动时间查找单进程读数。每帧按已断环的进程树迭代生成深度优先序号，子树起点与成员数确定当时的成员范围。仅为当帧有后代且能核实身份的进程额外保存子树合计。相邻帧复用未变化的名称和身份，旧帧可独立释放。与整机曲线共用采样时间、暂停补齐和 10 分钟淘汰规则。
- [summary.rs](../src/model/process_history/summary.rs) 汇总单个实例的有效读数，按连续采样的实际间隔估算读写总量。[resources.rs](../src/ui/pages/lifecycle_page/resources.rs) 为当前查看的追踪记录缓存摘要，身份或缓存边界变化时重新计算。
- [src/model/alerts.rs](../src/model/alerts.rs) 定义两套阈值与提醒记录。[src/monitor/alerts.rs](../src/monitor/alerts.rs) 在合并采样之前，按进程实例、检测范围和资源分别计时。[groups.rs](../src/monitor/alerts/groups.rs) 复用历史帧中的子树合计与深度优先序，按指标排除重复的嵌套提醒。
- [应用规则](../src/model/alerts/applications.rs) 按检测范围与小写完整进程名建立索引，进程组以组根名称查询。检测器和界面共享只读索引。自定义阈值覆盖对应范围的整套全局阈值，仅静音和仅冷却条目动态沿用全局阈值。更新设置时，逐个实例比较每项生效阈值和持续时间，只结束受影响的计时。
- [通知降噪](../src/model/alerts/quiet.rs) 在触发时依次判断主动静音、限时静音、冷却，保留原编号与快照。被抑制的事件不进入后台通知批次，不共享通知回执。界面从累计事件数中扣除累计抑制数后计算未读。旧记录没有 `origin.quiet` 时按 `origin.muted` 区分主动静音与正常提醒。
- 检测器按小写进程名、范围和指标保存上次放行时的 `Instant`，只跟踪启用了冷却的应用。静音和冷却期间的新事件不更新起点。预览按近 7 个自然日的留存记录从早到晚重放，排除主动与限时静音，使用触发时间戳和同一冷却边界。预览不访问实时冷却计时器。
- 提醒从第一帧超限开始保留峰值，触发和峰值同帧时共享一份 `AlertSnapshot`。快照包含原始采样时刻、本地时间、有效读数、成员数和至多五个成员，不引用整帧。需要组排行时，`Frame::top_members_by_group` 按深度优先序倒序合并候选，每帧每个指标至多计算一次。
- [提醒归档模型](../src/model/alerts/archive.rs) 按触发日期保留 30 天、最多 5,000 条。检测器直接收录每条结束事件，实时列表仍只保留最近 100 条结束事件。历史页和文件写入共用合并逻辑，按触发时间倒序合入活动事件。清空时记录已触发的最大编号，持续中的旧提醒结束后不会重新入库。
- [提醒统计](../src/model/alerts/statistics.rs) 与历史筛选共用触发日期范围，按日汇总 CPU 和内存提醒次数。完整名称转小写后用于应用去重，单进程与进程组分别累计。排序使用原始时长，每项峰值保留对应提醒的共享引用，等值时优先选最近触发的一条。
- [历史线程](../src/monitor/alerts/archive.rs) 与采集线程分离。未开启时阻塞等待指令，开启后按 5 秒间隔合并变化，活动事件每分钟更新，换日清理过期记录。退出时先停止采集，再等待最终保存。检测器锁内仅取出当前记录及共享引用，排序、序列化和读写在锁外完成。
- [历史文件](../src/monitor/alerts/archive/store.rs) 以 `data\alerts-v1.json` 是否存在判断启动时是否加载，持独立文件锁后校验版本、大小、阈值和快照，复用 [settings.rs](../src/settings.rs) 的原子替换。跳过运行期编号、单调时钟和通知回执，载入时将未结束的提醒标记为「监控结束」。恢复记录不进入检测器计时、通知和未读统计。
- [src/desktop/win.rs](../src/desktop/win.rs) 在独立线程发送 Windows 后台提醒。[src/settings.rs](../src/settings.rs) 读取、校验和保存提醒规则。单进程字段沿用旧键名，进程组的五个字段以 `group_` 开头。旧配置缺少整组字段时使用默认关闭的组规则。可选的 `applications` 字段是单行 JSON 数组，和全局设置一起校验、原子替换。重复的名称与范围组合、无效名称及越界阈值都会使整份设置无效。
- 应用规则的 `cooldown_minutes` 默认为 0，上限为 1440。可选的 `snoozes` 数组按名称和范围保存 UTC 截止时间。加载和写入时排除已到期的条目，静音至退出的条目只在内存中存在。快捷操作用 `save_quiet` 重新读取已保存的设置，只合并所选条目，避免写入本次临时应用的其他阈值。
- [src/monitor/](../src/monitor/) 负责后台线程、进程枚举、速率计算和采样交付。窗口来不及刷新时，后台仅保留一份完整快照和最近 10 分钟的性能记录。
- [src/model/network.rs](../src/model/network.rs) 定义网络连接和状态。[src/monitor/network/win.rs](../src/monitor/network/win.rs) 读取 Windows 的 IPv4、IPv6 连接表和所属 PID。
- [src/model/system.rs](../src/model/system.rs) 定义设备配置。[src/monitor/system.rs](../src/monitor/system.rs) 按需采集系统信息，[Windows 实现](../src/monitor/system/win.rs) 补充系统版本、内存、DXGI 显卡和系统盘信息。
- [src/actions/](../src/actions/) 通过 Windows API 核对进程身份、查询可执行文件路径、定位文件和结束进程。
- [src/ui/pages/process_page/list.rs](../src/ui/pages/process_page/list.rs) 管理视图、排序和筛选。[tree.rs](../src/ui/pages/process_page/tree.rs) 管理树形行和折叠状态。[usage.rs](../src/ui/pages/process_page/usage.rs) 格式化合计和部分读数标记，在筛选前按整列完整读数计算 CPU 和内存色条的比例。[name.rs](../src/ui/pages/process_page/name.rs) 绘制分支连线、箭头、名称和成员数。
- [toolbar.rs](../src/ui/pages/process_page/toolbar.rs) 提供行距切换和历史曲线入口。[process_page.rs](../src/ui/pages/process_page.rs) 在行高变化时按首行位置恢复滚动，按钮和 `Ctrl+H` 共用同一套单进程与整组历史选择逻辑。
- [src/ui/pages/process_page/controls.rs](../src/ui/pages/process_page/controls.rs) 管理进程菜单、详情、结束确认和操作结果提示。
- [controls/history.rs](../src/ui/pages/process_page/controls/history.rs) 为选中的进程回填历史并追加新采样。[scope.rs](../src/ui/pages/process_page/controls/history/scope.rs) 切换单进程与整组视图，[series.rs](../src/ui/pages/process_page/controls/history/series.rs) 计算统计值和纵轴范围，[plot.rs](../src/ui/pages/process_page/controls/history/plot.rs) 按同一时间轴绘制资源曲线、进程数和悬停读数。
- [replay.rs](../src/ui/pages/process_page/controls/history/replay.rs) 从追踪、提醒或整机回溯排行打开只读快照，按原进程标识提取曲线并标注选中时刻。历史入口不查询当前 PID 的操作权限。
- [进程组回溯](../src/ui/pages/process_page/controls/history/review.rs) 通过共享帧保留弹窗对应的时间段，按指标定位峰值，在选点时展开该帧成员，按实例提取成员曲线。[成员排行](../src/ui/pages/process_page/controls/history/ranking.rs) 仅绘制可见行，使用成员自身读数和当帧已知合计计算占比。
- [src/ui/pages/performance_page/](../src/ui/pages/performance_page/) 绘制逻辑处理器网格、内存详情和双向速率曲线，共用时间轴与悬停读数。
- [src/ui/pages/performance_page/review.rs](../src/ui/pages/performance_page/review.rs) 管理历史时刻与实时视图切换。[timeline.rs](../src/ui/pages/performance_page/review/timeline.rs) 处理曲线选点与峰值定位，[ranking.rs](../src/ui/pages/performance_page/review/ranking.rs) 绘制两张进程排行。
- [src/ui/](../src/ui/) 负责侧栏、主题、状态栏及关于弹窗。
- [src/settings/appearance.rs](../src/settings/appearance.rs) 读写 `data\appearance.ini`。启动时在首帧绘制前恢复 `ThemePreference`，切换外观时保存 `light`、`dark` 或 `system`。系统配色变化和窗口退出不会回写文件。
- [src/ui/pages/](../src/ui/pages/) 分别管理七个页面，[src/ui/components/](../src/ui/components/) 提供搜索框、概览、图表和弹窗等共用组件。
- [src/model/daily.rs](../src/model/daily.rs) 定义每日汇总和排序规则。[src/monitor/daily.rs](../src/monitor/daily.rs) 负责采样间隔和切日，[bucket.rs](../src/monitor/daily/bucket.rs) 累计进程与同名程序的消耗，[store.rs](../src/monitor/daily/store.rs) 管理可选的本机日报。[src/ui/pages/daily_page.rs](../src/ui/pages/daily_page.rs) 管理双榜、搜索与详情。
- [src/model/lifecycle.rs](../src/model/lifecycle.rs) 定义进程实例和时间记录。[src/monitor/lifecycle/](../src/monitor/lifecycle/) 负责快照核对、时间补查和父进程匹配。[src/ui/pages/lifecycle_page.rs](../src/ui/pages/lifecycle_page.rs) 管理追踪列表、搜索和详情导航。
- [src/ui/pages/alerts_page.rs](../src/ui/pages/alerts_page.rs) 展示最高占用和计时状态，[alerts_page/](../src/ui/pages/alerts_page/) 管理提醒记录、应用内提示及设置弹窗。[应用规则编辑器](../src/ui/pages/alerts_page/editor/applications.rs) 供设置页与进程菜单共用，草稿确认前不改动检测器。
- [快捷静音](../src/ui/pages/alerts_page/quiet.rs) 供浮窗、记录和排行共用，并管理尚未到期的条目。[冷却设置](../src/ui/pages/alerts_page/editor/applications/cooldown.rs) 在草稿中预览时长变化。[降噪统计](../src/ui/pages/alerts_page/history/analysis/breakdown.rs) 允许按触发原因查看相应的提醒。
- [提醒历史](../src/ui/pages/alerts_page/history.rs) 按触发日期、进程名或 PID、指标、范围和通知状态筛选，虚拟滚动只绘制可见行。历史记录与实时记录共用快照窗口。跨会话快照没有 `Instant`，不会定位到本次运行的进程或成员曲线。
- [统计分析](../src/ui/pages/alerts_page/history/analysis.rs) 仅在打开统计页时汇总同一份筛选结果。历史与活动记录没有变化时复用结果。切换排序只重排已有汇总。[趋势图](../src/ui/pages/alerts_page/history/analysis/chart.rs) 和[应用排行](../src/ui/pages/alerts_page/history/analysis/ranking.rs) 按日期或完整名称与检测范围进一步筛选，返回时保留原有条件。
- [提醒详情](../src/ui/pages/alerts_page/details.rs) 按本次运行的提醒 ID 更新，使用原始进程实例与采样时刻进入曲线。[复制报告](../src/ui/pages/alerts_page/details/report.rs) 直接读取两份提醒快照，不依赖实时列表、当前规则或曲线缓存。
- [src/ui/pages/network_page/](../src/ui/pages/network_page/) 负责将连接关联到同一轮采样的进程，处理查询、筛选、排序、连接列表与详情面板。
- [src/ui/pages/system_page.rs](../src/ui/pages/system_page.rs) 管理配置刷新、设备摘要和运行时间，[details.rs](../src/ui/pages/system_page/details.rs) 绘制硬件和操作系统详情。
- [src/ui/live.rs](../src/ui/live.rs) 管理刷新状态、最近 10 分钟的资源采样和按时间查找采样点。

## 标志与图标

[RustPulse 标志](../assets/icons/rustpulse.svg)把负载曲线嵌入首字母「R」，橙色方点表示最新一次采样。[七个页面、性能回溯和设备信息的图标](../assets/icons/pages/)也用方点标出关键位置。[src/ui/brand.rs](../src/ui/brand.rs) 分别为图形和采样点着色，以适应浅色和深色背景。搜索、暂停等通用操作使用 [Phosphor Icons](../assets/icons/PHOSPHOR-LICENSE.txt)。

仓库已包含导出的 PNG 和 ICO。Windows 构建时，[build.rs](../build.rs) 调用资源编译器将 16 至 256 像素的 11 种图标嵌入可执行文件。仅在修改 SVG 后需要安装 Node.js 并运行以下命令重新导出。

```powershell
npm install --prefix target/brand-studio --ignore-scripts --no-fund --no-audit @resvg/resvg-js@2.6.2
node tools/render-icons.cjs
```
