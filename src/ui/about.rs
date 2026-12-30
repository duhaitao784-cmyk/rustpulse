#[cfg(windows)]
use super::components::{action, icon};
use super::{
    VERSION, brand,
    components::{modal, row},
    theme::{Theme, strong},
};
#[cfg(windows)]
use crate::update::{Status, Updater};
#[cfg(windows)]
use egui::Button;
use egui::{Align2, Context, FontId, Rect, RichText, Ui, vec2};
#[cfg(windows)]
use egui_phosphor::regular as icons;

pub fn show(ctx: &Context, t: Theme, #[cfg(windows)] updater: &mut Updater) -> bool {
    let dialog = modal(ctx, t, "about", 20).show(ctx, |ui| {
        ui.set_width(396.0_f32.min(ctx.content_rect().width() - 64.0));
        ui.spacing_mut().item_spacing.y = 14.0;
        header(ui, t);
        if ctx.content_rect().height() >= 440.0 {
            details(ui, t);
        }
        #[cfg(windows)]
        {
            update_card(ui, t, &updater.status);
            controls(ui, t, updater)
        }
        #[cfg(not(windows))]
        ui.button("关闭").clicked()
    });
    let close = dialog.inner || dialog.should_close();
    #[cfg(windows)]
    {
        if matches!(updater.status, Status::Installing | Status::Restarting) {
            return false;
        }
        if close {
            updater.cancel();
        }
    }
    close
}

fn header(ui: &mut Ui, t: Theme) {
    let top = row(ui, 50.0);
    let p = ui.painter();
    brand::application(p, top.left_center() + vec2(21.0, 0.0), 42.0);
    p.text(
        top.left_center() + vec2(56.0, -12.0),
        Align2::LEFT_CENTER,
        "关于 RustPulse",
        strong(21.0),
        t.fg,
    );
    p.text(
        top.left_center() + vec2(56.0, 13.0),
        Align2::LEFT_CENTER,
        "轻量级 Windows 任务管理器",
        FontId::proportional(13.0),
        t.muted,
    );
    let label = p.layout_no_wrap(VERSION.into(), FontId::monospace(13.0), t.accent);
    let badge = Rect::from_center_size(
        top.right_center() - vec2(label.size().x * 0.5 + 10.0, 10.0),
        vec2(label.size().x + 20.0, 25.0),
    );
    p.rect_filled(badge, 13, t.accent.gamma_multiply(0.10));
    p.galley(badge.center() - label.size() * 0.5, label, t.accent);
}

fn details(ui: &mut Ui, t: Theme) {
    egui::Grid::new("about-details")
        .spacing([34.0, 6.0])
        .show(ui, |ui| {
            for (label, value) in [
                ("目标架构", std::env::consts::ARCH),
                ("界面框架", "egui + eframe"),
                ("进程与性能", "sysinfo · 本机采集"),
                ("系统信息", "本机硬件与系统版本"),
                ("网络连接", "TCP 与 UDP 端口查询"),
            ] {
                ui.label(RichText::new(label).size(13.0).color(t.muted));
                ui.label(RichText::new(value).size(14.0).color(t.fg));
                ui.end_row();
            }
        });
}

