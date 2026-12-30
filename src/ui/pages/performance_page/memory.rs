use crate::{
    model::Memory,
    ui::{
        components::format_memory,
        theme::{Theme, strong},
    },
};
use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};

pub(super) fn show(ui: &Ui, t: Theme, card: Rect, memory: Option<Memory>) {
    let p = ui.painter();
    let left = card.left() + 22.0;
    let right = card.right() - 22.0;
    let y = |offset| card.top() + offset;
    let details = memory.and_then(|m| m.details);
    p.text(
        pos2(left, y(32.0)),
        Align2::LEFT_CENTER,
        "内存详情",
        strong(17.0),
        t.fg,
    );
    p.text(
        pos2(right, y(32.0)),
        Align2::RIGHT_CENTER,
        format!("物理内存 {}", format_memory(memory.map(|m| m.total_bytes))),
        FontId::proportional(13.0),
        t.muted,
    );

    let bar = |offset: f32, fraction: Option<f32>, color: Color32| {
        let bounds = Rect::from_min_size(pos2(left, y(offset)), vec2(right - left, 12.0));
        p.rect_filled(bounds, 6, t.line);
        if let Some(ratio) = fraction {
            let width = bounds.width() * ratio.clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_size(bounds.min, vec2(width, 12.0)), 6, color);
        }
    };

    let label = |offset: f32, name: &str, value: String, color: Color32| {
        p.text(
            pos2(left, y(offset)),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(14.0),
            t.secondary,
        );
        p.text(
            pos2(right, y(offset)),
            Align2::RIGHT_CENTER,
            value,
            strong(15.0),
            color,
        );
    };
    label(
        81.0,
        "已使用",
        format_memory(memory.map(|m| m.used_bytes())),
        t.purple,
    );
    bar(102.0, memory.map(|m| m.percent() / 100.0), t.purple);
    label(
        137.0,
        "可用",
        format_memory(memory.map(|m| m.available_bytes)),
        t.fg,
    );
    p.hline(left..=right, y(164.0), t.border());

    let committed = details.map_or_else(
        || "—".into(),
        |d| {
            format!(
                "{} / {}",
                format_memory(Some(d.committed)),
                format_memory(Some(d.commit_limit))
            )
        },
    );
    label(193.0, "已提交 / 上限", committed, t.blue);
    bar(
        214.0,
        details
            .filter(|d| d.commit_limit > 0)
            .map(|d| d.committed as f32 / d.commit_limit as f32),
        t.blue,
    );
    ui.interact(
        Rect::from_min_max(pos2(left, y(170.0)), pos2(right, y(232.0))),
        ui.make_persistent_id("commit-charge"),
        Sense::hover(),
    )
    .on_hover_text("系统已承诺提供的虚拟内存及其上限。此数值与物理内存使用量分开统计。");

    let start = y(242.0);
    let height = (card.bottom() - 14.0 - start) / 4.0;
    for (i, (name, bytes, hint)) in [
        (
            "提交峰值",
            details.map(|d| d.commit_peak),
            "自系统启动以来，已提交内存的最高值",
        ),
        (
            "系统缓存",
            details.map(|d| d.system_cache),
            "Windows 报告的系统缓存，与可用内存可能重叠",
        ),
        (
            "分页池",
            details.map(|d| d.paged_pool),
            "内核中可以换出到磁盘的内存",
        ),
        (
            "非分页池",
            details.map(|d| d.nonpaged_pool),
            "内核中必须驻留在物理内存中的内存",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let top = start + i as f32 * height;
        if i > 0 {
            p.hline(left..=right, top, t.border());
        }
        label(
            top + height / 2.0 - card.top(),
            name,
            format_memory(bytes),
            t.fg,
        );
        ui.interact(
            Rect::from_min_size(pos2(left, top), vec2(right - left, height)),
            ui.make_persistent_id(("memory-detail", i)),
            Sense::hover(),
        )
        .on_hover_text(hint);
    }
}
