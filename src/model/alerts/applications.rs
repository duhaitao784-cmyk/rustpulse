//! 按范围和完整进程名匹配。保存原拼写用于界面，查找时统一转为小写。
use super::{
    Limits, Metric, Rules, Scope,
    quiet::{MAX_MINUTES, Suppression},
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppRule {
    pub name: String,
    pub scope: Scope,
    pub enabled: bool,
    /// 仅静音或仅冷却时沿用对应范围的全局阈值。
    pub limits: Option<Limits>,
    #[serde(default, skip_serializing_if = "unlimited")]
    pub cooldown_minutes: u16,
    pub muted: bool,
}

fn unlimited(minutes: &u16) -> bool {
    *minutes == 0
}

impl AppRule {
    pub fn valid_name(name: &str) -> bool {
        !name.is_empty()
            && name == name.trim()
            && !name.ends_with('.')
            && name.encode_utf16().count() <= 255
            && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            && !name.chars().any(char::is_control)
    }
}

/// 应用规则只在配置变更时建立索引，采样和界面报告共享这一份。
#[derive(Default, Debug, PartialEq, Eq)]
pub struct AppRules {
    entries: Vec<AppRule>,
    by_name: HashMap<(Scope, String), usize>,
}

impl AppRules {
    pub fn new(entries: Vec<AppRule>) -> Option<Self> {
        let mut by_name = HashMap::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            if !AppRule::valid_name(&entry.name)
                || entry.cooldown_minutes > MAX_MINUTES
                || !entry
                    .limits
                    .map_or(entry.muted || entry.cooldown_minutes > 0, |l| {
                        l.valid() && l.enabled()
                    })
                || by_name
                    .insert((entry.scope, entry.name.to_lowercase()), index)
                    .is_some()
            {
                return None;
            }
        }
        Some(Self { entries, by_name })
    }

    pub fn entries(&self) -> &[AppRule] {
        &self.entries
    }

    /// 编辑时也要找到已停用的规则，避免重复创建。
    pub fn index(&self, name: &str, scope: Scope) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        self.by_name.get(&(scope, name.to_lowercase())).copied()
    }

    fn active(&self, name: &str, scope: Scope) -> Option<&AppRule> {
        let rule = &self.entries[self.index(name, scope)?];
        rule.enabled.then_some(rule)
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub custom: bool,
    /// 所有不通知的记录均为 true，旧版只有主动静音，没有附加原因。
    pub muted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet: Option<Suppression>,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match (self.custom, self.quiet) {
            (true, Some(Suppression::Cooldown(_))) => return "应用规则 · 冷却",
            (false, Some(Suppression::Cooldown(_))) => return "全局规则 · 冷却",
            (true, Some(_)) => return "应用规则 · 限时静音",
            (false, Some(_)) => return "全局规则 · 限时静音",
            _ => {}
        }
        match (self.custom, self.muted) {
            (true, true) => "应用规则 · 静音",
            (true, false) => "应用规则",
            (false, true) => "全局规则 · 静音",
            (false, false) => "全局规则",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Effective {
    pub limits: Limits,
    pub origin: Origin,
    pub cooldown_minutes: u16,
}

impl Rules {
    pub fn effective(&self, name: &str, scope: Scope) -> Effective {
        let active = self.apps.active(name, scope);
        let limits = active.and_then(|rule| rule.limits);
        Effective {
            limits: limits.unwrap_or_else(|| self.limits(scope)),
            cooldown_minutes: active.map_or(0, |rule| rule.cooldown_minutes),
            origin: Origin {
                custom: limits.is_some(),
                quiet: None,
                muted: active.is_some_and(|rule| rule.muted),
            },
        }
    }

    pub fn scope_enabled(&self, scope: Scope) -> bool {
        self.limits(scope).enabled()
            || self
                .apps
                .entries()
                .iter()
                .any(|r| r.scope == scope && r.enabled && r.limits.is_some())
    }

    pub fn has_custom_metric(&self, scope: Scope, metric: Metric) -> bool {
        self.apps.entries().iter().any(|r| {
            r.scope == scope && r.enabled && r.limits.and_then(|l| metric.limit(l)).is_some()
        })
    }
}
