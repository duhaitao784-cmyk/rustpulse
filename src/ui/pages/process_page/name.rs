use super::{action, icon, strong, tree::Row};
use crate::{model::Process, ui::theme::Theme};
use egui::{Align2, FontId, Rect, Response, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

/// 箭头拥有独立的点击区域，单击或双击均不触发行操作。
pub(super) fn draw(
    ui: &Ui,
    cell: Rect,
    proc: &Process,
    branch: Option<Row>,
    members: usize,
    t: Theme,
) -> Option<Response> {
    let p = ui.painter();
    let y = cell.center().y;
    let mut x = cell.left() + 17.0;
    let mut right = cell.right() - 10.0;
    let mut toggle = None;
    let mut badge = None;
    let compact = branch.is_some() && cell.width() < 220.0;
    if let Some(row) = branch {
        let indent = if compact { 15.0 } else { 22.0 };
        // 给进程名称保留空间。即使层级很深也不能挤到 PID 栏。
        let reserve = if compact { 116.0 } else { 174.0 };
        let limit = ((cell.width() - reserve) / indent).clamp(2.0, u32::BITS as f32) as usize;
        let depth = row.depth.min(limit);
        let guide = Stroke::new(1.25, t.muted.gamma_multiply(0.5));
        for level in 0..depth {
            if level == 0 && row.depth > limit {
                p.text(
                    pos2(x, y),
                    Align2::CENTER_CENTER,
                    "…",
                    strong(13.0),
                    t.muted,
                );
                x += indent;
                continue;
            }
            let parent = level + 1 == depth;
            let more = row.guides & (1 << (depth - level - 1)) != 0;
            if more || parent {
                p.vline(x, cell.top()..=if more { cell.bottom() } else { y }, guide);
            }
            if parent {
                let end = x + indent + if row.children == 0 { 6.0 } else { -8.0 };
                p.hline(x..=end, y, guide);
            }
            x += indent;
        }
        if row.children > 0 {
            let center = pos2(x, y);
            let target = Rect::from_center_size(center, vec2(26.0, cell.height().min(30.0)));
            let response = action(ui, target, ("branch", proc.key));
            let hover = response.hovered() || response.has_focus();
            if row.expanded {
                p.vline(x, y + 10.0..=cell.bottom(), guide);
            }
            if hover {
                p.rect_filled(target.shrink(2.0), 5, t.accent.gamma_multiply(0.13));
            }
            icon(
                p,
                center,
                if row.expanded {
                    icons::CARET_DOWN
                } else {
                    icons::CARET_RIGHT
                },
                16.0,
                if hover || row.expanded {
                    t.accent
                } else {
                    t.secondary
                },
            );
            toggle = Some(response.on_hover_text(format!(
                "{} · 当前视图中有 {} 个直接子进程{}",
                if row.expanded { "折叠" } else { "展开" },
                row.children,
                if row.depth > limit {
                    format!(" · 第 {} 层", row.depth + 1)
                } else {
                    String::new()
                }
            )));
        }
        // 筛选可能隐藏全部子行，仍要标明此处显示的是整组读数。
        if members > 1 || row.children > 0 {
            let number = if members > 1 {
                format!("共 {members}")
            } else {
                row.children.to_string()
            };
            let ink = if members > 1 { t.accent } else { t.secondary };
            let text = p.layout_no_wrap(number, strong(12.0), ink);
            let width = (text.size().x + 12.0).max(22.0);
            if right - x - width >= if compact { 48.0 } else { 88.0 } {
                right -= width + 8.0;
                badge = Some((text, width, ink));
            }
        }
        x += 14.0;
    }
    if !compact {
        let side = if cell.height() < 36.0 { 22.0 } else { 26.0 };
        let logo = pos2(x + side * 0.5, y);
        process_icon(p, logo, &proc.name, t, Some(side));
        x += side + 10.0;
    }
    let fg = if branch.is_some_and(|r| r.context) {
        t.muted
    } else {
        t.fg
    };
    let mut job =
        egui::text::LayoutJob::simple_singleline(proc.name.clone(), FontId::proportional(14.0), fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(1.0));
    let text = p.layout_job(job);
    if let Some((number, width, ink)) = badge {
        let at = pos2(x + text.size().x + 8.0 + width * 0.5, y);
        let fill = if members > 1 { t.brand } else { t.muted };
        p.rect_filled(
            Rect::from_center_size(at, vec2(width, 19.0)),
            6,
            fill.gamma_multiply(0.14),
        );
        p.galley(at - number.size() * 0.5, number, ink);
    }
    p.galley(pos2(x, y - text.size().y * 0.5), text, fg);
    toggle
}

/// 各页共用同一进程图标。紧凑表格中省略底板，给程序名留出空间。
pub(in crate::ui::pages) fn process_icon(
    p: &egui::Painter,
    center: egui::Pos2,
    name: &str,
    t: Theme,
    tile: Option<f32>,
) {
    let (glyph, color) = match name.to_ascii_lowercase().as_str() {
        "rustpulse.exe" | "rustpulse" => {
            crate::ui::brand::application(p, center, tile.unwrap_or(18.0));
            return;
        }
        "chrome.exe" => (icons::GOOGLE_CHROME_LOGO, t.amber),
        "java.exe" | "javaw.exe" => (icons::COFFEE, t.amber),
        "msedge.exe" | "msedgewebview2.exe" | "firefox.exe" => (icons::GLOBE, t.blue),
        "code.exe" | "codex.exe" | "rustc.exe" | "cargo.exe" => (icons::CODE, t.purple),
        "wechat.exe" | "weixin.exe" => (icons::WECHAT_LOGO, t.green),
        "explorer.exe" => (icons::FOLDER_OPEN, t.amber),
        "windowsterminal.exe" | "cmd.exe" | "pwsh.exe" | "powershell.exe" | "conhost.exe" => {
            (icons::TERMINAL_WINDOW, t.green)
        }
        "onedrive.exe" => (icons::CLOUD, t.blue),
        "system" | "dwm.exe" | "winlogon.exe" | "csrss.exe" => (icons::WINDOWS_LOGO, t.blue),
        "svchost.exe" | "services.exe" | "runtimebroker.exe" => (icons::GEAR_SIX, t.secondary),
        "msmpeng.exe" | "securityhealthservice.exe" => (icons::SHIELD_CHECK, t.green),
        "notepad.exe" => (icons::NOTEPAD, t.purple),
        _ => (icons::APP_WINDOW, t.secondary),
    };
    let size = if let Some(side) = tile {
        p.rect_filled(
            Rect::from_center_size(center, vec2(side, side)),
            side * 0.25,
            color.gamma_multiply(0.11),
        );
        (side * 0.63).clamp(18.0, 27.0)
    } else {
        18.0
    };
    icon(p, center, glyph, size, color);
}
