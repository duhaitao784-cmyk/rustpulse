mod ranking;
mod timeline;

use crate::{
    model::Sample,
    ui::{
        LiveView,
        components::{Resource, action, icon, page_title, row},
        theme::{Theme, strong},
    },
};
use egui::{Align2, FontId, Key, Modifiers, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::Instant;

pub(super) fn entry(ui: &Ui, t: Theme, top: Rect, live: &LiveView) -> Option<Instant> {
    let latest = live.history.back()?;
    let p = ui.painter();
    if top.width() >= 720.0 {
        let at = top.right_center() - vec2(265.0, 0.0);
        let hint = p.text(
            at,
            Align2::RIGHT_CENTER,
            "点击曲线查看进程排行",
            FontId::proportional(13.0),
            t.secondary,
        );
        icon(
            p,
            hint.left_center() - vec2(14.0, 0.0),
            icons::CURSOR_CLICK,
            17.0,
            t.muted,
        );
    }
    if top.width() >= 500.0 && live.error.is_none() {
        p.text(
            top.right_center() - vec2(130.0, 0.0),
            Align2::RIGHT_CENTER,
            format!("采样于 {}", latest.local_time),
            FontId::proportional(13.0),
            t.muted,
        );
    }
    button(ui, t, top, false).then_some(latest.at)
}

fn button(ui: &Ui, t: Theme, top: Rect, back: bool) -> bool {
    let rect = Rect::from_center_size(top.right_center() - vec2(55.0, 0.0), vec2(110.0, 34.0));
    let (glyph, label, hint) = if back {
        (icons::BROADCAST, "返回实时", "返回实时曲线并恢复刷新  Esc")
    } else {
        (
            icons::CLOCK_COUNTER_CLOCKWISE,
            "历史回溯",
            "查看最近 10 分钟的采样和进程排行",
        )
    };
    let click = action(ui, rect, ("review", back)).on_hover_text(hint);
    let alpha = if click.hovered() || click.has_focus() {
        0.23
    } else {
        0.13
    };
    ui.painter()
        .rect_filled(rect, 8, t.accent.gamma_multiply(alpha));
    icon(
        ui.painter(),
        rect.left_center() + vec2(21.0, 0.0),
        glyph,
        19.0,
        t.accent,
    );
    ui.painter().text(
        rect.center() + vec2(11.0, 0.0),
        Align2::CENTER_CENTER,
        label,
        strong(14.0),
        t.accent,
    );
    click.clicked()
}

/// 时间点独立于队列索引。后台新样本到达时不改变正在查看的时刻。
pub(super) struct Review {
    at: Instant,
    resource: Resource,
    processor: Option<usize>,
    expired: bool,
}

impl Review {
    pub fn new(at: Instant, resource: Resource, processor: Option<usize>) -> Self {
        Self {
            at,
            resource,
            processor,
            expired: false,
        }
    }

    fn select(&mut self, ui: &Ui, at: Instant) {
        self.at = at;
        self.expired = false;
        ui.ctx().request_repaint();
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme, live: &LiveView, shortcuts: bool) -> bool {
        let Some(first) = live.history.front() else {
            return true;
        };
        let mut index = live
            .history
            .binary_search_by_key(&self.at, |s| s.at)
            .unwrap_or_else(|_| {
                self.at = first.at;
                self.expired = true;
                0
            });
        if shortcuts {
            let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            if pressed(Key::Escape) {
                return true;
            }
            if pressed(Key::ArrowLeft) && index > 0 {
                index -= 1;
                self.select(ui, live.history[index].at);
            } else if pressed(Key::ArrowRight) && index + 1 < live.history.len() {
                index += 1;
                self.select(ui, live.history[index].at);
            }
        }
        let (top, title) = page_title(ui, "性能回溯", t);
        if button(ui, t, top, true) {
            return true;
        }
        let mut controls = top;
        controls.max.x -= 126.0;
        self.step_controls(ui, t, controls, live, index);
        let compact = top.width() < 654.0;
        let status = if self.expired {
            "原采样已过期，显示最早记录".to_owned()
        } else if live.error.is_some() {
            "采集异常，显示已记录的数据".to_owned()
        } else if live.paused {
            "已暂停刷新，返回实时后继续".to_owned()
        } else {
            format!("最近 10 分钟  ·  {} 个采样点", live.history.len())
        };
        let at = if compact {
            row(ui, 24.0).left_center()
        } else {
            title.right_center() + vec2(20.0, 0.0)
        };
        let color = if self.expired || live.error.is_some() || live.paused {
            t.amber
        } else {
            t.muted
        };
        icon(
            ui.painter(),
            at + vec2(9.0, 0.0),
            icons::CLOCK_COUNTER_CLOCKWISE,
            17.0,
            color,
        );
        ui.painter().text(
            at + vec2(24.0, 0.0),
            Align2::LEFT_CENTER,
            status,
            FontId::proportional(13.0),
            color,
        );

        let gap = if compact { 10.0 } else { 16.0 };
        ui.add_space(gap);
        let side_by_side = ui.available_width() >= 800.0;
        let height = ui.available_height() - gap - 2.0;
        let chart_height = if side_by_side {
            (height * 0.47).clamp(268.0, 410.0)
        } else {
            270.0
        };
        // 最小窗口首屏也保留整条时间轴，向下滚动可逐个查看两个榜单。
        let chart = row(
            ui,
            chart_height.min((ui.available_height() - 2.0).max(188.0)),
        );
        self.timeline(ui, t, chart, live);
        ui.add_space(gap);
        let (cpu, memory) = if side_by_side {
            let both = row(ui, (height - chart_height).max(284.0));
            let mid = both.center().x;
            (
                Rect::from_min_max(both.min, pos2(mid - 8.0, both.bottom())),
                Rect::from_min_max(pos2(mid + 8.0, both.top()), both.max),
            )
        } else {
            let cpu = row(ui, 292.0);
            ui.add_space(gap);
            (cpu, row(ui, 292.0))
        };
        let sample = self.sample(live);
        ranking::show(ui, t, cpu, sample, Resource::Cpu);
        ranking::show(ui, t, memory, sample, Resource::Memory);
        false
    }

    fn sample<'a>(&self, live: &'a LiveView) -> &'a Sample {
        let i = live.history.partition_point(|s| s.at < self.at);
        &live.history[i]
    }

    fn step_controls(&mut self, ui: &Ui, t: Theme, rect: Rect, live: &LiveView, index: usize) {
        let p = ui.painter();
        let center = rect.right_center() - vec2(78.0, 0.0);
        p.rect_filled(
            Rect::from_center_size(center, vec2(156.0, 34.0)),
            8,
            t.panel,
        );
        for (dir, glyph, tip, next) in [
            (
                -1.0,
                icons::CARET_LEFT,
                "上一个采样点  ←",
                index.checked_sub(1),
            ),
            (1.0, icons::CARET_RIGHT, "下一个采样点  →", Some(index + 1)),
        ] {
            let at = center + vec2(dir * 60.0, 0.0);
            let target = next.and_then(|i| live.history.get(i));
            let color = if let Some(next) = target {
                let hit = Rect::from_center_size(at, vec2(31.0, 30.0));
                let click = action(ui, hit, ("step", glyph)).on_hover_text(tip);
                if click.clicked() {
                    self.select(ui, next.at);
                }
                if click.hovered() || click.has_focus() {
                    p.rect_filled(hit, 7, t.surface);
                    t.accent
                } else {
                    t.secondary
                }
            } else {
                t.line
            };
            icon(p, at, glyph, 17.0, color);
        }
        p.text(
            center,
            Align2::CENTER_CENTER,
            &self.sample(live).local_time,
            strong(17.0),
            t.fg,
        );
    }
}
