//! 冷却时长也是应用规则草稿的一部分。预览不会提交规则、确认提醒或重置检测器。
use super::*;
use crate::model::alerts::quiet::{MAX_MINUTES, Preview};
use chrono::{Local, NaiveDate};

pub(super) struct Cooldown {
    input: String,
    policy: Policy,
    sample: Option<Sample>,
}

struct Sample {
    date: NaiveDate,
    last_id: u64,
    archived: usize,
    minutes: u16,
    preview: Preview,
}

impl Cooldown {
    pub(super) fn new(minutes: u16, policy: Policy) -> Self {
        let minutes = if policy == Policy::Cooldown && minutes == 0 {
            10
        } else {
            minutes
        };
        Self {
            input: minutes.to_string(),
            policy,
            sample: None,
        }
    }

    fn values(&self) -> Result<u16, &'static str> {
        let minutes = self
            .input
            .parse::<u16>()
            .ok()
            .filter(|&m| m <= MAX_MINUTES)
            .ok_or("请输入 0 至 1440 的整数，单位为分钟。")?;
        if minutes == 0 && self.policy == Policy::Cooldown {
            return Err("仅冷却需至少 1 分钟。若不再需要，可停用或删除这条规则。");
        }
        Ok(minutes)
    }

    fn sample(&mut self, report: &Report, name: &str, scope: Scope, minutes: u16) -> &Preview {
        let date = Local::now().date_naive();
        let last_id = report.last_id;
        let archived = report.archive.finished.len();
        if self.sample.as_ref().is_none_or(|prev| {
            prev.minutes != minutes
                || prev.date != date
                || prev.last_id != last_id
                || prev.archived != archived
        }) {
            self.sample = Some(Sample {
                date,
                last_id,
                archived,
                minutes,
                preview: Preview::simulate(report, name, scope, minutes, date),
            });
        }
        &self.sample.as_ref().unwrap().preview
    }

    fn field(&mut self, ui: &mut Ui, t: Theme, compact: bool) {
        let bar = row(ui, if compact { 38.0 } else { 50.0 });
        let rail = Rect::from_center_size(bar.center(), vec2(bar.width(), 34.0));
        ui.painter().rect_filled(rail, 9, t.rail);
        let width = (rail.width() - 6.0) / 6.0;
        for (i, (label, value)) in [
            ("不限制", "0"),
            ("1 分钟", "1"),
            ("5 分钟", "5"),
            ("10 分钟", "10"),
            ("30 分钟", "30"),
            ("1 小时", "60"),
        ]
        .into_iter()
        .enumerate()
        {
            let area = Rect::from_min_size(
                rail.min + vec2(3.0 + i as f32 * width, 3.0),
                vec2(width, 28.0),
            );
            if segment(
                ui,
                t,
                area,
                ("cooldown-minutes", i),
                label,
                (self.input == value).then_some(t.accent),
            )
            .clicked()
            {
                self.input = value.to_owned();
                ui.ctx().request_repaint();
            }
        }
        let line = row(ui, if compact { 42.0 } else { 54.0 });
        let field =
            Rect::from_center_size(line.right_center() - vec2(58.0, 0.0), vec2(116.0, 34.0));
        let id = ui.make_persistent_id("cooldown-minutes-input");
        let stroke = if ui.memory(|m| m.has_focus(id)) {
            Stroke::new(1.0, t.accent)
        } else {
            t.border()
        };
        let p = ui.painter();
        p.text(
            line.left_center(),
            Align2::LEFT_CENTER,
            "自定义时长",
            strong(14.0),
            t.fg,
        );
        p.text(
            line.left_center() + vec2(89.0, 0.0),
            Align2::LEFT_CENTER,
            "CPU 与内存分别计时",
            FontId::proportional(12.5),
            t.muted,
        );
        p.rect(field, 8, t.bg, stroke, StrokeKind::Inside);
        p.text(
            field.right_center() - vec2(10.0, 0.0),
            Align2::RIGHT_CENTER,
            "分钟",
            FontId::proportional(13.0),
            t.muted,
        );
        let edit = Rect::from_min_max(field.min + vec2(10.0, 0.0), field.max - vec2(44.0, 0.0));
        ui.place(
            edit,
            TextEdit::singleline(&mut self.input)
                .id(id)
                .font(FontId::proportional(15.0))
                .text_color(t.fg)
                .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(0, 7)))
                .min_size(edit.size())
                .desired_width(edit.width())
                .char_limit(6),
        );
    }
}

