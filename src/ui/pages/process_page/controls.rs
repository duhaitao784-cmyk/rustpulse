mod dialogs;
mod history;
mod menu;
pub use history::Replay;

use crate::{
    actions::{self, Access, Action, ActionError},
    model::{Process, ProcessKey, alerts::Scope},
    ui::{LiveView, theme::Theme},
};
use egui::{Align2, Context, Frame, Order, Pos2, RichText, Ui, vec2};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct ProcessControls {
    panel: Option<Panel>,
    pub(super) alert_rule: Option<(String, Scope)>,
    pending: Option<Pending>,
    notice: Option<Notice>,
}

struct Panel {
    process: Process,
    rule_scope: Scope,
    history: history::History,
    access: Access,
    view: View,
    unavailable: Option<ActionError>,
    copied_until: Option<Instant>,
}

#[derive(Clone, Copy)]
enum View {
    Menu(Pos2),
    Details,
    History,
    Confirm,
}

enum Intent {
    AlertRule,
    Details,
    History,
    GroupHistory,
    Confirm,
    Run(Action),
    Close,
}

struct Pending {
    key: ProcessKey,
    action: Action,
    result: Receiver<Result<(), ActionError>>,
}

struct Notice {
    message: String,
    error: bool,
    until: Instant,
}

impl ProcessControls {
    pub fn is_open(&self) -> bool {
        self.panel.is_some()
    }

    pub fn open(&mut self, process: &Process, at: Pos2, details: bool, grouped: bool) {
        if let Some(panel) = self.open_view(
            process,
            if details {
                View::Details
            } else {
                View::Menu(at)
            },
        ) && grouped
        {
            panel.rule_scope = Scope::Group;
        }
    }

    pub fn open_history(&mut self, process: &Process, grouped: bool) {
        if process.key.started.is_none() {
            return;
        }
        let Some(panel) = self.open_view(process, View::History) else {
            return;
        };
        if grouped {
            panel.history.scope = history::Scope::Group;
        }
    }

    fn open_view(&mut self, process: &Process, view: View) -> Option<&mut Panel> {
        if self.pending.is_some() {
            return None;
        }
        self.notice = None;
        let access = actions::inspect(process.key);
        Some(
            self.panel.insert(Panel {
                process: process.clone(),
                rule_scope: Scope::Single,
                history: history::History::default(),
                unavailable: matches!(access.path, Err(ActionError::Gone | ActionError::Changed))
                    .then_some(ActionError::Gone),
                copied_until: None,
                access,
                view,
            }),
        )
    }

    // 快照继续更新，菜单和弹窗始终跟随原来的进程实例，与列表行号无关。
    pub fn update(&mut self, data: &[Process]) {
        let Some(panel) = &mut self.panel else { return };
        let key = panel.process.key;
        // 整轮失败时显示采集中断。单个进程的启动时间短暂不可读时保留最后的可信读数。
        if data.is_empty() {
            return;
        }
        panel.unavailable = match data.iter().find(|p| p.key.pid == key.pid) {
            Some(process)
                if process.key == key && (key.started.is_some() || panel.unavailable.is_none()) =>
            {
                panel.process.clone_from(process);
                None
            }
            Some(process) if process.key.started.is_none() => Some(ActionError::Unverified),
            _ => Some(ActionError::Gone),
        };
    }

    pub fn show(
        &mut self,
        ui: &Ui,
        t: Theme,
        live: &LiveView,
        visible: bool,
    ) -> Option<ProcessKey> {
        // 采集失败时撤下菜单和确认框，不能把暂时缺失的快照解释成进程已退出。
        let reviewing = self
            .panel
            .as_ref()
            .is_some_and(|p| matches!(p.view, View::History));
        if !visible || (live.error.is_some() && !reviewing) {
            self.panel = None;
        }
        if let Some(panel) = &mut self.panel {
            panel.history.sync(live, panel.process.key);
            let next = match panel.view {
                View::Menu(at) => menu::show(ui, t, panel, at),
                View::Details => dialogs::details(ui.ctx(), t, panel, live),
                View::History => history::show(ui.ctx(), t, panel, live),
                View::Confirm => dialogs::confirm(ui.ctx(), t, panel),
            };
            if let Some(intent) = next {
                match intent {
                    Intent::AlertRule => {
                        self.alert_rule = Some((panel.process.name.clone(), panel.rule_scope));
                        self.panel = None;
                    }
                    Intent::Details => panel.view = View::Details,
                    Intent::History => panel.view = View::History,
                    Intent::GroupHistory => {
                        panel.history.scope = history::Scope::Group;
                        panel.view = View::History;
                    }
                    Intent::Confirm => panel.view = View::Confirm,
                    Intent::Close => self.panel = None,
                    Intent::Run(action) => {
                        let key = panel.process.key;
                        self.panel = None;
                        self.start(ui.ctx(), key, action);
                    }
                }
                ui.ctx().request_repaint();
            }
        }
        self.feedback(ui.ctx(), t)
    }

