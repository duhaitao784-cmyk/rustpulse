//! 在窗口最小化时也从采集端发出提醒。前台只用应用内提示，不抢焦点。
use crate::model::alerts::Notice;

#[cfg(windows)]
mod win;

pub fn sample_handler(
    cc: &eframe::CreationContext<'_>,
) -> impl FnMut(Option<Notice>) + Send + 'static {
    let ctx = cc.egui_ctx.clone();
    #[cfg(windows)]
    let desktop = win::Desktop::new(cc);
    move |notice| {
        ctx.request_repaint();
        if let Some(notice) = notice {
            #[cfg(windows)]
            if let Some(desktop) = &desktop {
                desktop.send(notice);
                return;
            }
            notice.complete(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }
}
