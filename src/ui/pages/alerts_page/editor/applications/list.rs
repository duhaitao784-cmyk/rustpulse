use super::*;
use crate::ui::pages::process_page::process_icon;

enum Change {
    Edit(usize),
    Toggle(usize),
    Confirm(Option<usize>),
    Delete(usize),
}

impl Editor {
    pub(in super::super) fn filter(&mut self, ui: &Ui, t: Theme, bar: Rect) {
        let rect = Rect::from_center_size(bar.right_center() - vec2(48.0, 0.0), vec2(96.0, 30.0));
        let click =
            action(ui, rect, "only-muted-apps").on_hover_text("仅显示已启用且静音的应用规则");
        let p = ui.painter();
        let color = if self.muted_only {
            t.accent
        } else {
            t.secondary
        };
        if click.hovered() || click.has_focus() || self.muted_only {
            p.rect_filled(rect, 7, color.gamma_multiply(0.1));
        }
        icon(
            p,
            rect.left_center() + vec2(15.0, 0.0),
            if self.muted_only {
                icons::CHECK_SQUARE
            } else {
                icons::SQUARE
            },
            17.0,
            color,
        );
        p.text(
            rect.center() + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            "仅看静音",
            strong(13.0),
            color,
        );
        if click.clicked() {
            self.muted_only = !self.muted_only;
            self.removing = None;
            ui.ctx().request_repaint();
        }
        let entries = self.apps.entries();
        let count = if self.muted_only {
            entries.iter().filter(|a| a.muted && a.enabled).count()
        } else {
            entries.len()
        };
        ui.painter().text(
            rect.left_center() - vec2(8.0, 0.0),
            Align2::RIGHT_CENTER,
            format!("共 {count} 条"),
            FontId::proportional(12.5),
            t.muted,
        );
    }

    pub(in super::super) fn list(&mut self, ui: &mut Ui, t: Theme, compact: bool, height: f32) {
        let entries = self.apps.entries();
        let indices: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, a)| !self.muted_only || (a.muted && a.enabled))
            .map(|(i, _)| i)
            .collect();
        let height = height.min(if compact { 176.0 } else { 268.0 });
        if indices.is_empty() {
            let area = row(ui, height);
            let p = ui.painter();
            let mid = area.center();
            let (glyph, title, hint) = if self.muted_only {
                (
                    icons::BELL_SLASH,
                    "暂无静音应用",
                    "选择「仅静音」或为自定义规则打开静音",
                )
            } else {
                (
                    icons::SLIDERS_HORIZONTAL,
                    "暂无应用规则",
                    "点击「添加规则」，也可在进程列表中右键设置",
                )
            };
            icon(p, mid - vec2(0.0, 34.0), glyph, 29.0, t.accent);
            p.text(mid, Align2::CENTER_CENTER, title, strong(16.0), t.fg);
            p.text(
                mid + vec2(0.0, 28.0),
                Align2::CENTER_CENTER,
                hint,
                FontId::proportional(13.0),
                t.muted,
            );
            return;
        }
        let mut change = None;
        let step = if compact { 56.0 } else { 66.0 };
        ScrollArea::vertical()
            .id_salt(("application-list", self.muted_only))
            .auto_shrink([false, false])
            .max_height(height)
            .show_rows(ui, step, indices.len(), |ui, range| {
                for i in range {
                    let index = indices[i];
                    let entry = &entries[index];
                    let rect = row(ui, step);
                    if let Some(event) =
                        draw(ui, t, rect, entry, index, self.removing == Some(index))
                    {
                        change = Some(event);
                    }
                }
            });
        if let Some(change) = change {
            self.removing = None;
            match change {
                Change::Edit(i) => self.start_app(entries[i].name.clone(), entries[i].scope, false),
                Change::Confirm(selected) => self.removing = selected,
                Change::Delete(i) | Change::Toggle(i) => {
                    let mut updated = entries.to_vec();
                    if matches!(change, Change::Delete(_)) {
                        updated.remove(i);
                    } else {
                        updated[i].enabled = !updated[i].enabled;
                    }
                    self.apps = AppRules::new(updated)
                        .expect("停用或删除不影响规则有效性")
                        .into();
                }
            }
            ui.ctx().request_repaint();
        }
    }
}

