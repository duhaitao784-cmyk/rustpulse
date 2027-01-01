use super::*;
use crate::model::alerts::AppRule;
use crate::model::alerts::quiet::Category;
use egui::{Color32, Painter};
use std::time::Duration;

impl Analysis {
    pub(super) fn ranking(&mut self, ui: &mut Ui, t: Theme, area: Rect) -> Option<Selection> {
        let p = ui.painter();
        let mut body = area.shrink2(vec2(1.0, 0.0));
        body.max.y -= 2.0;
        let wide = body.width() >= 820.0 && body.height() >= 103.0;
        if wide {
            let head = Rect::from_min_size(body.min, vec2(body.width(), 31.0));
            p.rect_filled(head, 0, t.surface);
            p.text(
                head.left_center() + vec2(15.0, 0.0),
                Align2::LEFT_CENTER,
                "排名",
                strong(12.0),
                t.muted,
            );
            p.text(
                head.left_center() + vec2(86.0, 0.0),
                Align2::LEFT_CENTER,
                "应用名称",
                strong(12.0),
                t.muted,
            );
            for (offset, label) in COLS.into_iter().zip([
                "检测范围",
                "次数",
                "总时长",
                "最长一次",
                "CPU 峰值",
                "内存峰值",
                "操作",
            ]) {
                p.text(
                    head.right_center() - vec2(offset, 0.0),
                    Align2::CENTER_CENTER,
                    label,
                    strong(12.0),
                    t.muted,
                );
            }
            body.min.y = head.bottom();
        } else {
            p.hline(body.x_range(), body.top(), t.border());
        }
        let first = self.data.ranking.first()?;
        let mut table = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("alert-statistics-ranking")
            .min_scrolled_height(0.0)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let preferred = if wide { 53.0 } else { 66.0 };
        let count = (body.height() / preferred).round().max(1.0);
        let height = (body.height() / count).clamp(
            if wide { 46.0 } else { 57.0 },
            if wide { 66.0 } else { 78.0 },
        );
        let leader = first.score(self.sort).max(1);
        let mut selected = None;
        scroll.show_rows(&mut table, height, self.data.ranking.len(), |ui, range| {
            for i in range {
                let app = &self.data.ranking[i];
                let rect = row(ui, height);
                let line = Line {
                    rect,
                    app,
                    sort: self.sort,
                    wide,
                    rank: i + 1,
                    leader,
                };
                if let Some(choice) = line.draw(ui, t) {
                    selected = Some(choice);
                }
            }
        });
        selected
    }
}

const COLS: [f32; 7] = [613.0, 536.0, 442.0, 330.0, 237.0, 149.0, 55.0];

struct Line<'a> {
    rect: Rect,
    app: &'a Application,
    sort: Sort,
    wide: bool,
    rank: usize,
    leader: u128,
}

