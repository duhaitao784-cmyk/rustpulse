//! 设备配置只在首次打开系统页和手动刷新时读取，不写入每秒的资源历史。
#[derive(Debug, Default)]
pub struct SystemInfo {
    pub collected_at: String,
    pub host: Option<String>,
    pub device: Option<String>,
    pub cpu: Option<String>,
    pub physical_cores: Option<usize>,
    pub logical_cpus: Option<usize>,
    pub installed_bytes: Option<u64>,
    pub usable_bytes: Option<u64>,
    pub graphics: Vec<GraphicsCard>,
    pub board: Option<String>,
    pub bios: Option<String>,
    pub drive: SystemDrive,
    pub os: Option<String>,
    pub version: Option<String>,
    pub build: Option<String>,
    pub arch: String,
    pub boot_time: Option<u64>,
}

#[derive(Debug)]
pub struct GraphicsCard {
    pub name: String,
    pub dedicated_bytes: Option<u64>,
}

#[derive(Debug, Default)]
pub struct SystemDrive {
    pub mount: Option<String>,
    pub model: Option<String>,
    pub bus: Option<&'static str>,
    pub medium: Option<&'static str>,
    pub file_system: Option<String>,
    pub volume_bytes: Option<u64>,
}