fn draw(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    entry: &AppRule,
    i: usize,
    removing: bool,
) -> Option<Change> {
    let p = ui.painter();
    let left = rect.left_center();
    let right = rect.right_center() - vec2(8.0, 0.0);
    p.hline(rect.x_range(), rect.bottom(), t.divider());
    process_icon(p, left + vec2(17.0, 0.0), &entry.name, t, Some(31.0));
    let mut summary = entry
        .limits
        .map(description)
        .unwrap_or_else(|| "沿用全局阈值".to_owned());
    if entry.muted {
        summary.push_str("  ·  只记录，不通知");
    } else if entry.cooldown_minutes > 0 {
        summary = format!("冷却 {} 分钟  ·  {summary}", entry.cooldown_minutes);
    }
    let base = left + vec2(42.0, 0.0);
    let end = right.x - 158.0;
    let name_color = if entry.enabled { t.fg } else { t.muted };
    let mut name =
        egui::text::LayoutJob::simple_singleline(entry.name.clone(), strong(14.0), name_color);
    name.wrap = egui::text::TextWrapping::truncate_at_width(
        end - base.x
            - if entry.muted && entry.enabled {
                112.0
            } else {
                68.0
            },
    );
    let name = p.layout_job(name);
    let x = base.x + name.size().x + 8.0;
    p.galley(
        base - vec2(0.0, 11.0 + name.size().y * 0.5),
        name,
        name_color,
    );
    let badge = Rect::from_min_size(pos2(x, base.y - 21.0), vec2(49.0, 20.0));
    let color = if entry.scope == Scope::Group {
        t.blue
    } else {
        t.secondary
    };
    p.rect_filled(badge, 5, color.gamma_multiply(0.1));
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        entry.scope.label(),
        strong(11.5),
        color,
    );
    if entry.muted && entry.enabled {
        icon(
            p,
            badge.right_center() + vec2(14.0, 0.0),
            icons::BELL_SLASH,
            15.0,
            t.amber,
        );
        p.text(
            badge.right_center() + vec2(24.0, 0.0),
            Align2::LEFT_CENTER,
            "静音",
            strong(11.5),
            t.amber,
        );
    }
    let text = if !entry.enabled {
        "已停用  ·  现用全局规则"
    } else {
        &summary
    };
    let mut description = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(12.0),
        t.muted,
    );
    description.wrap = egui::text::TextWrapping::truncate_at_width(end - base.x);
    let description = p.layout_job(description);
    p.galley(
        base + vec2(0.0, 12.0 - description.size().y * 0.5),
        description,
        t.muted,
    );
    ui.interact(
        Rect::from_min_max(rect.min, pos2(end, rect.bottom())),
        ui.make_persistent_id(("app-summary", i)),
        egui::Sense::hover(),
    )
    .on_hover_text(format!(
        "{}  ·  {}\n{summary}",
        entry.name,
        entry.scope.label()
    ));
    let link = |center: f32, width: f32, title: &str, color: egui::Color32| {
        let bounds = Rect::from_center_size(right - vec2(center, 0.0), vec2(width, 30.0));
        let response = action(ui, bounds, ("rule-action", i, title));
        if response.hovered() || response.has_focus() {
            p.rect_filled(bounds, 7, color.gamma_multiply(0.12));
        }
        p.text(
            bounds.center(),
            Align2::CENTER_CENTER,
            title,
            strong(13.0),
            color,
        );
        response.clicked()
    };
    if removing {
        if link(111.0, 76.0, "确认删除", t.danger) {
            return Some(Change::Delete(i));
        }
        if link(32.0, 60.0, "保留", t.secondary) {
            return Some(Change::Confirm(None));
        }
    } else {
        if link(
            125.0,
            46.0,
            if entry.enabled { "停用" } else { "启用" },
            if entry.enabled { t.secondary } else { t.green },
        ) {
            return Some(Change::Toggle(i));
        }
        if link(74.0, 46.0, "编辑", t.blue) {
            return Some(Change::Edit(i));
        }
        if link(23.0, 46.0, "删除", t.danger) {
            return Some(Change::Confirm(Some(i)));
        }
    }
    None
}
