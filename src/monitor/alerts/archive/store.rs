//! 持锁后才读写对应版本的历史文件。遇到未知格式或损坏数据时绝不覆盖。
use crate::{
    model::{
        alerts::{Alert, AlertSnapshot, Limits, MAX_ARCHIVED, Metric, Scope, Status},
        process_history::Readings,
    },
    settings,
};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const VERSION: u8 = 1;
pub(super) const FAILED: &str = "提醒历史保存失败，请检查 data 目录权限和磁盘空间";
const LOCKED: &str = "提醒历史正由其他窗口使用，本窗口仅保留实时记录";
const INVALID: &str = "无法读取已有提醒历史，已保留原文件，本窗口仅保留实时记录";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u8,
    events: VecDeque<Arc<Alert>>,
}

#[derive(serde::Serialize)]
struct Export<'a> {
    version: u8,
    events: &'a [Arc<Alert>],
}

pub(super) struct Store {
    file: PathBuf,
    _guard: File,
}

pub(super) struct Loaded {
    pub store: Store,
    pub events: VecDeque<Arc<Alert>>,
    pub fresh: bool,
}

impl Store {
    pub fn open(directory: &Path, create: bool) -> Result<Option<Loaded>, &'static str> {
        let file = directory.join("alerts-v1.json");
        if !create && !file.try_exists().map_err(|_| INVALID)? {
            return Ok(None);
        }
        let guard = settings::lock_file(&file, FAILED, LOCKED)?;
        // 其他窗口可能刚刚启用或关闭保存，获取锁后再次核对。
        let fresh = !file.try_exists().map_err(|_| INVALID)?;
        let events = if fresh {
            if !create {
                return Ok(None);
            }
            VecDeque::new()
        } else {
            let mut data: Saved = settings::read_json(&file, MAX_BYTES).ok_or(INVALID)?;
            if data.version != VERSION
                || data.events.len() > MAX_ARCHIVED
                || !data.events.iter().all(|e| valid(e))
            {
                return Err(INVALID);
            }
            for event in &mut data.events {
                if event.status == Status::Active {
                    Arc::make_mut(event).status = Status::Stopped;
                }
            }
            data.events
                .make_contiguous()
                .sort_by_key(|e| std::cmp::Reverse(e.trigger.wall_at));
            data.events
        };
        Ok(Some(Loaded {
            store: Self {
                file,
                _guard: guard,
            },
            events,
            fresh,
        }))
    }

    pub fn write(&self, events: &[Arc<Alert>]) -> Result<(), &'static str> {
        let bytes = serde_json::to_vec(&Export {
            version: VERSION,
            events,
        })
        .map_err(|_| FAILED)?;
        if bytes.len() as u64 > MAX_BYTES || events.len() > MAX_ARCHIVED {
            return Err("提醒历史过大，已保留上次保存的内容");
        }
        settings::replace(&self.file, &bytes).map_err(|_| FAILED)
    }

    pub fn remove(&self) -> Result<(), &'static str> {
        match fs::remove_file(&self.file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("未能清除提醒历史，请检查文件权限"),
        }
    }
}

fn valid(event: &Alert) -> bool {
    let name = |s: &str| !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control);
    let readings = |r: Readings| {
        [r.cpu_percent, r.read_bytes_sec, r.write_bytes_sec]
            .into_iter()
            .flatten()
            .all(|n| n.is_finite() && n >= 0.0)
    };
    let point = |p: &AlertSnapshot| {
        let metric = event.metric;
        if !p.value.is_finite()
            || p.value < event.limit
            || !readings(p.readings)
            || !metric
                .reading(p.readings)
                .is_some_and(|v| (v - p.value).abs() <= v * 1e-10)
        {
            return false;
        }
        match event.scope {
            Scope::Single => p.members == 1 && p.top.is_empty(),
            Scope::Group => {
                p.members >= 2
                    && p.top.len() == p.members.min(5)
                    && p.top.iter().enumerate().all(|(i, m)| {
                        m.key.pid != 0
                            && name(&m.name)
                            && readings(m.readings)
                            && metric.reading(m.readings).is_some()
                            && !p.top[..i].iter().any(|prev| prev.key.pid == m.key.pid)
                    })
            }
        }
    };
    let max = match event.metric {
        Metric::Cpu => f64::from(*Limits::CPU_RANGE.end()),
        Metric::Memory => f64::from(*Limits::MEMORY_RANGE.end()),
    };
    event.key.pid != 0
        && event.key.started.is_some()
        && name(&event.name)
        && event.origin.valid_at(event.trigger.wall_at)
        && (1.0..=max).contains(&event.limit)
        && event.limit.fract() == 0.0
        && Limits::SECONDS_RANGE.contains(&event.seconds)
        && event.duration.as_secs() >= u64::from(event.seconds)
        && (event.scope == Scope::Group || event.status != Status::GroupEnded)
        && point(&event.trigger)
        && point(&event.peak)
        && event.trigger.value <= event.peak.value
}
