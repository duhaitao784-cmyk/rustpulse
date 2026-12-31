use super::{History, Point, Scope, Theme, row, segment, strong};
use egui::{Align2, FontId, Rect, Ui, vec2};

pub(super) fn members(point: &Point) -> usize {
    point.group.as_ref().map_or(1, |g| g.members)
}

impl History {
    pub(super) fn scope_switch(&mut self, ui: &mut Ui, t: Theme, compact: bool) {
        let bar = row(ui, if compact { 30.0 } else { 34.0 });
        let narrow = bar.width() < 560.0;
        let width = if narrow { 62.0 } else { 78.0 };
        let size = vec2(width * 2.0 + 6.0, bar.height());
        let track = Rect::from_min_size(bar.min, size);
        let p = ui.painter();
        p.rect_filled(track, 9, t.rail);
        for (i, scope, label, hint) in [
            (0, Scope::Single, "单进程", "只查看所选进程自己的读数"),
            (
                1,
                Scope::Group,
                "进程组",
                "按每次采样时的进程树，合计本进程及全部后代的占用",
            ),
        ] {
            let rect = Rect::from_min_size(
                track.min + vec2(3.0 + width * i as f32, 3.0),
                vec2(width, bar.height() - 6.0),
            );
            let selected = (scope == self.scope).then_some(t.accent);
            let click = segment(ui, t, rect, ("history-scope", i), label, selected);
            if click.on_hover_text(hint).clicked() && self.scope != scope {
                self.scope = scope;
                ui.ctx().request_repaint();
            }
        }

        let window = self.window();
        let Some(last) = window.last() else { return };
        let peak = window.iter().map(members).max().unwrap_or(1);
        let count = members(last);
        let note = match self.scope {
            Scope::Single if peak > 1 => format!("此时段进程组最多 {peak} 个成员"),
            Scope::Single => "此时段未发现子进程".into(),
            Scope::Group if peak == 1 => "共 1 个进程，只有本进程".into(),
            Scope::Group if narrow => format!("末次 {count} 个 · 最多 {peak} 个"),
            Scope::Group => format!("末次 {count} 个进程  ·  区间最多 {peak} 个"),
        };
        let note = p.text(
            track.right_center() + vec2(if narrow { 10.0 } else { 16.0 }, 0.0),
            Align2::LEFT_CENTER,
            note,
            FontId::proportional(13.0),
            t.secondary,
        );
        if self.scope == Scope::Group {
            let partial = window
                .iter()
                .filter_map(|s| s.group.as_ref())
                .any(|g| g.known.iter().any(|&n| n > 0 && n < g.members));
            let hint = if partial {
                "* 仅合计已知读数"
            } else if self.metric == super::Metric::Memory {
                "共享内存可能重复计入"
            } else {
                "含本进程及全部后代"
            };
            let font = strong(12.5);
            let color = if partial { t.amber } else { t.muted };
            let label = p.layout_no_wrap(hint.into(), font, color);
            if bar.right() - note.right() >= label.size().x + 8.0 {
                p.galley(
                    bar.right_center() - vec2(label.size().x, label.size().y / 2.0),
                    label,
                    color,
                );
            }
        }
    }
}
