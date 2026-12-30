use super::Reading;
use crate::model::{Metrics, Process, ProcessKey, ProcessState, Sample, Snapshot};
use std::{collections::HashMap, ffi::OsString, hash::Hash, path::PathBuf, time::Instant};
use sysinfo::{
    DiskRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessStatus,
    ProcessesToUpdate, System,
};

#[derive(Clone, Copy)]
struct Counters {
    cpu_ms: u64,
    read: u64,
    written: u64,
}

pub(super) struct Collector {
    system: System,
    disks: Option<Disks>,
    networks: Option<Networks>,
    last_at: Option<Instant>,
    processes: HashMap<ProcessKey, Counters>,
    disk_bytes: HashMap<PathBuf, u64>,
    network_bytes: HashMap<OsString, u64>,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: System::new()?,
            // 某项硬件不可用时，其余指标和进程列表仍可正常刷新。
            disks: Disks::new().ok(),
            networks: Networks::new().ok(),
            last_at: None,
            processes: HashMap::new(),
            disk_bytes: HashMap::new(),
            network_bytes: HashMap::new(),
        })
    }

    pub fn sample(&mut self) -> Reading {
        self.system.refresh_cpu_usage();
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let count = self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_cpu()
                .with_memory()
                .with_disk_usage(),
        );
        if count == 0 {
            return Err("暂时无法读取进程列表，正在重试");
        }

        let at = Instant::now();
        let local_time = chrono::Local::now().format("%H:%M:%S").to_string();
        let elapsed = self
            .last_at
            .replace(at)
            .map(|last| at.duration_since(last).as_secs_f64())
            .filter(|&s| s > 0.0);
        let cores = self.system.cpus().len();
        let mut next = HashMap::with_capacity(count);
        let mut processes = Vec::with_capacity(count);
        for p in self.system.processes().values() {
            let pid = p.pid().as_u32();
            if pid == 0 {
                // Windows 的空闲时间占位项不是用户进程。
                continue;
            }
            let key = crate::actions::process_key(pid, p.start_time());
            let io = p.disk_usage();
            let current = Counters {
                cpu_ms: p.accumulated_cpu_time(),
                read: io.total_read_bytes,
                written: io.total_written_bytes,
            };
            let previous = self.processes.get(&key);
            let rate =
                |total: u64, old: u64| Some((total.checked_sub(old)? as f64 / elapsed?) as f32);
            processes.push(Process {
                key,
                name: p.name().to_string_lossy().into_owned(),
                parent_pid: p.parent().map(|pid| pid.as_u32()),
                run_seconds: p.run_time(),
                cpu_ms: current.cpu_ms,
                state: match p.status() {
                    ProcessStatus::Run => ProcessState::Running,
                    ProcessStatus::Sleep | ProcessStatus::Idle => ProcessState::Sleeping,
                    ProcessStatus::Suspended => ProcessState::Suspended,
                    ProcessStatus::Stop | ProcessStatus::Dead | ProcessStatus::Zombie => {
                        ProcessState::Stopped
                    }
                    _ => ProcessState::Unknown,
                },
                cpu_percent: previous
                    .and_then(|old| cpu_percent(current.cpu_ms, old.cpu_ms, elapsed?, cores)),
                memory_bytes: (p.memory() > 0).then(|| p.memory()),
                read_bytes_sec: previous.and_then(|old| rate(current.read, old.read)),
                write_bytes_sec: previous.and_then(|old| rate(current.written, old.written)),
            });
            // 无权限读取启动时间的进程不参与差分，避免把缺失值解释成零。
            if key.started.is_some() {
                next.insert(key, current);
            }
        }
        self.processes = next;

        let total = self.system.total_memory();
        let cpu = self.system.global_cpu_usage();
        let metrics = Metrics {
            cpu_percent: (elapsed.is_some() && cores > 0 && cpu.is_finite())
                .then(|| cpu.clamp(0.0, 100.0)),
            memory_percent: (total > 0)
                .then(|| self.system.used_memory() as f32 / total as f32 * 100.0),
            disk_mb_sec: self.disks.as_mut().and_then(|disks| {
                disks.refresh_specifics(true, DiskRefreshKind::nothing().with_io_usage());
                let totals = disks.iter().filter_map(|disk| {
                    let io = disk.usage();
                    let bytes = io.total_read_bytes.checked_add(io.total_written_bytes)?;
                    (bytes > 0).then(|| (disk.mount_point().to_owned(), bytes))
                });
                device_rate(&mut self.disk_bytes, totals, elapsed).map(|v| v / 1_000_000.0)
            }),
            network_mbps: self.networks.as_mut().and_then(|networks| {
                networks.refresh(true);
                let totals = networks.iter().filter_map(|(name, data)| {
                    Some((
                        name.clone(),
                        data.total_received()
                            .checked_add(data.total_transmitted())?,
                    ))
                });
                device_rate(&mut self.network_bytes, totals, elapsed).map(|v| v * 8.0 / 1_000_000.0)
            }),
        };
        Ok(Snapshot {
            sample: Sample {
                at,
                local_time,
                metrics,
            },
            processes,
        })
    }
}

