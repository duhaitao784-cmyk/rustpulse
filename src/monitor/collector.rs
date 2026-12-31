use super::Reading;
use crate::model::{
    Metrics, Process, ProcessKey, ProcessState, Sample, Snapshot, process_history::Frame,
};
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
    physical_cores: Option<usize>,
    disks: Option<Disks>,
    networks: Option<Networks>,
    last_at: Option<Instant>,
    processes: HashMap<ProcessKey, Counters>,
    last_frame: Option<Frame>,
    disk_bytes: HashMap<PathBuf, [u64; 2]>,
    network_bytes: HashMap<OsString, [u64; 2]>,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: System::new()?,
            physical_cores: System::physical_core_count().ok().filter(|&n| n > 0),
            // 某项硬件不可用时，其余指标和进程列表仍可正常刷新。
            disks: Disks::new().ok(),
            networks: Networks::new().ok(),
            last_at: None,
            processes: HashMap::new(),
            last_frame: None,
            disk_bytes: HashMap::new(),
            network_bytes: HashMap::new(),
        })
    }

    pub fn sample(&mut self) -> Reading {
        self.system.refresh_cpu_usage();
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let network = super::network::sample();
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
        let wall_at = chrono::Local::now().fixed_offset();
        let local_time = wall_at.format("%H:%M:%S").to_string();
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

        let usage = |percent: f32| {
            (elapsed.is_some() && percent.is_finite() && cores > 0)
                .then(|| percent.clamp(0.0, 100.0))
        };
        let [disk_read_mb_sec, disk_write_mb_sec] = self.disk_rates(elapsed);
        let [download_mbps, upload_mbps] = self.network_rates(elapsed);
        let metrics = Metrics {
            cpu_percent: usage(self.system.global_cpu_usage()),
            logical_cpus: self
                .system
                .cpus()
                .iter()
                .map(|cpu| usage(cpu.usage()))
                .collect(),
            cpu_model: self
                .system
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_owned())
                .unwrap_or_default(),
            physical_cores: self.physical_cores,
            memory: super::memory::sample(&self.system),
            disk_read_mb_sec,
            disk_write_mb_sec,
            download_mbps,
            upload_mbps,
        };
        let process_history = match &self.last_frame {
            Some(frame) => frame.capture_next(&processes),
            None => Frame::capture(&processes),
        };
        self.last_frame = Some(process_history.clone());
        Ok(Snapshot {
            wall_at,
            network,
            sample: Sample {
                at,
                local_time,
                metrics,
                rankings: crate::model::history::Rankings::capture(&processes),
                process_history,
            },
            processes,
        })
    }

    fn disk_rates(&mut self, elapsed: Option<f64>) -> [Option<f32>; 2] {
        let Some(disks) = &mut self.disks else {
            return [None; 2];
        };
        disks.refresh_specifics(true, DiskRefreshKind::nothing().with_io_usage());
        let totals = disks.iter().filter_map(|disk| {
            let io = disk.usage();
            let bytes = [io.total_read_bytes, io.total_written_bytes];
            (bytes != [0, 0]).then(|| (disk.mount_point().to_owned(), bytes))
        });
        device_rates(&mut self.disk_bytes, totals, elapsed)
            .map(|rate| rate.map(|bytes| bytes / 1_000_000.0))
    }

    fn network_rates(&mut self, elapsed: Option<f64>) -> [Option<f32>; 2] {
        let Some(networks) = &mut self.networks else {
            return [None; 2];
        };
        networks.refresh(true);
        let totals = networks.iter().map(|(name, data)| {
            (
                name.clone(),
                [data.total_received(), data.total_transmitted()],
            )
        });
        device_rates(&mut self.network_bytes, totals, elapsed)
            .map(|rate| rate.map(|bytes| bytes * 8.0 / 1_000_000.0))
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

// 分别对读取和写入（或接收和发送）求差。新设备、计数器重置和缺失数据
// 不会制造尖峰，也不会让另一个方向的有效速率丢失。
fn device_rates<K: Hash + Eq>(
    previous: &mut HashMap<K, [u64; 2]>,
    totals: impl Iterator<Item = (K, [u64; 2])>,
    elapsed: Option<f64>,
) -> [Option<f32>; 2] {
    let old = std::mem::replace(previous, totals.collect());
    let Some(seconds) = elapsed.filter(|s| s.is_finite() && *s > 0.0) else {
        return [None; 2];
    };
    std::array::from_fn(|i| {
        let delta = previous
            .iter()
            .filter_map(|(key, value)| value[i].checked_sub(old.get(key)?[i]))
            .reduce(u64::saturating_add)?;
        Some((delta as f64 / seconds) as f32)
    })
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
            |totals: &[(u8, [u64; 2])]| device_rates(&mut old, totals.iter().copied(), Some(2.0));
        assert_eq!(tick(&[(1, [500, 100])]), [None, None]);
        assert_eq!(
            tick(&[(1, [700, 200]), (2, [100_000, 150])]),
            [Some(100.0), Some(50.0)]
        );
        assert_eq!(
            tick(&[(1, [100, 300]), (2, [100_500, 350])]),
            [Some(250.0), Some(150.0)]
        );
        assert_eq!(tick(&[(1, [100, 50])]), [Some(0.0), None]);
        assert_eq!(tick(&[]), [None, None]);
    }

    #[test]
    fn directional_rates_are_independent_and_use_elapsed_time() {
        let mut old = HashMap::new();
        let mut tick = |bytes, seconds| device_rates(&mut old, [(1, bytes)].into_iter(), seconds);
        assert_eq!(tick([10, 20], None), [None, None]);
        assert_eq!(tick([510, 270], Some(0.5)), [Some(1000.0), Some(500.0)]);
        assert_eq!(tick([1000, 400], Some(0.0)), [None, None]);
        assert_eq!(tick([0, 500], Some(2.0)), [None, Some(50.0)]);
    }

    #[test]
    #[cfg(windows)]
    fn snapshot_links_a_live_child_to_its_creator() {
        let (mut child, key) = crate::actions::tests::controlled_child();
        let snapshot = Collector::new().unwrap().sample().unwrap();
        let process = snapshot.processes.iter().find(|p| p.key == key).unwrap();
        assert_eq!(process.parent_pid, Some(std::process::id()));
        assert!(child.wait().unwrap().success());
        let parent = crate::actions::tests::actual_key(std::process::id());
        let members = snapshot.sample.process_history.members(parent);
        let row = members.iter().find(|m| m.key == key).unwrap();
        assert_eq!(row.name.as_ref(), process.name);
        assert_eq!(row.readings.memory_bytes, process.memory_bytes);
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
        let memory = first.sample.metrics.memory.unwrap();
        assert_eq!(
            memory.total_bytes,
            memory.used_bytes() + memory.available_bytes
        );
        assert!((0.0..=100.0).contains(&memory.percent()));
        #[cfg(windows)]
        {
            let d = memory.details.expect("应能读取 Windows 内存性能计数器");
            assert!(d.committed > 0 && d.commit_limit > 0 && d.commit_peak >= d.committed);
        }
        assert!(!first.sample.metrics.logical_cpus.is_empty());
        assert!(
            first
                .sample
                .metrics
                .logical_cpus
                .iter()
                .all(Option::is_none)
        );
        assert_eq!(first.sample.metrics.disk_read_mb_sec, None);
        assert_eq!(first.sample.metrics.upload_mbps, None);
        std::thread::sleep(super::super::INTERVAL);
        let second = source.sample().unwrap();
        let updated = second.processes.iter().find(|p| p.key == me.key).unwrap();
        assert!((0.0..=100.0).contains(&updated.cpu_percent.unwrap()));
        assert!(updated.read_bytes_sec.is_some() && updated.write_bytes_sec.is_some());
        let metrics = &second.sample.metrics;
        assert!((0.0..=100.0).contains(&metrics.cpu_percent.unwrap()));
        assert_eq!(metrics.logical_cpus.len(), source.system.cpus().len());
        assert!(
            metrics
                .logical_cpus
                .iter()
                .all(|v| v.is_some_and(|n| (0.0..=100.0).contains(&n)))
        );
    }
}
