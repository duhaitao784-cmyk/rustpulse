//! 成员排行只展示每个进程自身的读数。相同指标下，条形长度表示已知合计中的占比。
use super::{Metric, Point, ProcessKey, Scope, Theme, row, strong};
use crate::{
    model::process_history::Member,
    ui::{
        components::{action, icon},
        pages::process_page::process_icon,
    },
};
use egui::{Align2, Color32, FontId, Painter, Rect, Response, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub(super) fn button(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    glyph: &str,
    label: &str,
    color: Option<Color32>,
) -> Response {
    let response = if color.is_some() {
        action(ui, rect, ("group-button", label))
    } else {
        ui.interact(
            rect,
            ui.make_persistent_id(("group-button", label)),
            Sense::hover(),
        )
    };
    let p = ui.painter();
    let ink = color.unwrap_or(t.muted);
    let hover = color.is_some() && (response.hovered() || response.has_focus());
    p.rect_filled(
        rect,
        7,
        if hover {
            ink.gamma_multiply(0.16)
        } else {
            t.surface
        },
    );
    icon(p, rect.left_center() + vec2(16.0, 0.0), glyph, 16.0, ink);
    p.text(
        rect.center() + vec2(10.0, 0.0),
        Align2::CENTER_CENTER,
        label,
        strong(13.0),
        ink,
    );
    response
}

struct Columns {
    rank: f32,
    name: f32,
    pid: f32,
    value: f32,
    share: f32,
}

impl Columns {
    fn new(area: Rect) -> Self {
        let share = area.right() - 18.0;
        let value = share - (area.width() * 0.25).clamp(108.0, 182.0);
        Self {
            rank: area.left() + 19.0,
            name: area.left() + 62.0,
            pid: value - 110.0,
            value,
            share,
        }
    }

    fn header(&self, p: &Painter, area: Rect, t: Theme, metric: Metric, partial: bool) {
        p.rect_filled(area, 6, t.surface);
        for (x, align, text) in [
            (self.rank, Align2::CENTER_CENTER, "#"),
            (self.name - 21.0, Align2::LEFT_CENTER, "进程名称"),
            (self.pid, Align2::RIGHT_CENTER, "PID"),
            (
                self.share,
                Align2::RIGHT_CENTER,
                if partial {
                    "已知占比"
                } else {
                    "组内占比"
                },
            ),
        ] {
            p.text(
                pos2(x, area.center().y),
                align,
                text,
                strong(12.5),
                t.secondary,
            );
        }
        let text = p.text(
            pos2(self.value, area.center().y),
            Align2::RIGHT_CENTER,
            match metric {
                Metric::Cpu => "自身 CPU",
                Metric::Memory => "自身内存",
                Metric::Read => "自身读取",
                Metric::Write => "自身写入",
            },
            strong(12.5),
            metric.color(t),
        );
        icon(
            p,
            text.left_center() - vec2(9.0, 0.0),
            icons::ARROW_DOWN,
            13.0,
            metric.color(t),
        );
    }

    fn identity(&self, p: &Painter, t: Theme, y: f32, member: &Member, root: ProcessKey) {
        let pid = p.text(
            pos2(self.pid, y),
            Align2::RIGHT_CENTER,
            member.key.pid,
            FontId::monospace(12.5),
            t.secondary,
        );
        process_icon(p, pos2(self.name - 17.0, y), &member.name, t, None);
        let badge = if member.key.started.is_none() {
            Some(("未核实", t.amber))
        } else if member.key == root {
            Some(("主", t.blue))
        } else {
            None
        };
        let width = pid.left() - self.name - 10.0;
        let mut job = egui::text::LayoutJob::simple_singleline(
            member.name.to_string(),
            FontId::proportional(13.5),
            t.fg,
        );
        let badge = badge.map(|(text, ink)| p.layout_no_wrap(text.into(), strong(11.5), ink));
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (width - badge.as_ref().map_or(0.0, |b| b.size().x + 16.0)).max(1.0),
        );
        let name = p.layout_job(job);
        let right = self.name + name.size().x;
        p.galley(pos2(self.name, y - name.size().y / 2.0), name, t.fg);
        if let Some(b) = badge {
            let at = pos2(right + 11.0, y - b.size().y / 2.0);
            p.rect_filled(
                Rect::from_min_size(at, b.size()).expand2(vec2(4.0, 1.0)),
                4,
                t.rail,
            );
            p.galley(at, b, t.secondary);
        }
    }

    fn percentage(&self, p: &Painter, t: Theme, y: f32, color: Color32, share: Option<f64>) {
        let text = share.map_or_else(|| "—".into(), |ratio| format!("{:.1}%", 100.0 * ratio));
        p.text(
            pos2(self.share, y),
            Align2::RIGHT_CENTER,
            text,
            strong(13.0),
            t.secondary,
        );
        let Some(ratio) = share else { return };
        let rail = Rect::from_min_max(
            pos2(self.value + 18.0, y - 3.0),
            pos2(self.share - 56.0, y + 3.0),
        );
        p.rect_filled(rail, 3, t.line);
        if ratio > 0.0 {
            let fill = Rect::from_min_size(
                rail.min,
                vec2((rail.width() * ratio as f32).max(1.0), rail.height()),
            );
            p.rect_filled(fill, 3, color);
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    t: Theme,
    height: f32,
    point: &Point,
    root: ProcessKey,
    review: &mut super::review::Review,
) -> Option<Member> {
    let metric = review.metric;
    let rows = &review.rows;
    let compact = height < 185.0;
    let title = row(ui, if compact { 27.0 } else { 38.0 });
    let head = row(ui, if compact { 23.0 } else { 28.0 });
    let cols = Columns::new(head);
    let p = ui.painter();
    let group = metric.reading(point, Scope::Group);
    let color = metric.color(t);
    let left = p.text(
        title.left_center(),
        Align2::LEFT_CENTER,
        "成员排行",
        strong(if compact { 14.0 } else { 16.0 }),
        t.fg,
    );
    let time = p.text(
        left.right_center() + vec2(15.0, 0.0),
        Align2::LEFT_CENTER,
        &point.time,
        FontId::monospace(13.0),
        t.blue,
    );
    let n = rows.len();
    let coverage = if group.known == n {
        format!("共 {n} 个进程")
    } else {
        format!("有效 {}/{n}", group.known)
    };
    p.text(
        time.right_center() + vec2(14.0, 0.0),
        Align2::LEFT_CENTER,
        coverage,
        FontId::proportional(12.5),
        t.muted,
    );
    let label = format!("{} 合计  {}", metric.label(), group.formatted());
    let total = p.text(
        title.right_center() - vec2(9.0, 0.0),
        Align2::RIGHT_CENTER,
        label,
        strong(13.5),
        color,
    );
    if group.partial() {
        ui.interact(total, ui.make_persistent_id("partial-sum"), Sense::hover())
            .on_hover_text("* 仅合计已知读数，占比也只按已知读数计算");
    }
    cols.header(p, head, t, metric, group.partial());
    let body = height - title.height() - head.height();
    // 固定滚动状态的数量。逐点浏览从榜首开始，从成员曲线返回则保留位置。
    let mut scroll = ScrollArea::vertical()
        .id_salt("group-members")
        .auto_shrink([false, false])
        .max_height(body)
        .min_scrolled_height(body);
    if std::mem::take(&mut review.reset_scroll) {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    let preferred = if compact { 25.0 } else { 33.0 };
    let line = body / (body / preferred).round().max(1.0);
    let mut open = None;
    scroll.show_rows(ui, line, rows.len(), |ui, range| {
        for i in range {
            let member = &rows[i];
            let area = row(ui, line);
            let id = ("member", point.at, member.key);
            let (response, tip) = if member.key.started.is_some() {
                let click = action(ui, area, id);
                if click.clicked() {
                    open = Some(member.clone());
                }
                (click, "单击查看此进程的性能历史")
            } else {
                (
                    ui.interact(area, ui.make_persistent_id(id), Sense::hover()),
                    "未能核实启动时间，仅显示本次采样",
                )
            };
            let p = ui.painter();
            if response.hovered() || response.has_focus() {
                p.rect_filled(area, 5, t.surface);
            }
            if i > 0 {
                p.hline(area.x_range(), area.top(), t.divider());
            }
            let y = area.center().y;
            let val = metric.value(member.readings);
            let rank = if val.is_some() {
                (i + 1).to_string()
            } else {
                "—".into()
            };
            p.text(
                pos2(cols.rank, y),
                Align2::CENTER_CENTER,
                rank,
                strong(13.0),
                if i < 3 && val.is_some() {
                    color
                } else {
                    t.muted
                },
            );
            cols.identity(p, t, y, member, root);
            p.text(
                pos2(cols.value, y),
                Align2::RIGHT_CENTER,
                metric.format(val),
                strong(13.5),
                color,
            );
            let share = val
                .zip(group.value)
                .filter(|(_, sum)| *sum > 0.0)
                .map(|(v, sum)| (v / sum).min(1.0));
            cols.percentage(p, t, y, color, share);
            response.on_hover_text(format!(
                "{}  ·  PID {}  ·  {}\n{tip}",
                member.name, member.key.pid, point.time
            ));
        }
    });
    open
}
