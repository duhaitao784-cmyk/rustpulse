//! 回溯只读取已缓存的历史，窗口打开后不再追加实时采样。
use super::{Dialog, History, Intent, Metric, Source, Theme, WINDOW};
use crate::{
    model::{alerts, process_history},
    ui::{LiveView, pages::ReplayRequest},
};
use std::time::Instant;

pub struct Replay {
    request: ReplayRequest,
    history: History,
}

impl Replay {
    pub fn new(request: ReplayRequest, live: &LiveView, until: Option<Instant>) -> Self {
        let mut history = History {
            scope: request.scope,
            samples: process_history::snapshot(&live.history, request.key, until),
            metric: match request.metric {
                alerts::Metric::Cpu => Metric::Cpu,
                alerts::Metric::Memory => Metric::Memory,
            },
            seconds: WINDOW.as_secs(),
            ..Default::default()
        };
        history.retain_frames(live, until);
        // 短命进程可能只有一个工作集读数，此时还无法计算 CPU 占比。
        if request.at.is_none()
            && history
                .samples
                .iter()
                .all(|s| s.readings.cpu_percent.is_none())
            && history
                .samples
                .iter()
                .any(|s| s.readings.memory_bytes.is_some())
        {
            history.metric = Metric::Memory;
        }
        Self { request, history }
    }

    pub fn show(&mut self, ctx: &egui::Context, t: Theme) -> bool {
        let dialog = Dialog {
            key: self.request.key,
            name: &self.request.name,
            status: ("只读快照", t.blue),
            source: Source::Replay {
                mark: self.request.at,
            },
        };
        matches!(dialog.show(ctx, t, &mut self.history), Some(Intent::Close))
    }
}

impl History {
    // 回溯默认展开全部有效区间，按 15 秒取整，保证大小窗口的 3 或 5 个刻度都是整秒。
    pub(super) fn plot_seconds(&self, replay: bool) -> u64 {
        if replay
            && self.seconds == WINDOW.as_secs()
            && let (Some(first), Some(last)) = (self.samples.first(), self.samples.last())
        {
            let span = last.at.duration_since(first.at);
            return (span.as_secs_f64() / 15.0).ceil().max(1.0) as u64 * 15;
        }
        self.seconds
    }

    pub(super) fn replay_hint(&self, mark: Option<Instant>) -> String {
        let window = self.window();
        let (Some(first), Some(last)) = (window.first(), window.last()) else {
            return "最近 10 分钟没有此进程的采样，历史可能已过期".into();
        };
        if let Some(at) = mark {
            if let Some(sample) = window.iter().find(|s| s.at == at) {
                let value = self.metric.reading(sample, self.scope).formatted();
                return format!(
                    "选中时刻  {}  ·  {}  {value}",
                    sample.time,
                    self.metric.label()
                );
            }
            return if self.samples.iter().any(|s| s.at == at) {
                "选中时刻在区间外，切到「全部」查看".into()
            } else {
                "原时刻已过期或缺少采样，显示现有读数".into()
            };
        }
        format!(
            "采样区间  {} – {}  ·  {} 次",
            first.time,
            last.time,
            window.len()
        )
    }
}
