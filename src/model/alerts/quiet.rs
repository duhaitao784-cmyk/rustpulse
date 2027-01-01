//! 降噪只决定触发时是否通知。计时、峰值、快照与归档仍由同一套检测器处理。
use super::{AppRule, AppRules, Metric, Origin, Report, Rules, Scope, statistics::Period};
use chrono::{DateTime, NaiveDate, Utc};
use std::{collections::HashSet, sync::Arc, time::Duration};

pub const MAX_MINUTES: u16 = 24 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Suppression {
    Until(DateTime<Utc>),
    Session,
    Cooldown(u16),
}

impl Suppression {
    pub fn description(self, offset: &chrono::FixedOffset) -> String {
        match self {
            Self::Until(end) => format!(
                "静音至 {}",
                end.with_timezone(offset).format("%Y-%m-%d %T %:z")
            ),
            Self::Session => "静音至本次退出".into(),
            Self::Cooldown(minutes) => format!("通知冷却 {minutes} 分钟"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Normal,
    Manual,
    Temporary,
    Cooldown,
}

impl Category {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Manual, Self::Temporary, Self::Cooldown];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "正常提醒",
            Self::Manual => "主动静音",
            Self::Temporary => "限时静音",
            Self::Cooldown => "冷却抑制",
        }
    }
}

impl Origin {
    pub fn category(self) -> Category {
        match self.quiet {
            Some(Suppression::Cooldown(_)) => Category::Cooldown,
            Some(_) => Category::Temporary,
            None if self.muted => Category::Manual,
            None => Category::Normal,
        }
    }

    pub fn valid_at(self, trigger: DateTime<chrono::FixedOffset>) -> bool {
        match self.quiet {
            None => true,
            Some(Suppression::Session) => self.muted,
            Some(Suppression::Until(end)) => self.muted && end > trigger,
            Some(Suppression::Cooldown(m)) => self.muted && (1..=MAX_MINUTES).contains(&m),
        }
    }

    pub fn suppress(&mut self, reason: Suppression) {
        self.muted = true;
        self.quiet = Some(reason);
    }
}

/// 无截止时间的临时静音只在本进程内有效，绝不写入设置。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snooze {
    pub name: String,
    pub scope: Scope,
    pub until: Option<DateTime<Utc>>,
}

impl Snooze {
    pub fn active(&self, now: DateTime<Utc>) -> bool {
        self.until.is_none_or(|end| end > now)
    }

    pub fn reason(&self) -> Suppression {
        self.until.map_or(Suppression::Session, Suppression::Until)
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Snoozes(Vec<Snooze>);

impl Snoozes {
    pub fn restore(mut entries: Vec<Snooze>, now: DateTime<Utc>) -> Option<Self> {
        let mut seen = HashSet::new();
        for e in &entries {
            if e.until.is_none()
                || !AppRule::valid_name(&e.name)
                || !seen.insert((e.name.to_lowercase(), e.scope))
            {
                return None;
            }
        }
        entries.retain(|e| e.active(now));
        Some(Self(entries))
    }

    pub fn active(&self, now: DateTime<Utc>) -> impl Iterator<Item = &Snooze> {
        self.0.iter().filter(move |e| e.active(now))
    }

    pub fn find(&self, name: &str, scope: Scope, now: DateTime<Utc>) -> Option<&Snooze> {
        if self.0.is_empty() {
            return None;
        }
        let key = name.to_lowercase();
        self.active(now)
            .find(|e| e.scope == scope && e.name.to_lowercase() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Until(DateTime<Utc>),
    Session,
    Resume,
    Always,
    Unmute,
}

pub struct Change {
    pub name: String,
    pub scope: Scope,
    pub mode: Mode,
}

impl Change {
    /// 只修改选中应用与范围。写入时也对磁盘原规则单独执行，避免顺带保存其他临时阈值。
    pub fn apply(&self, rules: &Rules, now: DateTime<Utc>) -> Option<Rules> {
        if !AppRule::valid_name(&self.name) {
            return None;
        }
        let mut rules = rules.clone();
        let name = self.name.to_lowercase();
        let snoozes = Arc::make_mut(&mut rules.snoozes);
        snoozes.0.retain(|e| {
            e.active(now)
                && (self.mode == Mode::Unmute
                    || e.scope != self.scope
                    || e.name.to_lowercase() != name)
        });
        match self.mode {
            Mode::Until(_) | Mode::Session => {
                let until = match self.mode {
                    Mode::Until(end) if end <= now => return None,
                    Mode::Until(end) => Some(end),
                    _ => None,
                };
                snoozes.0.push(Snooze {
                    name: self.name.clone(),
                    scope: self.scope,
                    until,
                });
            }
            Mode::Resume => {}
            Mode::Always | Mode::Unmute => {
                let mute = self.mode == Mode::Always;
                let mut apps = rules.apps.entries().to_vec();
                if let Some(i) = rules.apps.index(&self.name, self.scope) {
                    let entry = &mut apps[i];
                    // 不隐式重新启用已停用的自定义检测。
                    if !entry.enabled && mute {
                        return None;
                    }
                    if entry.enabled {
                        entry.muted = mute;
                        if !mute && entry.limits.is_none() && entry.cooldown_minutes == 0 {
                            apps.remove(i);
                        }
                    }
                } else if mute {
                    apps.push(AppRule {
                        name: self.name.clone(),
                        scope: self.scope,
                        enabled: true,
                        limits: None,
                        muted: true,
                        cooldown_minutes: 0,
                    });
                }
                rules.apps = AppRules::new(apps)?.into();
            }
        }
        Some(rules)
    }
}

/// 用上次允许通知的时刻判断，期间被抑制的事件不延长窗口。预览与实时检测共用。
pub fn cooling(minutes: u16, elapsed: Duration) -> bool {
    elapsed < Duration::from_secs(u64::from(minutes) * 60)
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Preview {
    pub eligible: usize,
    pub kept: usize,
    pub excluded: usize,
}

impl Preview {
    /// 以选定应用近 7 个本地自然日的留存记录为样本。原来被冷却的事件也参加重新模拟。
    pub fn simulate(
        report: &Report,
        name: &str,
        scope: Scope,
        minutes: u16,
        today: NaiveDate,
    ) -> Self {
        let (from, through) = Period::Week.dates(today);
        let key = name.trim().to_lowercase();
        let mut result = Self::default();
        let mut previous = [None; Metric::ALL.len()];
        let rows = report.archive.rows(report.events.iter(), today);
        for event in rows.iter().rev() {
            let trigger = event.trigger.wall_at;
            if event.scope != scope
                || !(from..=through).contains(&trigger.date_naive())
                || event.name.to_lowercase() != key
            {
                continue;
            }
            if matches!(
                event.origin.category(),
                Category::Manual | Category::Temporary
            ) {
                result.excluded += 1;
                continue;
            }
            result.eligible += 1;
            let last = &mut previous[event.metric as usize];
            if last.is_some_and(|t| {
                cooling(
                    minutes,
                    trigger
                        .signed_duration_since(t)
                        .to_std()
                        .unwrap_or_default(),
                )
            }) {
                continue;
            }
            *last = Some(trigger);
            result.kept += 1;
        }
        result
    }
}
