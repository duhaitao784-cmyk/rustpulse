use super::*;
use crate::{
    model::alerts::{Metric, Scope, statistics::Period},
    ui::components::search_box,
};
#[derive(Default, PartialEq, Eq)]
pub(super) struct Filters {
    pub(super) period: Period,
    metric: Option<Metric>,
    scope: Option<Scope>,
    muted: Option<bool>,
    pub(super) query: String,
}

impl Filters {
    pub fn predicate(&self, today: NaiveDate) -> impl Fn(&Alert) -> bool + '_ {
        let query = self.query.trim().to_lowercase();
        let pid = query.parse::<u32>().ok();
        let (first, last) = self.period.dates(today);
        move |event| {
            (first..=last).contains(&event.trigger.wall_at.date_naive())
                && self.metric.is_none_or(|m| m == event.metric)
                && self.scope.is_none_or(|s| s == event.scope)
                && self.muted.is_none_or(|m| m == event.origin.muted)
                && match pid {
                    Some(number) => event.key.pid == number,
                    None => query.is_empty() || event.name.to_lowercase().contains(&query),
                }
        }
    }

    pub fn describe(&self) -> String {
        let mut parts = vec![match self.period {
            Period::Today => "今天",
            Period::Yesterday => "昨天",
            Period::Week => "近 7 天",
            Period::Month => "近 30 天",
        }];
        if let Some(metric) = self.metric {
            parts.push(metric.label());
        }
        if let Some(scope) = self.scope {
            parts.push(scope.label());
        }
        if let Some(muted) = self.muted {
            parts.push(if muted { "静音" } else { "非静音" });
        }
        if !self.query.trim().is_empty() {
            parts.push(self.query.trim());
        }
        parts.join("  ·  ")
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme, gap: f32, shortcuts: bool) -> bool {
        let bar = row(ui, 36.0);
        let width = (bar.width() * 0.55).clamp(232.0, 320.0);
        let dates = Rect::from_center_size(
            bar.left_center() + vec2(width * 0.5, 0.0),
            vec2(width, 34.0),
        );
        let mut changed = tabs(
            ui,
            t,
            dates,
            "history-days",
            &mut self.period,
            [
                (Period::Today, "今天"),
                (Period::Yesterday, "昨天"),
                (Period::Week, "近 7 天"),
                (Period::Month, "近 30 天"),
            ],
        );
        let mut search = bar;
        search.min.x = (bar.right() - 300.0).max(dates.right() + 10.0);
        changed |= search_box(
            ui,
            search,
            t,
            &mut self.query,
            egui::Id::unique("archive-search"),
            "搜索进程名或 PID",
            shortcuts,
        );
        ui.add_space(gap);
        let bar = row(ui, 34.0);
        let compact = bar.width() < 618.0;
        let space = if compact { 6.0 } else { 14.0 };
        let width = ((bar.width() - 2.0 * space) / 3.0).min(248.0);
        // 单进程和进程组各多一个汉字，窄窗口从两侧各借一点空间。
        let extra = if compact { 10.0 } else { 0.0 };
        let rail = |i: usize| {
            let start = [0.0, width + space - extra, 2.0 * (width + space) + extra][i];
            let size = if i == 1 {
                width + 2.0 * extra
            } else {
                width - extra
            };
            Rect::from_min_size(bar.min + vec2(start, 0.0), vec2(size, bar.height()))
        };
        changed |= tabs(
            ui,
            t,
            rail(0),
            "history-resource",
            &mut self.metric,
            [
                (None, "全部资源"),
                (Some(Metric::Cpu), "CPU"),
                (Some(Metric::Memory), "内存"),
            ],
        );
        changed |= tabs(
            ui,
            t,
            rail(1),
            "history-scope",
            &mut self.scope,
            [
                (None, "全部范围"),
                (Some(Scope::Single), "单进程"),
                (Some(Scope::Group), "进程组"),
            ],
        );
        changed |= tabs(
            ui,
            t,
            rail(2),
            "history-muted",
            &mut self.muted,
            [
                (None, "全部通知"),
                (Some(false), if compact { "普通" } else { "非静音" }),
                (Some(true), "静音"),
            ],
        );
        changed
    }
}

pub(super) fn tabs<T: Copy + Eq, const N: usize>(
    ui: &Ui,
    t: Theme,
    rail: Rect,
    id: &str,
    value: &mut T,
    choices: [(T, &str); N],
) -> bool {
    let mut changed = false;
    ui.painter().rect_filled(rail, 9, t.rail);
    let width = (rail.width() - 6.0) / N as f32;
    let first = if N == 3 { width.max(60.0) } else { width };
    let rest = (rail.width() - 6.0 - first) / (N - 1) as f32;
    let mut start = 3.0;
    for (i, (choice, label)) in choices.into_iter().enumerate() {
        let width = if i == 0 { first } else { rest };
        let area = Rect::from_min_size(
            rail.min + vec2(start, 3.0),
            vec2(width, rail.height() - 6.0),
        );
        start += width;
        if segment(
            ui,
            t,
            area,
            (id, i),
            label,
            (*value == choice).then_some(t.accent),
        )
        .clicked()
        {
            *value = choice;
            changed = true;
        }
    }
    changed
}