// 累计 CPU 毫秒除以同一段时间的整机可用 CPU 毫秒。单个满载核心只占 1/N。
fn cpu_percent(current: u64, old: u64, elapsed: f64, cores: usize) -> Option<f32> {
    if cores == 0 || elapsed <= 0.0 {
        return None;
    }
    let percent = current.checked_sub(old)? as f64 / (elapsed * 10.0 * cores as f64);
    Some(percent.clamp(0.0, 100.0) as f32)
}

// 仅对两次采样中都存在的设备求差，忽略新接入设备的历史流量和重置的计数器。
fn device_rate<K: Hash + Eq>(
    previous: &mut HashMap<K, u64>,
    totals: impl Iterator<Item = (K, u64)>,
    elapsed: Option<f64>,
) -> Option<f32> {
    let current: HashMap<_, _> = totals.collect();
    let old = std::mem::replace(previous, current);
    let bytes = previous
        .iter()
        .filter_map(|(key, value)| value.checked_sub(*old.get(key)?))
        .reduce(u64::saturating_add)?;
    Some((bytes as f64 / elapsed?) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_uses_real_elapsed_time_and_logical_cpu_count() {
        assert_eq!(cpu_percent(2_100, 100, 2.0, 4), Some(25.0));
        assert_eq!(cpu_percent(8_050, 0, 1.0, 8), Some(100.0));
        assert_eq!(cpu_percent(0, 10, 1.0, 1), None);
        assert_eq!(cpu_percent(10, 0, 0.0, 1), None);
        assert_eq!(cpu_percent(10, 0, 1.0, 0), None);
    }

    #[test]
    fn device_changes_do_not_create_spikes() {
        let mut old = HashMap::new();
        let mut tick =
            |totals: &[(u8, u64)]| device_rate(&mut old, totals.iter().copied(), Some(2.0));
        assert_eq!(tick(&[(1, 500)]), None);
        assert_eq!(tick(&[(1, 700), (2, 100_000)]), Some(100.0));
        assert_eq!(tick(&[(1, 100), (2, 100_500)]), Some(250.0));
        assert_eq!(tick(&[(1, 100)]), Some(0.0));
        assert_eq!(tick(&[]), None);
    }

    #[test]
    fn samples_real_processes_and_warms_up_rates() {
        let mut source = Collector::new().unwrap();
        let first = source.sample().unwrap();
        let me = first
            .processes
            .iter()
            .find(|p| p.key.pid == std::process::id())
            .unwrap();
        assert!(!me.name.is_empty() && me.memory_bytes.is_some());
        assert!(
            me.cpu_percent.is_none() && me.read_bytes_sec.is_none() && me.write_bytes_sec.is_none()
        );
        assert!(first.sample.metrics.cpu_percent.is_none());
        assert!(first.sample.metrics.memory_percent.is_some());
        std::thread::sleep(super::super::INTERVAL);
        let second = source.sample().unwrap();
        let updated = second.processes.iter().find(|p| p.key == me.key).unwrap();
        assert!((0.0..=100.0).contains(&updated.cpu_percent.unwrap()));
        assert!(updated.read_bytes_sec.is_some() && updated.write_bytes_sec.is_some());
        assert!((0.0..=100.0).contains(&second.sample.metrics.cpu_percent.unwrap()));
    }
}
