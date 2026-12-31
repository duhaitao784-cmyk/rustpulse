//! 按范围和完整进程名匹配。保存原拼写用于界面，查找时统一转为小写。
use super::{Limits, Metric, Rules, Scope};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppRule {
    pub name: String,
    pub scope: Scope,
    pub enabled: bool,
    /// 仅静音时不复制阈值，后续全局设置变更会自动生效。
    pub limits: Option<Limits>,
    pub muted: bool,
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
                || !entry
                    .limits
                    .map_or(entry.muted, |l| l.valid() && l.enabled())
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
    pub muted: bool,
}

impl Origin {
    pub fn label(self) -> &'static str {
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
}

impl Rules {
    pub fn effective(&self, name: &str, scope: Scope) -> Effective {
        let active = self.apps.active(name, scope);
        let limits = active.and_then(|rule| rule.limits);
        Effective {
            limits: limits.unwrap_or_else(|| self.limits(scope)),
            origin: Origin {
                custom: limits.is_some(),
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
