use super::{Duration, Observation, SystemTime};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Default)]
pub(super) struct Scanner(Option<System>);

impl Scanner {
    pub fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    pub fn scan(&mut self) -> Option<Vec<Observation>> {
        if self.0.is_none() {
            self.0 = System::new().ok();
        }
        let system = self.0.as_mut()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let rows = system
            .processes()
            .values()
            .filter(|p| p.pid().as_u32() != 0)
            .map(|p| Observation {
                pid: p.pid().as_u32(),
                parent: p.parent().map_or(0, |id| id.as_u32()),
                name: p.name().to_string_lossy().into_owned(),
                sequence: None,
                started: (p.start_time() != 0)
                    .then(|| {
                        SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(p.start_time()))
                    })
                    .flatten(),
            })
            .collect();
        Some(rows)
    }
}

// 非 Windows 平台只有快照，退出时间始终按观测值标记。
pub(super) struct Clock {
    pub created: SystemTime,
}

impl Clock {
    pub fn capture(_: u32) -> Option<Self> {
        None
    }
    pub fn finished(&self) -> bool {
        false
    }
    pub fn exited(&self) -> Option<SystemTime> {
        None
    }
}