impl Form {
    pub(in super::super) fn cancel_cooldown(&mut self) -> bool {
        self.cooldown.take().is_some()
    }

    pub(super) fn cooldown_button(&mut self, ui: &Ui, t: Theme, head: Rect) {
        let rect = Rect::from_center_size(head.center() + vec2(19.0, 0.0), vec2(148.0, 28.0));
        let response = action(ui, rect, "edit-cooldown").on_hover_text(
            "设置通知冷却时间，预览近 7 天可减少的提醒次数。静音时优先遵循静音规则。",
        );
        let p = ui.painter();
        let hover = response.hovered() || response.has_focus();
        p.rect_filled(
            rect,
            7,
            t.blue.gamma_multiply(if hover { 0.15 } else { 0.08 }),
        );
        icon(
            p,
            rect.left_center() + vec2(16.0, 0.0),
            icons::TIMER,
            16.0,
            t.blue,
        );
        let title = match self.cooldown_minutes {
            0 => "通知冷却".to_owned(),
            n => format!("冷却 {n} 分钟"),
        };
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            title,
            strong(13.0),
            t.blue,
        );
        icon(
            p,
            rect.right_center() - vec2(14.0, 0.0),
            icons::CARET_RIGHT,
            13.0,
            t.blue,
        );
        if response.clicked() {
            self.cooldown = Some(Cooldown::new(self.cooldown_minutes, self.policy));
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn edit_cooldown(&mut self, ui: &mut Ui, t: Theme, compact: bool, report: &Report) {
        let draft = self.cooldown.as_mut().unwrap();
        let header = row(ui, if compact { 32.0 } else { 42.0 });
        let p = ui.painter();
        icon(
            p,
            header.left_center() + vec2(12.0, 0.0),
            icons::TIMER,
            24.0,
            t.accent,
        );
        p.text(
            header.left_center() + vec2(33.0, 0.0),
            Align2::LEFT_CENTER,
            "通知冷却",
            serif(20.0),
            t.fg,
        );
        let name = self.name.trim();
        let title = format!(
            "{}  ·  {}",
            self.scope.label(),
            if name.is_empty() {
                "尚未填写进程名"
            } else {
                name
            }
        );
        let mut job =
            egui::text::LayoutJob::simple_singleline(title.clone(), strong(13.0), t.secondary);
        job.wrap = egui::text::TextWrapping::truncate_at_width(header.width() - 131.0);
        let label = p.layout_job(job);
        p.galley(
            header.right_center() - vec2(label.size().x, label.size().y / 2.0),
            label,
            t.secondary,
        );
        ui.interact(
            header,
            ui.make_persistent_id("cooldown-name"),
            egui::Sense::hover(),
        )
        .on_hover_text(title);
        let hint = row(ui, if compact { 25.0 } else { 33.0 });
        ui.painter().text(
            hint.left_center(),
            Align2::LEFT_CENTER,
            "同名应用在冷却期间只保留记录，不重复提示。再次超限不会延长冷却。",
            FontId::proportional(12.5),
            t.secondary,
        );
        draft.field(ui, t, compact);
        ui.add_space(if compact { 4.0 } else { 10.0 });
        let area = row(ui, if compact { 106.0 } else { 148.0 });
        let values = draft.values();
        let preview = values
            .ok()
            .map(|minutes| draft.sample(report, name, self.scope, minutes));
        preview_card(ui, t, area, preview, report.archive.saving);
        let note = row(ui, if compact { 31.0 } else { 46.0 });
        let (msg, color) = match values {
            Err(error) => (error, t.danger),
            _ if self.policy == Policy::Mute && draft.policy != Policy::Cooldown
                || self.muted && draft.policy == Policy::Custom =>
            {
                ("当前规则已静音，解除静音后才按冷却时间通知。", t.amber)
            }
            _ => (
                "只模拟已有记录的通知频率，不预测阈值变化或系统横幅次数。",
                t.muted,
            ),
        };
        ui.painter().text(
            note.left_center(),
            Align2::LEFT_CENTER,
            msg,
            FontId::proportional(12.5),
            color,
        );
        let footer = row(ui, 36.0);
        let right = footer.right_center();
        let cancel = button(
            ui,
            t,
            Rect::from_center_size(right - vec2(168.0, 0.0), vec2(78.0, 36.0)),
            "取消",
            false,
        )
        .clicked();
        let ok = ui
            .add_enabled_ui(values.is_ok(), |ui| {
                button(
                    ui,
                    t,
                    Rect::from_center_size(right - vec2(58.0, 0.0), vec2(116.0, 36.0)),
                    "确定并返回",
                    true,
                )
                .clicked()
            })
            .inner;
        if ok && let Ok(minutes) = values {
            self.cooldown_minutes = minutes;
            self.policy = draft.policy;
        }
        if cancel || ok {
            self.cooldown = None;
            ui.ctx().request_repaint();
        }
    }
}

fn preview_card(ui: &Ui, t: Theme, area: Rect, preview: Option<&Preview>, saving: bool) {
    let p = ui.painter();
    let compact = area.height() < 120.0;
    p.rect_filled(area, 10, t.surface);
    let pad = if compact { 13.0 } else { 18.0 };
    let at = area.left_top() + vec2(pad, if compact { 18.0 } else { 24.0 });
    icon(p, at + vec2(9.0, 0.0), icons::CHART_BAR, 18.0, t.accent);
    p.text(
        at + vec2(25.0, 0.0),
        Align2::LEFT_CENTER,
        "近 7 天效果预览",
        strong(14.0),
        t.fg,
    );
    let mut source = if saving {
        "留存记录"
    } else {
        "仅本次运行"
    }
    .to_string();
    if let Some(sample) = preview
        && sample.excluded != 0
    {
        source.push_str(&format!("  ·  已排除 {} 次静音", sample.excluded));
    }
    p.text(
        pos2(area.right() - pad, at.y),
        Align2::RIGHT_CENTER,
        source,
        FontId::proportional(12.0),
        t.muted,
    );
    let mid = area.center().y + if compact { 13.0 } else { 18.0 };
    let Some(data) = preview.filter(|s| s.eligible > 0) else {
        let msg = if preview.is_some() {
            "没有可模拟的提醒记录"
        } else {
            "请输入有效的冷却时间"
        };
        p.text(
            pos2(area.center().x, mid),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.0),
            t.muted,
        );
        return;
    };
    let reduced = data.eligible - data.kept;
    let percent = reduced as f64 * 100.0 / data.eligible as f64;
    let ratio = if reduced > 0 && percent < 0.1 {
        "<0.1%".to_string()
    } else if percent > 99.9 && reduced < data.eligible {
        ">99.9%".to_string()
    } else {
        format!("{percent:.1}%")
    };
    let width = area.width() / 4.0;
    for (i, (label, value, color)) in [
        ("原可通知", format!("{} 次", data.eligible), t.fg),
        ("预计保留", format!("{} 次", data.kept), t.blue),
        ("预计减少", format!("{reduced} 次"), t.green),
        ("减少比例", ratio, t.green),
    ]
    .into_iter()
    .enumerate()
    {
        let center = pos2(area.left() + width * (i as f32 + 0.5), mid);
        p.text(
            center - vec2(0.0, if compact { 10.0 } else { 15.0 }),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.5),
            t.secondary,
        );
        p.text(
            center + vec2(0.0, if compact { 10.0 } else { 11.0 }),
            Align2::CENTER_CENTER,
            value,
            strong(if compact { 16.0 } else { 20.0 }),
            color,
        );
    }
    let track = Rect::from_min_max(
        area.left_bottom() + vec2(pad, -pad - 2.0),
        area.right_bottom() - vec2(pad, pad - 3.0),
    );
    p.rect_filled(track, 3, t.green);
    let w = track.width() * data.kept as f32 / data.eligible as f32;
    p.rect_filled(
        Rect::from_min_size(track.min, vec2(w, track.height())),
        3,
        t.blue,
    );
}
