//! 界面和复制报告共用单位及舍入规则。只读提醒本身，不查询当前同号进程。
use super::{Alert, AlertSnapshot, Scope, Status, duration_label};
use crate::{
    model::process_history::Readings,
    ui::{
        components::format_memory,
        pages::process_page::{format_cpu, format_rate},
    },
};
use std::fmt::Write;

pub(super) fn fields(data: Readings) -> [(&'static str, String); 4] {
    [
        ("CPU", format_cpu(data.cpu_percent)),
        ("内存工作集", format_memory(data.memory_bytes)),
        ("读取 I/O", format_rate(data.read_bytes_sec)),
        ("写入 I/O", format_rate(data.write_bytes_sec)),
    ]
}

pub(super) fn share(value: f64, total: f64) -> String {
    let percent = value / total * 100.0;
    if percent > 0.0 && percent < 0.1 {
        "<0.1%".to_owned()
    } else {
        format!("{percent:.1}%")
    }
}

pub(super) fn end_label(event: &Alert) -> &'static str {
    if event.status == Status::Stopped {
        "最后采样"
    } else if event.status == Status::Active {
        "最近采样"
    } else {
        "结束时间"
    }
}

pub(super) fn summary(event: &Alert, state: &str) -> String {
    let stamp = "%Y-%m-%d %T %:z";
    let mut duration = duration_label(event.duration);
    if event.duration.as_secs() >= 3600 {
        write!(duration, " {} 秒", event.duration.as_secs() % 60).unwrap();
    }
    let mut text = format!(
        "RustPulse · 资源提醒报告\n{}  ·  PID {}  ·  {}\n{}  ·  {} ≥ {}  ·  连续 {} 秒\n状态  {}\n开始超限  {}\n{}  {}\n持续时长  {duration}（截至最后一次确认超限的采样）",
        event.name,
        event.key.pid,
        event.scope.label(),
        event.origin.label(),
        event.metric.label(),
        event.metric.threshold(event.limit),
        event.seconds,
        state,
        event.start.format(stamp),
        end_label(event),
        event.last_high.format(stamp),
    );
    if let Some(reason) = event.origin.quiet {
        write!(
            text,
            "\n未通知原因  {}",
            reason.description(event.trigger.wall_at.offset())
        )
        .unwrap();
    }
    for (title, point) in [("触发快照", &event.trigger), ("峰值快照", &event.peak)] {
        write!(
            text,
            "\n\n{title}  {}  ·  {} {}",
            point.wall_at.format(stamp),
            event.metric.label(),
            event.metric.display(point.value)
        )
        .unwrap();
        for (label, value) in fields(point.readings) {
            write!(text, "\n{label}  {value}").unwrap();
        }
        if event.scope == Scope::Group {
            ranking(&mut text, event, point);
        }
    }
    if event.scope == Scope::Group {
        text.push_str("\n\n工作集合计可能重复计入共享内存。缺少成员读数的指标显示为 —。");
    }
    text
}

fn ranking(text: &mut String, event: &Alert, point: &AlertSnapshot) {
    write!(
        text,
        "\n{} 成员排行  ·  共 {} 个进程  ·  前 {} 名",
        event.metric.label(),
        point.members,
        point.top.len()
    )
    .unwrap();
    for (i, row) in point.top.iter().enumerate() {
        if let Some(value) = event.metric.reading(row.readings) {
            let root = if row.key == event.key {
                "（主进程）"
            } else {
                ""
            };
            write!(
                text,
                "\n{}. {}{}  ·  PID {}  ·  {}  ·  组内占比 {}",
                i + 1,
                row.name,
                root,
                row.key.pid,
                event.metric.display(value),
                share(value, point.value)
            )
            .unwrap();
        }
    }
}
