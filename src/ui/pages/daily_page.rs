//! 进程资源日报。榜单取完整日累计值，搜索只过滤展示，不改变排名或分母。
mod board;
mod dialog;

use crate::{
    model::daily::{Day, Entry, Metric, Report},
    ui::{
        components::{action, icon, page_title, row, search_box},
        theme::{Theme, strong},
    },
};
use chrono::{Local, NaiveDate};
use egui::{Align2, Color32, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

#[derive(Default)]
pub struct DailyPage {
    pub report: Report,
    loaded: bool,
    yesterday: bool,
    individual: bool,
    peak: bool,
    narrow_memory: bool,
    query: String,
    lists: [RankedList; 2],
    reset: [bool; 2],
    confirm_save: bool,
    detail: Option<dialog::Detail>,
}

#[derive(Default)]
struct RankedList {
    leader: u128,
    rows: Vec<(usize, usize)>,
}

impl DailyPage {
    pub fn update(&mut self, report: Report) {
        if report.error.is_some() && report.data.today.date == NaiveDate::default() {
            self.report.error = report.error;
            return;
        }
        if self.report.data.today.date != report.data.today.date {
            self.reset = [true; 2];
        }
        self.report = report;
        self.loaded = true;
        self.rebuild();
    }

    pub fn modal_open(&self) -> bool {
        self.confirm_save || self.detail.is_some()
    }

    fn date(&self) -> NaiveDate {
        let today = if self.loaded {
            self.report.data.today.date
        } else {
            Local::now().date_naive()
        };
        if self.yesterday {
            today.pred_opt().unwrap_or(today)
        } else {
            today
        }
    }

    fn day(&self) -> Option<&Day> {
        if self.yesterday {
            self.report.data.yesterday.as_ref()
        } else {
            Some(&self.report.data.today)
        }
    }

    fn memory_metric(&self) -> Metric {
        if self.peak {
            Metric::Peak
        } else {
            Metric::Memory
        }
    }

    fn rebuild(&mut self) {
        let query = self.query.trim().to_lowercase();
        let pid = self.individual.then(|| query.parse::<u32>().ok()).flatten();
        let matches = |entry: &Entry| {
            if let Some(pid) = pid {
                entry.key.is_some_and(|k| k.pid == pid)
            } else {
                query.is_empty() || entry.name.to_lowercase().contains(&query)
            }
        };
        self.lists = [Metric::Cpu, self.memory_metric()].map(|metric| {
            let Some(day) = self.day() else {
                return RankedList::default();
            };
            let ranked = day.ranked(metric, self.individual);
            let leader = ranked.first().map_or(0, |&i| day.rows[i].score(metric));
            let rows = ranked
                .into_iter()
                .enumerate()
                .filter(|(_, i)| matches(&day.rows[*i]))
                .collect();
            RankedList { leader, rows }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme, shortcuts: bool) -> Option<bool> {
        let narrow = ui.available_width() < 790.0;
        let small = ui.available_height() < 485.0;
        let gap = if small { 6.0 } else { 16.0 };
        let mut changed = self.header(ui, t);
        ui.add_space(gap);
        let tools = row(ui, 38.0);
        let mode = Rect::from_center_size(tools.left_center() + vec2(87.0, 0.0), vec2(174.0, 34.0));
        changed |= tabs(
            ui,
            t,
            mode,
            "rank-group",
            ["同名合并", "独立进程"],
            &mut self.individual,
            t.accent,
        );
        let width = (tools.width() - 188.0).min(282.0);
        let search = Rect::from_center_size(
            tools.right_center() - vec2(width / 2.0, 0.0),
            vec2(width, 36.0),
        );
        let hint = if self.individual {
            "搜索进程名或 PID"
        } else {
            "搜索进程名称"
        };
        let search_shortcuts = shortcuts && !self.modal_open();
        changed |= search_box(
            ui,
            search,
            t,
            &mut self.query,
            egui::Id::unique("daily-search"),
            hint,
            search_shortcuts,
        );
        ui.add_space(gap);
        if narrow {
            let line = row(ui, 31.0);
            let area =
                Rect::from_center_size(line.left_center() + vec2(89.0, 0.0), vec2(178.0, 31.0));
            let accent = if self.narrow_memory { t.purple } else { t.blue };
            tabs(
                ui,
                t,
                area,
                "rank-section",
                ["CPU 榜", "内存榜"],
                &mut self.narrow_memory,
                accent,
            );
            self.coverage(ui, t, line.right_center() - vec2(174.0, 0.0));
            ui.add_space(gap);
        } else {
            self.coverage(ui, t, mode.right_center() + vec2(23.0, 0.0));
        }
        if let Some(message) = self.report.error.or(self.report.storage_error) {
            let line = row(ui, 28.0);
            ui.painter().text(
                line.left_center(),
                Align2::LEFT_CENTER,
                message,
                FontId::proportional(13.0),
                t.amber,
            );
        }
        if changed {
            self.reset = [true; 2];
            self.rebuild();
            ui.ctx().request_repaint();
        }
        let area = row(ui, (ui.available_height() - 1.0).max(148.0));
        if narrow {
            self.board(ui, t, area, self.narrow_memory);
        } else {
            let mid = area.center().x;
            self.board(
                ui,
                t,
                Rect::from_min_max(area.min, pos2(mid - 8.0, area.bottom())),
                false,
            );
            self.board(
                ui,
                t,
                Rect::from_min_max(pos2(mid + 8.0, area.top()), area.max),
                true,
            );
        }
        self.dialog(ui.ctx(), t)
    }

    fn header(&mut self, ui: &mut Ui, t: Theme) -> bool {
        let (line, title) = page_title(ui, "资源排行榜", t);
        let dates =
            Rect::from_center_size(title.right_center() + vec2(82.0, 0.0), vec2(132.0, 34.0));
        let changed = tabs(
            ui,
            t,
            dates,
            "rank-date",
            ["今天", "昨天"],
            &mut self.yesterday,
            t.accent,
        );
        let p = ui.painter();
        if line.width() >= 590.0 {
            let at = dates.right_center() + vec2(25.0, 0.0);
            icon(p, at, icons::CALENDAR_BLANK, 17.0, t.muted);
            p.text(
                at + vec2(15.0, 0.0),
                Align2::LEFT_CENTER,
                self.date().to_string(),
                FontId::monospace(13.0),
                t.secondary,
            );
        }
        let save = Rect::from_center_size(line.right_center() - vec2(56.0, 0.0), vec2(112.0, 34.0));
        let click = action(ui, save, "daily-storage");
        let saved = self.report.saving;
        let label = if saved {
            "已保存到本机"
        } else {
            "本机保存"
        };
        let color = if saved { t.green } else { t.secondary };
        let hover = click.hovered() || click.has_focus();
        p.rect_filled(save, 8, if hover { t.surface } else { t.panel });
        p.rect_stroke(save, 8, t.border(), egui::StrokeKind::Inside);
        icon(
            p,
            save.left_center() + vec2(if saved { 17.0 } else { 24.0 }, 0.0),
            if saved {
                icons::CHECK_CIRCLE
            } else {
                icons::FLOPPY_DISK
            },
            18.0,
            color,
        );
        p.text(
            save.center() + vec2(11.0, 0.0),
            Align2::CENTER_CENTER,
            label,
            strong(13.0),
            color,
        );
        if click
            .on_hover_text(if saved {
                "管理保存在本机的今日和昨日汇总"
            } else {
                "默认仅在内存统计。开启后重启应用也能接着累计。"
            })
            .clicked()
        {
            self.confirm_save = true;
        }
        changed
    }

    fn coverage(&self, ui: &Ui, t: Theme, origin: egui::Pos2) {
        let p = ui.painter();
        let elapsed = self.day().map_or(0, |day| day.covered_us);
        icon(p, origin + vec2(9.0, 0.0), icons::TIMER, 18.0, t.muted);
        let shown = p.text(
            origin + vec2(24.0, 0.0),
            Align2::LEFT_CENTER,
            format!("有效统计  {}", clock(elapsed)),
            FontId::proportional(13.5),
            t.secondary,
        );
        let info = if self.individual {
            "独立进程榜各列出前 100 名，按 PID 和启动时间区分。"
        } else {
            "合并同名程序的全部进程，包括已经退出的进程。"
        };
        ui.interact(
            shown,
            ui.scope_id().with("daily-coverage"),
            egui::Sense::hover(),
        )
        .on_hover_text(format!(
            "{}  本地自然日\n{info}\n只统计 RustPulse 运行期间的有效采样，暂停性能页不影响排行。",
            self.date()
        ));
    }
}

fn tabs(
    ui: &Ui,
    t: Theme,
    area: Rect,
    id: &str,
    labels: [&str; 2],
    value: &mut bool,
    accent: Color32,
) -> bool {
    let p = ui.painter();
    p.rect_filled(area, 9, t.surface);
    let mut changed = false;
    for (i, label) in labels.into_iter().enumerate() {
        let at = area.center() + vec2((i as f32 - 0.5) * (area.width() * 0.5 - 2.0), 0.0);
        let rect = Rect::from_center_size(at, vec2(area.width() * 0.5 - 4.0, area.height() - 6.0));
        let selected = *value == (i == 1);
        let click = action(ui, rect, (id, i));
        let color = if selected {
            p.rect_filled(rect, 7, accent.gamma_multiply(0.15));
            accent
        } else if click.hovered() || click.has_focus() {
            t.fg
        } else {
            t.muted
        };
        p.text(at, Align2::CENTER_CENTER, label, strong(13.0), color);
        if click.clicked() && !selected {
            *value = i == 1;
            changed = true;
            ui.ctx().request_repaint();
        }
    }
    changed
}

fn clock(us: u64) -> String {
    let s = us / 1_000_000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn cpu_time(us: Option<u64>) -> String {
    match us {
        None => "—".into(),
        Some(1..=99) => "<0.1 毫秒".into(),
        Some(n) if n >= 60_000_000 => clock(n),
        Some(n) if n > 0 && n < 10_000 => format!("{:.1} 毫秒", n as f64 / 1000.0),
        Some(n) => format!("{:.2} 秒", n as f64 / 1_000_000.0),
    }
}

fn cpu_percent(entry: &Entry, day: &Day) -> String {
    match entry.average_cpu(day) {
        Some(v) if v > 0.0 && v < 0.01 => "<0.01%".into(),
        Some(v) => format!("{v:.2}%"),
        None => "—".into(),
    }
}

fn memory(bytes: Option<u64>) -> String {
    match bytes {
        Some(v) if v < 1024 => format!("{v} B"),
        Some(v) if v < 1024 * 1024 => format!("{:.1} KiB", v as f64 / 1024.0),
        other => crate::ui::components::format_memory(other),
    }
}

#[test]
fn search_keeps_the_original_rank_and_bar_scale_for_both_metrics() {
    let mut page = DailyPage::default();
    let mut report = Report::default();
    report.data.today.rows = vec![
        Entry {
            name: "first".into(),
            cpu_us: Some(4500),
            byte_us: 8000,
            ..Default::default()
        },
        Entry {
            name: "second".into(),
            cpu_us: Some(1200),
            byte_us: 2000,
            ..Default::default()
        },
    ];
    page.update(report);
    page.query = "SECOND".into();
    page.rebuild();
    assert_eq!(page.lists[0].rows, [(1, 1)]);
    assert_eq!(page.lists[1].rows, [(1, 1)]);
    assert_eq!(page.lists[0].leader, 4500);
    assert_eq!(page.lists[1].leader, 8000);
}
