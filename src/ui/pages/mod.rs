mod alerts_page;
mod daily_page;
mod lifecycle_page;
mod network_page;
mod performance_page;
mod process_page;
mod system_page;

pub use alerts_page::AlertsPage;
pub use daily_page::DailyPage;
pub use lifecycle_page::LifecyclePage;
pub use network_page::NetworkPage;
pub use performance_page::PerformancePage;
pub use process_page::{ProcessPage, Replay};
pub use system_page::SystemPage;

/// 各个页面只传递原采样的身份和定位点，回溯不查找或操作当前同号进程。
pub struct ReplayRequest {
    pub key: crate::model::ProcessKey,
    pub scope: crate::model::process_group::Scope,
    pub name: String,
    pub metric: crate::model::alerts::Metric,
    pub at: Option<std::time::Instant>,
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub enum Page {
    #[default]
    Processes,
    Performance,
    System,
    Network,
    Alerts,
    Lifecycle,
    Daily,
}

impl Page {
    pub const ALL: [Self; 7] = [
        Self::Processes,
        Self::Performance,
        Self::System,
        Self::Network,
        Self::Alerts,
        Self::Lifecycle,
        Self::Daily,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Processes => "进程管理",
            Self::Performance => "性能监控",
            Self::System => "系统信息",
            Self::Network => "网络连接",
            Self::Alerts => "资源提醒",
            Self::Lifecycle => "进程追踪",
            Self::Daily => "资源排行",
        }
    }
}
