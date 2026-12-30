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
pub use process_page::ProcessPage;
pub use system_page::SystemPage;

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
