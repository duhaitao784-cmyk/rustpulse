use crate::{
    model::system::{SystemDrive, SystemInfo},
    ui::{
        components::{format_memory, icon_tile, panel, row},
        theme::{Theme, strong},
    },
};
use chrono::{DateTime, Local};
use egui::{Align2, FontId, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

struct Field {
    label: String,
    value: String,
    extra: Option<String>,
}

impl Field {
    fn new(label: &str, value: impl Into<String>) -> Self {
        let value = value.into();
        Self {
            label: label.into(),
            value: if value.is_empty() {
                "—".into()
            } else {
                value
            },
            extra: None,
        }
    }

    fn note(mut self, text: String) -> Self {
        if !text.is_empty() {
            if self.value == "—" {
                self.value = text;
            } else {
                self.extra = Some(text);
            }
        }
        self
    }
}

fn hardware(info: &SystemInfo) -> Vec<Field> {
    let mut fields = vec![
        Field::new("处理器", info.cpu.as_deref().unwrap_or_default()),
        Field::new(
            "核心与线程",
            [
                info.physical_cores.map(|n| format!("{n} 个物理核心")),
                info.logical_cpus.map(|n| format!("{n} 个逻辑处理器")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("  ·  "),
        ),
        Field::new(
            "物理内存",
            info.installed_bytes
                .map(|v| format!("已安装 {}", format_memory(Some(v))))
                .unwrap_or_default(),
        )
        .note(
            info.usable_bytes
                .map(|v| format!("系统可用总量 {}", format_memory(Some(v))))
                .unwrap_or_default(),
        ),
    ];
    if info.graphics.is_empty() {
        fields.push(Field::new("显卡", "—"));
    }
    for (i, gpu) in info.graphics.iter().enumerate() {
        let label = if info.graphics.len() == 1 {
            "显卡".into()
        } else {
            format!("显卡 {}", i + 1)
        };
        let mut field = Field::new(&label, &gpu.name);
        if let Some(bytes) = gpu.dedicated_bytes {
            field = field.note(format!("专用显存 {}", format_memory(Some(bytes))));
        }
        fields.push(field);
    }
    let drive = &info.drive;
    fields.extend([
        Field::new("主板型号", info.board.as_deref().unwrap_or_default()),
        Field::new("BIOS 版本", info.bios.as_deref().unwrap_or_default()),
        Field::new("系统磁盘", drive.model.as_deref().unwrap_or_default()).note(
            [drive.bus, drive.medium]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
        ),
    ]);
    fields
}

fn system_volume(drive: &SystemDrive) -> String {
    let size = drive.volume_bytes.map(|bytes| format_memory(Some(bytes)));
    [
        drive.mount.as_deref(),
        drive.file_system.as_deref(),
        size.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("  ·  ")
}

fn software(info: &SystemInfo) -> Vec<Field> {
    let architecture = match info.arch.as_str() {
        "x86_64" | "aarch64" => format!("64 位  ·  {}", info.arch),
        "x86" | "arm" => format!("32 位  ·  {}", info.arch),
        _ => info.arch.clone(),
    };
    let boot_time = info
        .boot_time
        .and_then(|s| DateTime::from_timestamp(i64::try_from(s).ok()?, 0))
        .map(|t| {
            t.with_timezone(&Local)
                .format("%Y-%m-%d  %H:%M:%S")
                .to_string()
        });
    vec![
        Field::new("系统版本", info.os.as_deref().unwrap_or_default()),
        Field::new("版本号", info.version.as_deref().unwrap_or_default()),
        Field::new(
            "操作系统内部版本",
            info.build.as_deref().unwrap_or_default(),
        ),
        Field::new("体系结构", architecture),
        Field::new("系统分区", system_volume(&info.drive)),
        Field::new("上次启动", boot_time.unwrap_or_default()),
        Field::new("时区", Local::now().format("UTC%:z").to_string()),
    ]
}

pub(super) fn show(ui: &mut Ui, t: Theme, info: &SystemInfo) {
    let specs = hardware(info);
    let os = software(info);
    let wide = ui.available_width() >= 780.0;
    let gap = 16.0;
    let minimum = |fields: &[Field]| 72.0 + 46.0 * fields.len() as f32;
    let (left, right) = if wide {
        let height = (ui.available_height() - 2.0).max(minimum(&specs).max(minimum(&os)));
        let body = row(ui, height);
        let size = vec2((body.width() - gap) / 2.0, height);
        (
            Rect::from_min_size(body.min, size),
            Rect::from_min_size(body.min + vec2(size.x + gap, 0.0), size),
        )
    } else {
        let left = row(ui, minimum(&specs));
        ui.add_space(gap);
        (left, row(ui, minimum(&os)))
    };
    card(ui, t, left, "硬件配置", &specs, icons::CPU, t.purple);
    card(ui, t, right, "操作系统", &os, icons::WINDOWS_LOGO, t.blue);
}

fn card(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    title: &str,
    fields: &[Field],
    glyph: &str,
    color: egui::Color32,
) {
    let p = ui.painter();
    panel(p, rect, t);
    icon_tile(p, rect.min + vec2(34.0, 31.0), glyph, 32.0, color);
    p.text(
        rect.min + vec2(60.0, 31.0),
        Align2::LEFT_CENTER,
        title,
        strong(17.0),
        t.fg,
    );
    let step = (rect.height() - 72.0) / fields.len() as f32;
    for (i, field) in fields.iter().enumerate() {
        let top = rect.top() + 60.0 + step * i as f32;
        let right = rect.right() - 20.0;
        let left = rect.left() + 20.0;
        let center = top + step * 0.5;
        p.hline(left..=right, top, t.divider());
        let label = p.text(
            pos2(left, center),
            Align2::LEFT_CENTER,
            &field.label,
            FontId::proportional(14.0),
            t.muted,
        );
        let width = right - label.right() - 14.0;
        let line = |text: &str, y, size, color| {
            let mut job = egui::text::LayoutJob::simple_singleline(
                text.into(),
                FontId::proportional(size),
                color,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            let galley = p.layout_job(job);
            let elided = galley.elided;
            p.galley(
                pos2(right - galley.size().x, y - galley.size().y * 0.5),
                galley,
                color,
            );
            elided
        };
        let mut elided = line(
            &field.value,
            if field.extra.is_some() {
                center - 10.0
            } else {
                center
            },
            14.0,
            t.fg,
        );
        if let Some(extra) = &field.extra {
            elided |= line(extra, center + 11.0, 12.5, t.muted);
        }
        if elided {
            let full = match &field.extra {
                Some(note) => format!("{}\n{note}", field.value),
                None => field.value.clone(),
            };
            ui.interact(
                Rect::from_min_max(pos2(left, top), pos2(right, top + step)),
                ui.make_persistent_id((title, i)),
                Sense::hover(),
            )
            .on_hover_text(full);
        }
    }
}
