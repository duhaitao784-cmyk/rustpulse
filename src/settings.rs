//! 外观在切换时保存。提醒设置可整份写入，也可单独保存快捷静音变更。历史和日报分别控制保存。
pub(crate) mod appearance;
#[cfg(test)]
mod quiet_tests;

use crate::model::alerts::{
    AppRules, Limits, Rules,
    quiet::{Change, Mode, Snoozes},
};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

/// 从快捷方式启动时，工作目录可能与程序所在目录不同。只在保存时创建 data。
pub(crate) fn directory() -> io::Result<PathBuf> {
    std::env::current_exe()?
        .parent()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("data"))
        .ok_or_else(|| io::Error::other("无法确定程序所在目录"))
}

pub fn load(dir: &Path) -> io::Result<Rules> {
    read(&dir.join("alerts.ini"))
}

fn read(file: &Path) -> io::Result<Rules> {
    let input = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Rules::default()),
        Err(e) => return Err(e),
    };
    parse(&input).ok_or_else(|| io::Error::other("提醒设置无效"))
}

fn parse(text: &str) -> Option<Rules> {
    let mut fields = std::collections::HashMap::new();
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let (key, value) = line.split_once('=')?;
        if fields.insert(key.trim(), value.trim()).is_some() {
            return None;
        }
    }
    let limits = |prefix: &str| {
        let field = |name: &str| fields.get(format!("{prefix}{name}").as_str());
        Some(Limits {
            cpu_enabled: field("cpu_enabled")?.parse().ok()?,
            cpu_percent: field("cpu_percent")?.parse().ok()?,
            memory_enabled: field("memory_enabled")?.parse().ok()?,
            memory_mib: field("memory_mib")?.parse().ok()?,
            seconds: field("seconds")?.parse().ok()?,
        })
    };
    let rules = Rules {
        single: limits("")?,
        // 旧版没有进程组字段。只要出现一个，就要求整套字段齐全，避免应用残缺配置。
        group: if fields.keys().any(|key| key.starts_with("group_")) {
            limits("group_")?
        } else {
            Rules::default().group
        },
        desktop: fields.get("desktop")?.parse().ok()?,
        snoozes: match fields.get("snoozes") {
            Some(value) => {
                Snoozes::restore(serde_json::from_str(value).ok()?, chrono::Utc::now())?.into()
            }
            None => Default::default(),
        },
        apps: match fields.get("applications") {
            Some(value) => AppRules::new(serde_json::from_str(value).ok()?)?.into(),
            None => Default::default(),
        },
    };
    rules.valid().then_some(rules)
}

/// 快捷操作基于磁盘中的规则做增量更新，避免把仅本次应用的草稿一起保存。
pub fn save_quiet(dir: &Path, change: &Change) -> io::Result<()> {
    let now = chrono::Utc::now();
    let saved = load(dir)?;
    if change.mode == Mode::Session
        && saved
            .snoozes
            .find(&change.name, change.scope, now)
            .is_none()
    {
        return Ok(());
    }
    let updated = change
        .apply(&saved, now)
        .ok_or_else(|| io::Error::other("请先检查已停用的应用规则"))?;
    if updated != saved {
        save(dir, &updated)?;
    }
    Ok(())
}

pub fn save(dir: &Path, rules: &Rules) -> io::Result<()> {
    store(&dir.join("alerts.ini"), rules)
}

fn store(file: &Path, rules: &Rules) -> io::Result<()> {
    if !rules.valid() {
        return Err(io::Error::other("提醒设置无效"));
    }
    let encode = |prefix: &str, limits: Limits| {
        format!(
            "{prefix}cpu_enabled={}\n{prefix}cpu_percent={}\n\
             {prefix}memory_enabled={}\n{prefix}memory_mib={}\n{prefix}seconds={}\n",
            limits.cpu_enabled,
            limits.cpu_percent,
            limits.memory_enabled,
            limits.memory_mib,
            limits.seconds
        )
    };
    let mut text = format!(
        "{}desktop={}\n{}",
        encode("", rules.single),
        rules.desktop,
        encode("group_", rules.group)
    );
    // 单行 JSON 保留空格、等号和非 ASCII 字符，和全局规则一起原子替换。
    if !rules.apps.entries().is_empty() {
        text.push_str("applications=");
        text.push_str(&serde_json::to_string(rules.apps.entries())?);
        text.push('\n');
    }
    let timed: Vec<_> = rules
        .snoozes
        .active(chrono::Utc::now())
        .filter(|e| e.until.is_some())
        .collect();
    if !timed.is_empty() {
        text.push_str("snoozes=");
        text.push_str(&serde_json::to_string(&timed)?);
        text.push('\n');
    }
    replace(file, text.as_bytes())
}

