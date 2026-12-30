use super::{
    components::{action, icon, page_title},
    theme::Theme,
};
use crate::{
    model::{Metrics, Sample, history},
    monitor::INTERVAL,
};
use egui::{Align2, FontId, Rect, Ui, vec2};
use egui_phosphor::regular as icons;
use std::{collections::VecDeque, time::Instant};

/// 相邻读数超过这个间隔时断开曲线，也不将中间的空档吸附到任一端。
pub(super) const MAX_GAP_SECONDS: f32 = crate::model::MAX_SAMPLE_GAP.as_secs_f32();

#[derive(Default)]
pub struct LiveView {
    pub history: VecDeque<Sample>,
    pub error: Option<&'static str>,
    pub paused: bool,
}

impl LiveView {
    pub fn push(&mut self, sample: Sample) {
        self.error = None;
        history::record(&mut self.history, sample);
    }

    pub fn latest(&self) -> Option<&Sample> {
        if self.error.is_some() {
            None
        } else {
            self.history.back()
        }
    }

    pub fn age(&self, at: Instant) -> f32 {
        self.history
            .back()
            .map_or(0.0, |s| s.at.saturating_duration_since(at).as_secs_f32())
    }

    /// 曲线与悬停提示共用同一时间原点，缺失读数不按零计算。
    pub fn window(&self, seconds: f32) -> impl Iterator<Item = (f32, &Sample)> {
        let start = self.history.partition_point(|s| self.age(s.at) > seconds);
        self.history.range(start..).map(|s| (self.age(s.at), s))
    }

    pub fn series(&self, seconds: f32, value: impl Fn(&Metrics) -> Option<f32>) -> Vec<(f32, f32)> {
        self.window(seconds)
            .filter_map(|(age, sample)| Some((age, value(&sample.metrics)?)))
            .collect()
    }

    /// 历史按时间升序排列，拖动时只需比较指针前后两个采样点。
    pub fn nearest(&self, seconds: f32, target: f32) -> Option<(f32, &Sample)> {
        let i = self.history.partition_point(|s| self.age(s.at) > target);
        (i.saturating_sub(1)..=i)
            .filter_map(|j| self.history.get(j))
            .map(|s| (self.age(s.at), s))
            .filter(|(age, _)| *age <= seconds && (*age - target).abs() <= MAX_GAP_SECONDS / 2.0)
            .min_by(|a, b| (a.0 - target).abs().total_cmp(&(b.0 - target).abs()))
    }

    pub fn header(&mut self, ui: &mut Ui, title: &str, theme: Theme) -> Rect {
        let (rect, title_rect) = page_title(ui, title, theme);
        let badge = Rect::from_center_size(
            title_rect.right_center() + vec2(58.0, 1.0),
            vec2(92.0, 28.0),
        );
        let status = if let Some(message) = self.error {
            (
                icons::WARNING_CIRCLE,
                "采集异常".to_owned(),
                theme.amber,
                message,
            )
        } else if self.history.is_empty() {
            (
                icons::CLOCK,
                "采集中".to_owned(),
                theme.muted,
                "正在读取本机进程和资源数据",
            )
        } else if self.paused {
            (
                icons::PLAY,
                "已暂停".to_owned(),
                theme.amber,
                "点击恢复刷新并显示最新数据",
            )
        } else {
            (
                icons::PAUSE,
                format!("实时 · {} 秒", INTERVAL.as_secs()),
                theme.green,
                "点击暂停进程、性能和网络页的刷新，后台继续采集",
            )
        };
        let (glyph, label, color, tip) = status;
        let enabled = self.error.is_none() && !self.history.is_empty();
        let response = if enabled {
            action(ui, badge, "live-toggle")
        } else {
            ui.interact(
                badge,
                ui.make_persistent_id("live-status"),
                egui::Sense::hover(),
            )
        };
        let p = ui.painter();
        let opacity = if response.hovered() || response.has_focus() {
            0.22
        } else {
            0.12
        };
        p.rect_filled(badge, 7, color.gamma_multiply(opacity));
        icon(p, badge.left_center() + vec2(16.0, 0.0), glyph, 15.0, color);
        p.text(
            badge.center() + vec2(9.0, 0.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            color,
        );
        if response.on_hover_text(tip).clicked() && enabled {
            self.paused = !self.paused;
            ui.ctx().request_repaint();
        }
        rect
    }
}