impl Line<'_> {
    fn draw(&self, ui: &Ui, t: Theme) -> Option<Selection> {
        let app = self.app;
        let rect = self.rect;
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let mut main = rect;
        main.max.x -= 104.0;
        let key = (&app.name, app.scope);
        let response = action(ui, main, ("stats-app", key));
        if response.hovered() || response.has_focus() {
            p.rect_filled(rect, 6, t.surface);
        }
        let open = response.clicked();
        let quiet = response.secondary_clicked();
        response.on_hover_text(format!(
            "{}  ·  {}  ·  静音与冷却 {} 次\nCPU {} 次    内存 {} 次\n累计 {}    最长 {}\n正常 {}    主动静音 {}    限时静音 {}    冷却 {}\n点击查看对应记录，右键设置静音。",
            app.name,app.scope.label(),app.muted,app.counts.cpu,app.counts.memory,
            duration_label(app.total), duration_label(app.longest),
            app.categories[Category::Normal as usize], app.categories[Category::Manual as usize],
            app.categories[Category::Temporary as usize], app.categories[Category::Cooldown as usize]
        ));
        let y = rect.center().y - if self.wide { 0.0 } else { 12.0 };
        let x = rect.left();
        let r = rect.right();
        let rank = pos2(x + if self.wide { 26.0 } else { 21.0 }, y);
        let color = if self.rank <= 3 {
            let color = [t.amber, t.secondary, t.accent][self.rank - 1];
            p.rect_filled(
                Rect::from_center_size(rank, vec2(24.0, 23.0)),
                7,
                color.gamma_multiply(0.13),
            );
            color
        } else {
            t.muted
        };
        p.text(
            rank,
            Align2::CENTER_CENTER,
            self.rank.to_string(),
            strong(if self.rank < 1000 { 13.0 } else { 11.0 }),
            color,
        );
        let logo = pos2(x + if self.wide { 61.0 } else { 51.0 }, y);
        process_icon(
            &p,
            logo,
            &app.name,
            t,
            Some(if self.wide { 31.0 } else { 24.0 }),
        );
        let start = x + if self.wide { 86.0 } else { 72.0 };
        let scope_x = r - if self.wide { COLS[0] } else { 209.0 };
        let name_w = (scope_x - start - 43.0).max(1.0);
        let mut name =
            egui::text::LayoutJob::simple_singleline(app.name.to_string(), strong(14.0), t.fg);
        name.wrap = egui::text::TextWrapping::truncate_at_width(name_w);
        let label = p.layout_job(name);
        let dy = if self.wide { 8.0 } else { 0.0 };
        p.galley(pos2(start, y - dy - label.size().y / 2.0), label, t.fg);
        if self.wide {
            let track = Rect::from_min_size(pos2(start, y + 8.0), vec2(name_w, 4.5));
            p.rect_filled(track, 3, t.rail);
            let ratio = (app.score(self.sort) as f64 / self.leader as f64) as f32;
            p.rect_filled(
                Rect::from_min_size(track.min, vec2((name_w * ratio).max(2.0), track.height())),
                3,
                t.green,
            );
        }
        let badge = Rect::from_center_size(pos2(scope_x, y), vec2(54.0, 22.0));
        let ink = if app.scope == Scope::Group {
            t.blue
        } else {
            t.secondary
        };
        p.rect_filled(badge, 6, ink.gamma_multiply(0.09));
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            app.scope.label(),
            strong(11.5),
            ink,
        );
        let count_x = r - if self.wide { COLS[1] } else { 137.0 };
        p.text(
            pos2(count_x, y),
            Align2::CENTER_CENTER,
            format!("{} 次", app.counts.total()),
            strong(13.5),
            self.ink(t, Sort::Count),
        );
        let peak = self.values(ui, &p, t);
        p.hline(x + 12.0..=r - 12.0, rect.bottom(), t.divider());
        let button = Rect::from_center_size(pos2(r - 40.0, y), vec2(62.0, 27.0));
        let allowed = AppRule::valid_name(&app.name);
        let id = ("stats-rule", key);
        let click = if allowed {
            action(ui, button, id).on_hover_text(format!(
                "设置 {} 的{}提醒规则",
                app.name,
                app.scope.label()
            ))
        } else {
            ui.interact(button, ui.make_persistent_id(id), egui::Sense::hover())
                .on_hover_text("此名称无法用于提醒规则")
        };
        if allowed && (click.hovered() || click.has_focus()) {
            p.rect_filled(button, 6, t.blue.gamma_multiply(0.11));
        }
        let ink = if allowed { t.blue } else { t.muted };
        icon(
            &p,
            button.center() - vec2(15.0, 0.0),
            icons::SLIDERS_HORIZONTAL,
            16.0,
            ink,
        );
        p.text(
            button.center() + vec2(9.0, 0.0),
            Align2::CENTER_CENTER,
            "规则",
            strong(13.0),
            ink,
        );
        let mute = Rect::from_center_size(pos2(r - 87.0, y), vec2(30.0, 26.0));
        if crate::ui::pages::alerts_page::quiet::shortcut(ui, t, mute, key, &app.name, app.scope)
            || (allowed && quiet)
        {
            Some(Selection::Open(Action::Quiet(
                app.name.to_string(),
                app.scope,
            )))
        } else if allowed && click.clicked() {
            Some(Selection::Open(Action::Rule(
                app.name.to_string(),
                app.scope,
            )))
        } else if peak.is_some() {
            peak
        } else if open {
            Some(Selection::Records(Focus::Application(
                app.name.clone(),
                app.scope,
            )))
        } else {
            None
        }
    }

    fn ink(&self, t: Theme, sort: Sort) -> Color32 {
        if sort == self.sort {
            t.green
        } else {
            t.secondary
        }
    }

    fn values(&self, ui: &Ui, p: &Painter, t: Theme) -> Option<Selection> {
        let mut selected = None;
        let peak = |metric: Metric| {
            self.app.peaks[metric as usize]
                .as_ref()
                .map_or_else(|| "—".into(), |e| metric.display(e.peak.value))
        };
        let duration = |value: Duration| {
            if !self.wide && value.as_secs() / 3600 >= 1000 {
                format!("{}时", value.as_secs() / 3600)
            } else {
                duration_label(value)
            }
        };
        let fields = [
            ("累计", duration(self.app.total), self.ink(t, Sort::Total)),
            (
                "最长",
                duration(self.app.longest),
                self.ink(t, Sort::Longest),
            ),
            ("CPU", peak(Metric::Cpu), t.accent),
            ("内存", peak(Metric::Memory), t.purple),
        ];
        for (i, (label, value, ink)) in fields.into_iter().enumerate() {
            let ink = if value == "—" { t.muted } else { ink };
            let (x, y, w, content) = if self.wide {
                (
                    self.rect.right() - COLS[i + 2],
                    self.rect.center().y,
                    [108.0, 100.0, 78.0, 86.0][i],
                    value,
                )
            } else {
                let w = self.rect.width() / 4.0;
                (
                    self.rect.left() + (i as f32 + 0.5) * w,
                    self.rect.center().y + 13.0,
                    w - 4.0,
                    format!("{label} {}", value.replace(' ', "")),
                )
            };
            if i >= 2
                && let Some(event) = &self.app.peaks[i - 2]
            {
                let cell = Rect::from_center_size(
                    pos2(x, y),
                    vec2(w, if self.wide { 30.0 } else { 23.0 }),
                );
                let response = action(
                    ui,
                    cell,
                    ("stats-peak", &self.app.name, self.app.scope, event.metric),
                )
                .on_hover_text(format!(
                    "{}  ·  PID {}\n{}  ·  {}峰值 {}\n点击查看这条提醒的两份快照",
                    event.name,
                    event.key.pid,
                    event.peak.wall_at.format("%Y-%m-%d %T"),
                    event.metric.label(),
                    event.metric.display(event.peak.value)
                ));
                if response.hovered() || response.has_focus() {
                    p.rect_filled(cell, 6, ink.gamma_multiply(0.10));
                }
                if response.clicked() {
                    selected = Some(Selection::Open(Action::Snapshot(event.clone())));
                }
            }
            let size = if self.wide { 13.0 } else { 12.0 };
            let font = if ink == t.green {
                strong(size)
            } else {
                FontId::proportional(size)
            };
            let mut job = egui::text::LayoutJob::simple_singleline(content, font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(w);
            let galley = p.layout_job(job);
            p.galley(pos2(x, y) - galley.size() / 2.0, galley, ink);
        }
        selected
    }
}
