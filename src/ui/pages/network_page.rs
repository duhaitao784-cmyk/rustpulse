mod details;
mod list;
mod table;
mod toolbar;

use super::{Page, ProcessPage};
use crate::{
    model::{ProcessKey, network::NetworkSnapshot},
    ui::{
        LiveView,
        components::{icon, panel, row},
        theme::Theme,
    },
};
use egui::{Align2, FontId, Key, Modifiers, Pos2, Ui, vec2};
use egui_phosphor::regular as icons;
use list::{Category, ConnectionList, Family};

#[derive(Default)]
pub struct NetworkPage {
    list: ConnectionList,
    reset_scroll: bool,
    reveal_after: Option<f64>,
    copied: Option<(ProcessKey, std::time::Instant)>,
}

enum Open {
    Details(ProcessKey),
    Menu(ProcessKey, Pos2),
}

impl NetworkPage {
    pub fn update(&mut self, snapshot: NetworkSnapshot) {
        self.list.update(snapshot);
    }

    pub fn remove_owner(&mut self, pid: u32) {
        self.list.remove_owner(pid);
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        live: &mut LiveView,
        processes: &mut ProcessPage,
        shortcuts: bool,
    ) {
        let data = processes.data();
        let shortcuts = shortcuts && !processes.blocks_shortcuts();
        if shortcuts
            && self.list.query.is_empty()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.list.category = Category::All;
            self.list.family = Family::All;
            self.filter_changed();
        }
        self.list.rebuild(data);
        self.header(ui, t, live);
        let small = ui.available_height() < 390.0;
        let gap = if small { 5.0 } else { 16.0 };
        ui.add_space(gap);
        self.categories(ui, t, small);
        ui.add_space(gap);
        let narrow = ui.available_width() < 690.0;
        let bar = row(
            ui,
            if !narrow {
                38.0
            } else if small {
                70.0
            } else {
                80.0
            },
        );
        self.search(ui, bar, t, shortcuts);
        ui.add_space(gap);
        self.list.rebuild(data);

        let available = ui.available_height() - 2.0;
        let focus = self.list.focused(data);
        let detail_height = if narrow {
            224.0
        } else {
            (available * 0.38).clamp(174.0, 218.0)
        };
        let min_height = if narrow { 442.0 } else { 374.0 };
        let space = if available >= min_height {
            detail_height + gap
        } else {
            0.0
        };
        let show_details = space > 0.0
            && focus.is_some()
            && self
                .reveal_after
                .is_none_or(|at| ui.input(|i| i.time >= at));
        let height = if show_details {
            available - space
        } else {
            available
        };
        let table = row(ui, height.max(116.0));
        let mut open = self.table(ui, t, table, live, data, space);
        if let Some(entry) = focus.filter(|_| show_details) {
            ui.add_space(gap);
            let rect = row(ui, detail_height);
            if let Some(key) = self.details(ui, rect, t, entry, data) {
                open = Some(Open::Details(key));
            }
        }
        if let Some(open) = open {
            match open {
                Open::Details(key) => processes.open_owner(key, table.center(), true),
                Open::Menu(key, at) => processes.open_owner(key, at, false),
            }
            ui.ctx().request_repaint();
        }
    }

    fn filter_changed(&mut self) {
        self.list.filter_changed();
        self.reset_scroll = true;
        self.reveal_after = None;
    }

    fn header(&self, ui: &mut Ui, t: Theme, live: &mut LiveView) {
        let top = live.header(ui, Page::Network, t);
        let p = ui.painter();
        if !self.list.failures.is_empty() {
            let text = if self.list.failures.len() == 4 {
                "网络采集失败"
            } else {
                "部分网络数据缺失"
            };
            let rect = p.text(
                top.right_center(),
                Align2::RIGHT_CENTER,
                text,
                FontId::proportional(13.0),
                t.amber,
            );
            icon(
                p,
                rect.left_center() - vec2(13.0, 0.0),
                icons::WARNING_CIRCLE,
                16.0,
                t.amber,
            );
            ui.interact(
                rect,
                ui.make_persistent_id("network-warning"),
                egui::Sense::hover(),
            )
            .on_hover_text(
                self.list
                    .failures
                    .iter()
                    .map(|(name, code)| format!("{name} 读取失败（{code}）"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        } else if let Some(sample) = live.latest() {
            p.text(
                top.right_center(),
                Align2::RIGHT_CENTER,
                format!("采样于 {}", sample.local_time),
                FontId::proportional(13.0),
                t.muted,
            );
        }
    }
}