/// 内容文件会原子替换。把锁放在单独的文件上，保证多窗口不会同时更新。
pub(crate) fn lock_file(
    path: &Path,
    failed: &'static str,
    locked: &'static str,
) -> Result<fs::File, &'static str> {
    fs::create_dir_all(path.parent().ok_or(failed)?).map_err(|_| failed)?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(|_| failed)?;
    guard.try_lock().map_err(|_| locked)?;
    Ok(guard)
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Option<T> {
    let mut bytes = Vec::new();
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > limit {
        return None;
    }
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn replace(file: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    // 先完成临时文件，再替换已有设置，写入失败时保留原文件。
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut handle = fs::File::create_new(&temp)?;
    let result = handle.write_all(data).and_then(|_| handle.sync_all());
    drop(handle);
    let result = result.and_then(|_| fs::rename(&temp, file));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[test]
fn data_directory_is_beside_the_running_executable() {
    let exe = std::env::current_exe().unwrap();
    assert_eq!(directory().unwrap(), exe.with_file_name("data"));
}

#[test]
fn legacy_alert_settings_keep_their_limits_and_leave_group_detection_off() {
    let old = "cpu_enabled=false\ncpu_percent=76\nmemory_enabled=true\nmemory_mib=8192\nseconds=90\ndesktop=false\n";
    let rules = parse(old).unwrap();
    assert_eq!(
        rules.single,
        Limits {
            cpu_enabled: false,
            cpu_percent: 76,
            memory_enabled: true,
            memory_mib: 8192,
            seconds: 90,
        }
    );
    assert!(!rules.desktop);
    assert_eq!(rules.group, Rules::default().group);
    assert!(!rules.group.cpu_enabled && !rules.group.memory_enabled);
    assert!(parse(&format!("{old}group_seconds=30")).is_none());
}

#[test]
fn saved_rules_round_trip_replace_and_reject_invalid_or_partial_values() {
    let dir = std::env::temp_dir().join(format!(
        "rustpulse 测试-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    let file = dir.join("alerts.ini");
    let rules = Rules {
        single: Limits {
            cpu_enabled: false,
            memory_mib: 2456,
            seconds: 60,
            ..Rules::default().single
        },
        group: Limits {
            cpu_enabled: true,
            cpu_percent: 75,
            memory_enabled: false,
            memory_mib: 8192,
            seconds: 30,
        },
        desktop: false,
        apps: Default::default(),
        snoozes: Default::default(),
    };
    assert_eq!(read(&file).unwrap(), Rules::default());
    assert!(!dir.exists());
    store(&file, &Rules::default()).unwrap();
    store(&file, &rules).unwrap();
    let mut invalid = rules.clone();
    invalid.group.seconds = 2;
    assert!(store(&file, &invalid).is_err());
    assert_eq!(read(&file).unwrap(), rules);
    let saved = fs::read_to_string(&file).unwrap();
    fs::remove_file(file).unwrap();
    fs::remove_dir(dir).unwrap();
    assert!(parse("memory_enabled=true").is_none());
    assert!(parse(&saved.replace("seconds=60", "seconds=0")).is_none());
    assert!(parse(&saved.replace("cpu_percent=50", "cpu_percent=101")).is_none());
    assert!(parse(&saved.replace("memory_mib=2456", "memory_mib=0")).is_none());
    for (key, invalid) in [
        ("group_cpu_enabled", "yes"),
        ("group_cpu_percent", "101"),
        ("group_memory_enabled", "1"),
        ("group_memory_mib", "0"),
        ("group_seconds", "601"),
    ] {
        let line = saved.lines().find(|s| s.starts_with(key)).unwrap();
        assert!(parse(&saved.replace(line, "")).is_none());
        assert!(parse(&saved.replace(line, &format!("{key}={invalid}"))).is_none());
        assert!(parse(&format!("{saved}{line}")).is_none());
    }
    assert!(parse(&(saved + "seconds=5")).is_none());
}

#[test]
fn app_settings_round_trip_scopes_and_names_without_accepting_partial_or_duplicate_rules() {
    use crate::model::alerts::{AppRule, Scope};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts.ini");
    let mut rules = Rules::default();
    save(dir.path(), &rules).unwrap();
    let legacy = fs::read_to_string(&path).unwrap();
    assert!(!legacy.contains("applications="));
    let single = AppRule {
        cooldown_minutes: 0,
        name: "编译器 = Test.EXE".into(),
        scope: Scope::Single,
        enabled: false,
        limits: Some(rules.single),
        muted: false,
    };
    let group = AppRule {
        cooldown_minutes: 0,
        name: "编译器 = test.exe".into(),
        scope: Scope::Group,
        enabled: true,
        limits: None,
        muted: true,
    };
    rules.apps = AppRules::new(vec![single.clone(), group.clone()])
        .unwrap()
        .into();
    save(dir.path(), &rules).unwrap();
    assert_eq!(load(dir.path()).unwrap(), rules);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("编译器 = Test.EXE"));
    assert!(parse(&format!("{text}applications=[]")).is_none());
    assert!(parse(&format!("{legacy}applications=[{{}}]")).is_none());
    assert!(parse(&format!("{legacy}applications=null")).is_none());
    let accepts = |entry| {
        let entries = serde_json::to_string(&[single.clone(), entry]).unwrap();
        parse(&format!("{legacy}applications={entries}")).is_some()
    };
    assert!(!accepts(AppRule {
        scope: Scope::Single,
        ..group.clone()
    }));
    assert!(!accepts(AppRule {
        muted: false,
        ..group.clone()
    }));
    for name in [
        "",
        "  foo.exe",
        "abc.",
        r"C:\foo.exe",
        "a/b.exe",
        "foo?",
        "*.exe",
        "a\nb",
    ] {
        assert!(
            !accepts(AppRule {
                name: name.into(),
                ..group.clone()
            }),
            "{name}"
        );
    }
    for limits in [
        rules.group,
        Limits {
            cpu_percent: 101,
            ..rules.single
        },
        Limits {
            memory_mib: 0,
            ..rules.single
        },
        Limits {
            seconds: 2,
            ..rules.single
        },
    ] {
        assert!(!accepts(AppRule {
            limits: Some(limits),
            ..group.clone()
        }));
    }
    save(dir.path(), &Rules::default()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy);
}
