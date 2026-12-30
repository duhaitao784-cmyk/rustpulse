mod alerts_page;
mod network_page;
mod performance_page;
mod process_page;
mod system_page;

pub use alerts_page::AlertsPage;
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
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::Processes,
        Self::Performance,
        Self::System,
        Self::Network,
        Self::Alerts,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Processes => "进程管理",
            Self::Performance => "性能监控",
            Self::System => "系统信息",
            Self::Network => "网络连接",
            Self::Alerts => "资源提醒",
        }
    }
}