#[cfg(windows)]
fn update_card(ui: &mut Ui, t: Theme, status: &Status) {
    let mib = |n: usize| n as f64 / 1_048_576.0;
    let (glyph, color, title, note) = match status {
        Status::Idle => (
            icons::CLOUD_ARROW_DOWN,
            t.symbol,
            "版本更新".into(),
            "从 GitHub Releases 获取最新正式版".into(),
        ),
        Status::Checking => (
            icons::ARROWS_CLOCKWISE,
            t.accent,
            "正在检查更新…".into(),
            "正在连接 GitHub Releases".into(),
        ),
        Status::Current => (
            icons::CHECK_CIRCLE,
            t.green,
            "已是最新版本".into(),
            format!("当前版本 {VERSION}"),
        ),
        Status::Available(r) => (
            icons::CLOUD_ARROW_DOWN,
            t.accent,
            format!("发现新版本 {}", r.tag),
            format!("Windows x64  ·  {:.1} MiB  ·  绿色便携版", mib(r.size)),
        ),
        Status::Downloading { received, total } => {
            let percent = received * 100 / total;
            (
                icons::DOWNLOAD_SIMPLE,
                t.accent,
                if received == total {
                    "正在校验文件…".into()
                } else {
                    format!("正在下载  {percent}%")
                },
                format!("{:.1} / {:.1} MiB", mib(*received), mib(*total)),
            )
        }
        Status::Ready(package) => (
            icons::SHIELD_CHECK,
            t.green,
            format!("{} 已通过校验", package.release.tag),
            "重启后保留已保存的设置和日报，未保存的记录会清空".into(),
        ),
        Status::Installing | Status::Restarting => (
            icons::ARROWS_CLOCKWISE,
            t.accent,
            "正在更新并重启…".into(),
            "请勿移除程序所在的设备".into(),
        ),
        Status::Failed(message) => (
            icons::WARNING_CIRCLE,
            t.danger,
            "更新未完成".into(),
            (*message).into(),
        ),
    };
    let card = row(ui, 86.0);
    let p = ui.painter();
    p.rect_filled(card, 11, t.surface);
    let note = p.layout(
        note,
        FontId::proportional(13.0),
        t.secondary,
        card.width() - 56.0,
    );
    let y = if matches!(status, Status::Downloading { .. }) {
        23.0
    } else {
        41.0 - note.size().y * 0.5
    };
    let start = card.left_top() + vec2(46.0, y);
    icon(p, start - vec2(22.0, 0.0), glyph, 21.0, color);
    p.text(start, Align2::LEFT_CENTER, title, strong(15.0), color);
    p.galley(start + vec2(0.0, 13.0), note, t.secondary);
    if let Status::Downloading { received, total } = status {
        let mut bar = Rect::from_min_size(start + vec2(0.0, 42.0), vec2(card.width() - 62.0, 5.0));
        p.rect_filled(bar, 3, t.line);
        bar.set_width(bar.width() * *received as f32 / *total as f32);
        p.rect_filled(bar, 3, t.accent);
    }
}

#[cfg(windows)]
fn controls(ui: &mut Ui, t: Theme, updater: &mut Updater) -> bool {
    let (dismiss, primary) = match updater.status {
        Status::Idle => ("关闭", Some("检查更新")),
        Status::Current => ("关闭", Some("重新检查")),
        Status::Available(_) => ("稍后", Some("下载更新")),
        Status::Checking | Status::Downloading { .. } => ("取消", None),
        Status::Ready(_) => ("取消", Some("重启并更新")),
        Status::Installing | Status::Restarting => {
            row(ui, 36.0);
            return false;
        }
        Status::Failed(_) => ("关闭", Some("重试")),
    };
    let area = row(ui, 36.0);
    let link = Rect::from_min_size(area.min, vec2(106.0, 36.0));
    let click = action(ui, link, "release-notes");
    let ink = if click.hovered() || click.has_focus() {
        t.accent
    } else {
        t.secondary
    };
    icon(
        ui.painter(),
        link.left_center() + vec2(10.0, 0.0),
        icons::GITHUB_LOGO,
        19.0,
        ink,
    );
    ui.painter().text(
        link.left_center() + vec2(26.0, 0.0),
        Align2::LEFT_CENTER,
        "发布记录",
        strong(13.0),
        ink,
    );
    icon(
        ui.painter(),
        link.right_center() - vec2(12.0, 0.0),
        icons::ARROW_SQUARE_OUT,
        14.0,
        ink,
    );
    if click
        .on_hover_text("在浏览器中打开 GitHub Releases")
        .clicked()
    {
        open_releases();
    }
    let mut right = area.max;
    if let Some(label) = primary {
        let rect = Rect::from_min_size(area.right_top() - vec2(124.0, 0.0), vec2(124.0, 36.0));
        let button = Button::new(RichText::new(label).font(strong(14.0)).color(t.panel))
            .fill(t.accent)
            .stroke(egui::Stroke::NONE)
            .corner_radius(8);
        if ui.put(rect, button).clicked() {
            updater.advance();
            if matches!(updater.status, Status::Installing) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            ui.ctx().request_repaint();
        }
        right.x = rect.left() - 10.0;
    }
    let rect = Rect::from_min_max(right - vec2(84.0, 36.0), right);
    ui.put(
        rect,
        Button::new(RichText::new(dismiss).font(strong(14.0)).color(t.secondary))
            .fill(t.surface)
            .stroke(egui::Stroke::NONE)
            .corner_radius(8),
    )
    .clicked()
}

#[cfg(windows)]
fn open_releases() {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, w},
    };
    // SAFETY: 仅打开编译时确定的 HTTPS 地址，不使用接口返回的文本或参数。
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(crate::update::RELEASES),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}
