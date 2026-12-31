//! 选点时定格弹窗时间轴。只给当前查看的时刻展开成员，不为每条父链保存完整名单。
use super::{
    Dialog, History, Intent, Metric, Point, ProcessKey, Scope, Source, Theme, WINDOW, ranking,
};
use crate::{
    model::process_history::{Frame, Member},
    ui::LiveView,
};
use egui::{Context, Key, Modifiers, Ui};
use std::time::Instant;

pub(super) struct Recorded {
    at: Instant,
    time: String,
    frame: Frame,
}

pub(super) struct Review {
    pub at: Instant,
    pub(super) metric: Metric,
    pub(super) rows: Vec<Member>,
    pub(super) reset_scroll: bool,
    original: (Metric, u64),
    detail: Option<Box<Detail>>,
}

struct Detail {
    member: Member,
    history: History,
}

pub(super) fn peak(window: &[Point], metric: Metric) -> Option<Instant> {
    window
        .iter()
        .filter_map(|s| Some((s.at, metric.reading(s, Scope::Group).value?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(at, _)| at)
}

fn sort(rows: &mut [Member], metric: Metric) {
    // 已校验的读数非负，缺失项排在有效的零之后。同值按 PID 升序。
    let value = |p: &Member| metric.value(p.readings).unwrap_or(-1.0);
    rows.sort_unstable_by(|a, b| {
        value(b)
            .total_cmp(&value(a))
            .then(a.key.pid.cmp(&b.key.pid))
    });
}

impl History {
    /// 帧只复制共享句柄。按原来快照的截止时间取值，不受实时队列淘汰和后续 PID 复用影响。
    pub(super) fn retain_frames(&mut self, live: &LiveView, until: Option<Instant>) {
        let last = self.frames.back().map(|f| f.at);
        let start = live.history.partition_point(|s| Some(s.at) <= last);
        self.frames.extend(
            live.history
                .range(start..)
                .take_while(|s| until.is_none_or(|end| s.at <= end))
                .map(|s| Recorded {
                    at: s.at,
                    time: s.local_time.clone(),
                    frame: s.process_history.clone(),
                }),
        );
        if let Some(end) = self.frames.back().map(|s| s.at) {
            let stale = self
                .frames
                .partition_point(|s| end.duration_since(s.at) > WINDOW);
            self.frames.drain(..stale);
        }
    }

    pub(super) fn select(&mut self, ctx: &Context, key: ProcessKey, at: Instant) {
        if let Some(r) = &mut self.review
            && r.at == at
        {
            if r.metric != self.metric {
                sort(&mut r.rows, self.metric);
                r.metric = self.metric;
                r.reset_scroll = true;
                ctx.request_repaint();
            }
            return;
        }
        let Ok(i) = self.frames.binary_search_by_key(&at, |f| f.at) else {
            return;
        };
        let mut rows = self.frames[i].frame.members(key);
        sort(&mut rows, self.metric);
        let original = self
            .review
            .as_ref()
            .map_or((self.metric, self.seconds), |r| r.original);
        self.review = Some(Review {
            at,
            metric: self.metric,
            rows,
            original,
            reset_scroll: true,
            detail: None,
        });
        ctx.request_repaint();
    }

    pub(super) fn back_to_curve(&mut self) -> bool {
        let Some(r) = self.review.take() else {
            return false;
        };
        (self.metric, self.seconds) = r.original;
        true
    }

    /// 切换指标保留时刻。缩短范围时，落在左界外的选点移到区间内第一帧。
    pub(super) fn navigate(&mut self, ctx: &Context, key: ProcessKey) {
        let Some(r) = &self.review else { return };
        let window = self.window();
        let mut index = window.partition_point(|s| s.at < r.at);
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::ArrowLeft) {
            index = index.saturating_sub(1);
        } else if pressed(Key::ArrowRight) && index + 1 < window.len() {
            index += 1;
        }
        if let Some(s) = window.get(index) {
            self.select(ctx, key, s.at);
        }
    }

    pub(super) fn table(&mut self, ui: &mut Ui, t: Theme, height: f32, root: ProcessKey) {
        let Some(r) = &mut self.review else { return };
        let Some(point) = self.samples.iter().find(|s| s.at == r.at) else {
            return;
        };
        if let Some(member) = ranking::show(ui, t, height, point, root, r) {
            let samples = self
                .frames
                .iter()
                .filter_map(|f| f.frame.sample_point(member.key, f.at, &f.time))
                .collect();
            let history = History {
                samples,
                metric: r.metric,
                seconds: WINDOW.as_secs(),
                ..Default::default()
            };
            r.detail = Some(Box::new(Detail { member, history }));
            ui.ctx().request_repaint();
        }
    }
}

impl Review {
    pub(super) fn showing_detail(&mut self, ctx: &Context, t: Theme) -> bool {
        let Some(detail) = &mut self.detail else {
            return false;
        };
        let dialog = Dialog {
            key: detail.member.key,
            name: &detail.member.name,
            status: ("只读快照", t.blue),
            source: Source::Member { at: self.at },
        };
        if matches!(
            dialog.draw(ctx, t, &mut detail.history),
            Some(Intent::Close)
        ) {
            self.detail = None;
            ctx.request_repaint();
        }
        true
    }
}