    fn start(&mut self, ctx: &Context, key: ProcessKey, action: Action) {
        // Shell 调用和等待退出都可能耗时，独立于采集线程与窗口线程执行。
        let (send, result) = mpsc::channel();
        let repaint = ctx.clone();
        let spawned = thread::Builder::new()
            .name("rustpulse-action".into())
            .spawn(move || {
                let _ = send.send(actions::execute(action, key));
                repaint.request_repaint();
            });
        if spawned.is_err() {
            self.notify("无法启动操作线程，请重试".into(), true);
        } else {
            self.pending = Some(Pending {
                key,
                action,
                result,
            });
        }
    }

    fn notify(&mut self, message: String, error: bool) {
        self.notice = Some(Notice {
            message,
            error,
            until: Instant::now() + Duration::from_secs(4),
        });
    }

    fn feedback(&mut self, ctx: &Context, t: Theme) -> Option<ProcessKey> {
        let mut ended = None;
        if let Some(work) = &self.pending {
            let result = match work.result.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(ActionError::Failed)),
            };
            if let Some(result) = result {
                let (action, key) = (work.action, work.key);
                self.pending = None;
                let message = match result {
                    Ok(()) if action == Action::Terminate => {
                        ended = Some(key);
                        format!("已结束进程  ·  PID {}", key.pid)
                    }
                    Ok(()) => "已在资源管理器中选中文件".to_owned(),
                    Err(error) => {
                        if matches!(error, ActionError::Gone | ActionError::Changed) {
                            ended = Some(key);
                        }
                        format!("{}  ·  PID {}", error.message(), key.pid)
                    }
                };
                self.notify(message, result.is_err());
                ctx.request_repaint();
            }
        }
        let now = Instant::now();
        let (text, color) = if let Some(work) = &self.pending {
            ctx.request_repaint_after(Duration::from_millis(250));
            let label = if work.action == Action::Reveal {
                "正在定位文件…"
            } else {
                "正在等待进程退出…"
            };
            (label, t.secondary)
        } else if let Some(n) = &self.notice
            && now < n.until
        {
            ctx.request_repaint_after(n.until - now);
            (n.message.as_str(), if n.error { t.danger } else { t.green })
        } else {
            self.notice = None;
            return ended;
        };
        egui::Area::new(egui::Id::unique("process-feedback"))
            .order(Order::Foreground)
            .interactable(false)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -56.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(13)
                    .corner_radius(9)
                    .fill(t.surface)
                    .stroke(t.border())
                    .show(ui, |ui| {
                        ui.set_max_width(ctx.content_rect().width() - 70.0);
                        ui.label(RichText::new(text).color(color).size(14.0));
                    });
            });
        ended
    }
}

impl Panel {
    fn allowed(&self, action: Action) -> Result<(), ActionError> {
        if let Some(reason) = self.unavailable {
            return Err(reason);
        }
        match action {
            Action::Reveal => self.access.path.as_ref().map(|_| ()).map_err(|e| *e),
            Action::Terminate => self.access.terminate,
        }
    }
}

fn identity(ui: &mut Ui, t: Theme, target: &Panel, compact: bool) {
    use crate::ui::{components::row, theme::strong};
    use egui::FontId;
    let process = &target.process;
    let rect = row(ui, if compact { 50.0 } else { 68.0 });
    let size = if compact { 33.0 } else { 42.0 };
    let center = rect.left_center() + vec2(if compact { 25.0 } else { 33.0 }, 0.0);
    let p = ui.painter();
    if !compact {
        p.rect_filled(rect, 10, t.surface);
    }
    super::process_icon(p, center, &process.name, t, Some(size));
    let start = center + vec2(size / 2.0 + 11.0, 0.0);
    let font = strong(if compact { 14.0 } else { 17.0 });
    let mut job = egui::text::LayoutJob::simple_singleline(process.name.clone(), font, t.fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - start.x - 10.0);
    let title = p.layout_job(job);
    if title.elided {
        ui.interact(
            rect,
            ui.make_persistent_id("full-name"),
            egui::Sense::hover(),
        )
        .on_hover_text(&process.name);
    }
    p.galley(
        start - vec2(0.0, if compact { 19.0 } else { 23.0 }),
        title,
        t.fg,
    );
    let id = p.text(
        start + vec2(0.0, 11.0),
        Align2::LEFT_CENTER,
        format!("PID {}", process.key.pid),
        FontId::monospace(12.0),
        t.muted,
    );
    let (status, color) = match target.unavailable {
        Some(ActionError::Gone) => ("已退出", t.muted),
        Some(_) => ("身份待核实", t.amber),
        None => super::state_label(process.state, t),
    };
    p.circle_filled(id.right_center() + vec2(14.0, 0.0), 3.0, color);
    p.text(
        id.right_center() + vec2(23.0, 0.0),
        Align2::LEFT_CENTER,
        status,
        FontId::proportional(12.0),
        color,
    );
}
