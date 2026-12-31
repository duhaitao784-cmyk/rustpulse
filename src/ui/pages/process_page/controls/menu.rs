use super::{Action, ActionError, Intent, Panel};
use crate::ui::{
    components::{action, icon, row},
    theme::Theme,
};
use egui::{
    Align2, FontId, Frame, Id, Popup, PopupCloseBehavior, PopupKind, Pos2, Sense, Ui, vec2,
};
use egui_phosphor::regular as icons;

pub(super) fn show(ui: &Ui, t: Theme, panel: &Panel, at: Pos2) -> Option<Intent> {
    let mut open = true;
    let popup = Popup::new(
        Id::unique(("process-menu", panel.process.key)),
        ui.ctx().clone(),
        at,
        ui.layer_id(),
    )
    .kind(PopupKind::Menu)
    .open_bool(&mut open)
    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
    .frame(
        Frame::popup(ui.style())
            .inner_margin(7)
            .corner_radius(12)
            .fill(t.panel)
            .stroke(t.border()),
    )
    .width(240.0)
    .show(|ui| {
        ui.set_width(226.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        super::identity(ui, t, panel, true);
        divider(ui, t);
        let details = item(ui, t, icons::INFO, "查看进程详情", Ok(()), false);
        let history = item(ui, t, icons::CHART_LINE_UP, "查看性能历史", Ok(()), false);
        let group = item(
            ui,
            t,
            icons::TREE_STRUCTURE,
            "查看进程组历史",
            panel
                .process
                .key
                .started
                .map(|_| ())
                .ok_or(ActionError::Unverified),
            false,
        );
        let rule = item(ui, t, icons::BELL, "设置应用提醒", Ok(()), false);
        let reveal = item(
            ui,
            t,
            icons::FOLDER_OPEN,
            "打开文件所在位置",
            panel.allowed(Action::Reveal),
            false,
        );
        divider(ui, t);
        let end = item(
            ui,
            t,
            icons::STOP_CIRCLE,
            "结束进程",
            panel.allowed(Action::Terminate),
            true,
        );
        if details {
            Some(Intent::Details)
        } else if history {
            Some(Intent::History)
        } else if group {
            Some(Intent::GroupHistory)
        } else if rule {
            Some(Intent::AlertRule)
        } else if reveal {
            Some(Intent::Run(Action::Reveal))
        } else if end {
            Some(Intent::Confirm)
        } else {
            None
        }
    });
    if !open {
        return Some(Intent::Close);
    }
    popup.and_then(|r| r.inner)
}

fn divider(ui: &mut Ui, t: Theme) {
    let rect = row(ui, 11.0);
    ui.painter()
        .hline(rect.shrink(3.0).x_range(), rect.center().y, t.border());
}

fn item(
    ui: &mut Ui,
    t: Theme,
    glyph: &str,
    label: &str,
    allowed: Result<(), ActionError>,
    danger: bool,
) -> bool {
    let rect = row(ui, 37.0);
    let p = ui.painter();
    let (color, clicked) = match allowed {
        Ok(()) => {
            let response = action(ui, rect, label);
            if response.hovered() || response.has_focus() {
                p.rect_filled(
                    rect,
                    7,
                    if danger {
                        t.danger.gamma_multiply(0.13)
                    } else {
                        t.surface
                    },
                );
            }
            (if danger { t.danger } else { t.fg }, response.clicked())
        }
        Err(reason) => {
            ui.interact(rect, ui.make_persistent_id(label), Sense::hover())
                .on_hover_text(reason.message());
            (t.muted.gamma_multiply(0.7), false)
        }
    };
    icon(p, rect.left_center() + vec2(20.0, 0.0), glyph, 19.0, color);
    p.text(
        rect.left_center() + vec2(40.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        color,
    );
    clicked
}
