//! 一条记录对应一个进程实例。搜索、筛选和查看详情都只读取本次运行的历史。
mod details;
mod table;

use crate::{
    model::lifecycle::{Record, Report},
    ui::{
        components::{action, icon, page_title, panel, row, search_box},
        theme::{Theme, strong},
    },
};
use chrono::{DateTime, Local};
use egui::{Align2, Color32, FontId, Rect, Stroke, StrokeKind, Ui, vec2};
use egui_phosphor::regular as icons;
use std::{
    cmp::Reverse,
    sync::Arc,
    time::{Duration, SystemTime},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Filter {
    #[default]
    All,
    New,
    Running,
    Exited,
}

impl Filter {
    const ALL: [Self; 4] = [Self::All, Self::New, Self::Running, Self::Exited];

    fn includes(self, record: &Record) -> bool {
        match self {
            Self::All => true,
            Self::New => !record.initial,
            Self::Running => record.exited.is_none(),
            Self::Exited => record.exited.is_some(),
        }
    }

    fn style(self, t: Theme) -> (&'static str, &'static str, Color32) {
        match self {
            Self::All => ("全部记录", icons::STACK, t.accent),
            Self::New => ("新启动", icons::ROCKET_LAUNCH, t.blue),
            Self::Running => ("运行中", icons::PLAY_CIRCLE, t.green),
            Self::Exited => ("已退出", icons::STOP_CIRCLE, t.purple),
        }
    }
}

#[derive(Default)]
pub struct LifecyclePage {
    pub report: Report,
    filter: Filter,
    query: String,
    indices: Vec<usize>,
    counts: [usize; 4],
    reset_scroll: bool,
    hold: Option<Hold>,
    // 保存原实例的快照。即使记录滚出历史，打开的详情也不会跳到同号新进程。
    trail: Vec<Arc<Record>>,
    copied: Option<std::time::Instant>,
}

// 浏览历史时保留屏幕上的一份快照。后台仍逐次跟踪，界面只需暂存最新一份报告。
struct Hold {
    at: SystemTime,
    scrolling: bool,
    latest: Option<Report>,
}

impl LifecyclePage {
    pub fn details_open(&self) -> bool {
        !self.trail.is_empty()
    }

    pub fn update(&mut self, mut report: Report) {
        if report.since.is_none() && report.error.is_some() {
            self.report.error = report.error;
            self.hold = None;
            return;
        }
        if let Some(hold) = &mut self.hold {
            self.report.error = report.error;
            hold.latest = Some(report);
            return;
        }
        report.rows.sort_unstable_by_key(|r| {
            let unknown = r.initial && r.started.is_none() && r.exited.is_none();
            (unknown, Reverse(r.activity()), Reverse(r.id))
        });
        for selected in &mut self.trail {
            if let Some(current) = report.rows.iter().find(|item| item.id == selected.id) {
                *selected = current.clone();
            }
        }
        self.counts = Filter::ALL.map(|f| report.rows.iter().filter(|r| f.includes(r)).count());
        self.report = report;
        self.rebuild();
    }

    fn at(&self) -> SystemTime {
        self.hold
            .as_ref()
            .map_or_else(SystemTime::now, |hold| hold.at)
    }

    fn resume(&mut self) {
        if let Some(hold) = self.hold.take()
            && let Some(report) = hold.latest
        {
            self.update(report);
        }
        self.reset_scroll = true;
    }

    fn rebuild(&mut self) {
        let query = self.query.trim().to_lowercase();
        let pid = query.parse::<u32>().ok();
        self.indices.clear();
        for (index, r) in self.report.rows.iter().enumerate() {
            if !self.filter.includes(r) {
                continue;
            }
            let matches = if let Some(pid) = pid {
                r.pid == pid || r.parent.as_ref().is_some_and(|p| p.pid == pid)
            } else {
                query.is_empty()
                    || r.name.to_lowercase().contains(&query)
                    || r.parent
                        .as_ref()
                        .and_then(|p| p.instance.as_ref())
                        .is_some_and(|(_, name)| name.to_lowercase().contains(&query))
            };
            if matches {
                self.indices.push(index);
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme, shortcuts: bool) {
        let compact = ui.available_height() < 460.0;
        let gap = if compact { 6.0 } else { 16.0 };
        let mut changed = self.header(ui, t, shortcuts && !self.details_open());
        ui.add_space(gap);
        changed |= self.filters(ui, t, compact);
        if changed {
            if self.hold.as_ref().is_some_and(|h| h.scrolling) {
                self.resume();
            }
            self.rebuild();
            self.reset_scroll = true;
            ui.ctx().request_repaint();
        }
        ui.add_space(gap);
        self.table(ui, t);
        if self.details_open() {
            self.details(ui.ctx(), t);
        }
    }

    fn header(&mut self, ui: &mut Ui, t: Theme, shortcuts: bool) -> bool {
        let (area, title) = page_title(ui, "进程追踪", t);
        let (label, color, glyph) = if self.hold.is_some() {
            ("已定格", t.amber, icons::PLAY)
        } else if self.report.error.is_some() {
            ("已中断", t.amber, icons::WARNING)
        } else if self.report.since.is_some() {
            ("追踪中", t.green, icons::PAUSE)
        } else {
            ("启动中", t.muted, icons::CLOCK)
        };
        let p = ui.painter();
        let chip = Rect::from_center_size(title.right_center() + vec2(53.0, 1.0), vec2(76.0, 26.0));
        p.rect_filled(chip, 13, color.gamma_multiply(0.12));
        icon(p, chip.left_center() + vec2(14.0, 0.0), glyph, 14.0, color);
        p.text(
            chip.center() + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            label,
            strong(13.0),
            color,
        );
        if area.width() >= 730.0
            && let Some(since) = self.report.since
        {
            let note = if let Some(hold) = &self.hold {
                let total = |r: &Report| r.rows.len() as u64 + r.discarded;
                let new = hold
                    .latest
                    .as_ref()
                    .map_or(0, |r| total(r).saturating_sub(total(&self.report)));
                format!("定格于 {}  ·  新增 {new} 条", time(hold.at, "%H:%M:%S"))
            } else {
                format!("本次追踪始于 {}", time(since, "%H:%M:%S"))
            };
            p.text(
                chip.right_center() + vec2(14.0, 0.0),
                Align2::LEFT_CENTER,
                note,
                FontId::proportional(13.0),
                t.muted,
            );
        }
        if self.hold.is_some() || (self.report.since.is_some() && self.report.error.is_none()) {
            let hint = if self.hold.is_some() {
                "回到最新记录"
            } else {
                "定格当前列表，后台继续追踪"
            };
            if action(ui, chip, "lifecycle-hold")
                .on_hover_text(hint)
                .clicked()
            {
                if self.hold.is_some() {
                    self.resume();
                } else {
                    self.hold = Some(Hold {
                        at: SystemTime::now(),
                        scrolling: false,
                        latest: None,
                    });
                }
                ui.ctx().request_repaint();
            }
        }
        let width = (area.right() - chip.right() - 12.0).min(308.0);
        let search = Rect::from_center_size(
            area.right_center() - vec2(width * 0.5, 0.0),
            vec2(width, 36.0),
        );
        let hint = if width < 278.0 {
            "进程名或 PID"
        } else {
            "搜索进程、PID 或父进程"
        };
        search_box(
            ui,
            search,
            t,
            &mut self.query,
            egui::Id::unique("lifecycle-search"),
            hint,
            shortcuts,
        )
    }

    fn filters(&mut self, ui: &mut Ui, t: Theme, compact: bool) -> bool {
        let narrow = ui.available_width() < 625.0;
        let area = row(
            ui,
            if compact {
                52.0
            } else if narrow {
                66.0
            } else {
                82.0
            },
        );
        let gap = if narrow { 7.0 } else { 13.0 };
        let width = (area.width() - 3.0 * gap) / 4.0;
        let p = ui.painter();
        let mut changed = false;
        for (i, kind) in Filter::ALL.into_iter().enumerate() {
            let (label, glyph, color) = kind.style(t);
            let count = self.counts[i].to_string();
            let rect = Rect::from_min_size(
                area.min + vec2(i as f32 * (width + gap), 0.0),
                vec2(width, area.height()),
            );
            let click = action(ui, rect, ("lifecycle-filter", kind));
            let selected = self.filter == kind;
            let over = click.hovered() || click.has_focus();
            panel(p, rect, t);
            if selected || over {
                p.rect(
                    rect,
                    12,
                    color.gamma_multiply(if selected { 0.075 } else { 0.04 }),
                    Stroke::new(1.0, color.gamma_multiply(if selected { 0.85 } else { 0.4 })),
                    StrokeKind::Inside,
                );
            }
            if narrow {
                p.text(
                    rect.center() - vec2(0.0, 11.0),
                    Align2::CENTER_CENTER,
                    label,
                    strong(12.5),
                    t.secondary,
                );
                p.text(
                    rect.center() + vec2(0.0, 10.0),
                    Align2::CENTER_CENTER,
                    count,
                    strong(18.0),
                    color,
                );
            } else {
                let at = rect.left_center() + vec2(if compact { 26.0 } else { 34.0 }, 0.0);
                let size = if compact { 32.0 } else { 40.0 };
                p.rect_filled(
                    Rect::from_center_size(at, vec2(size, size)),
                    10,
                    color.gamma_multiply(0.13),
                );
                icon(p, at, glyph, size * 0.63, color);
                let column = at + vec2(size * 0.5 + 13.0, 0.0);
                p.text(
                    column - vec2(0.0, if compact { 11.0 } else { 14.0 }),
                    Align2::LEFT_CENTER,
                    label,
                    strong(13.0),
                    t.secondary,
                );
                p.text(
                    column + vec2(0.0, 10.0),
                    Align2::LEFT_CENTER,
                    count,
                    strong(if compact { 18.0 } else { 24.0 }),
                    t.fg,
                );
            }
            if click.clicked() {
                self.filter = kind;
                changed = true;
            }
            if kind == Filter::New {
                click.on_hover_text("首次快照之后发现的进程，含已经退出的进程");
            }
        }
        changed
    }
}

fn time(at: SystemTime, fmt: &str) -> String {
    DateTime::<Local>::from(at).format(fmt).to_string()
}

fn duration(r: &Record, now: SystemTime) -> String {
    let Some(elapsed) = r.lifetime(now) else {
        return "—".into();
    };
    let prefix = if r.exited.is_some_and(|e| !e.exact) {
        "约 "
    } else {
        ""
    };
    let s = elapsed.as_secs();
    if elapsed < Duration::from_secs(60) {
        format!("{prefix}{s}.{:03} 秒", elapsed.subsec_millis())
    } else if s >= 86400 {
        format!("{prefix}{} 天 {} 时", s / 86400, s / 3600 % 24)
    } else {
        format!("{prefix}{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

fn parent_text(record: &Record) -> String {
    match &record.parent {
        Some(p) => match &p.instance {
            Some((_, name)) => format!("{name}  ·  PID {}", p.pid),
            None => format!("PID {}  ·  名称未确认", p.pid),
        },
        None => "—".into(),
    }
}
