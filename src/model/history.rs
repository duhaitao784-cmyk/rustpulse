use super::{Process, ProcessKey, Sample};
#[cfg(test)]
mod tests;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub const WINDOW: Duration = Duration::from_secs(10 * 60);
pub const LIMIT: usize = 5;

/// 保留采样时的身份和读数。启动时间未知的进程仍可入榜，但不能跳转到实例曲线。
#[derive(Debug)]
pub struct RankedProcess {
    pub name: Box<str>,
    pub key: ProcessKey,
    pub cpu_percent: Option<f32>,
    pub memory_bytes: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Rankings {
    pub cpu: Vec<RankedProcess>,
    pub memory: Vec<RankedProcess>,
}

impl Rankings {
    pub fn capture(processes: &[Process]) -> Self {
        Self {
            cpu: top(processes, |p| valid_cpu(p.cpu_percent)),
            memory: top(processes, |p| p.memory_bytes),
        }
    }
}

fn valid_cpu(value: Option<f32>) -> Option<f32> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

// 每轮只维护五个候选引用，最终入榜才复制名称。同值时小 PID 在前。
fn top<T: PartialOrd>(
    processes: &[Process],
    read: impl Fn(&Process) -> Option<T>,
) -> Vec<RankedProcess> {
    let mut best: Vec<(&Process, T)> = Vec::with_capacity(LIMIT);
    for process in processes {
        let Some(value) = read(process) else { continue };
        let index = best.partition_point(|(other, score)| {
            *score > value || (*score == value && other.key.pid < process.key.pid)
        });
        if index < LIMIT {
            if best.len() == LIMIT {
                best.pop();
            }
            best.insert(index, (process, value));
        }
    }
    best.into_iter()
        .map(|(p, _)| RankedProcess {
            name: p.name.as_str().into(),
            key: p.key,
            cpu_percent: valid_cpu(p.cpu_percent),
            memory_bytes: p.memory_bytes,
        })
        .collect()
}

/// 保留时间边界上的样本。以单调时钟计算，避免系统校时影响历史顺序。
pub fn expire(history: &mut VecDeque<Sample>, now: Instant) {
    while history
        .front()
        .is_some_and(|old| now.saturating_duration_since(old.at) > WINDOW)
    {
        history.pop_front();
    }
}

pub fn record(history: &mut VecDeque<Sample>, sample: Sample) {
    expire(history, sample.at);
    history.push_back(sample);
}
