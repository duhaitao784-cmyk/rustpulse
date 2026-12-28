mod performance_page;
mod process_page;
mod system_page;

pub use performance_page::PerformancePage;
pub use process_page::ProcessPage;
pub use system_page::system_page;

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub enum Page {
    #[default]
    Processes,
    Performance,
    System,
}

impl Page {
    pub const ALL: [Self; 3] = [Self::Processes, Self::Performance, Self::System];

    pub fn title(self) -> &'static str {
        match self {
            Self::Processes => "进程管理",
            Self::Performance => "性能监控",
            Self::System => "系统信息",
        }
    }
}
