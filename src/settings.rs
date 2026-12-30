//! 只在明确选择「保存并应用」时写入提醒规则。日报有独立的本机保存开关。
use crate::model::alerts::Rules;
use std::{
    fs,
    io::{self, Write},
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

pub fn load() -> io::Result<Rules> {
    read(&directory()?.join("alerts.ini"))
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
    let rules = Rules {
        cpu_enabled: fields.get("cpu_enabled")?.parse().ok()?,
        cpu_percent: fields.get("cpu_percent")?.parse().ok()?,
        memory_enabled: fields.get("memory_enabled")?.parse().ok()?,
        memory_mib: fields.get("memory_mib")?.parse().ok()?,
        seconds: fields.get("seconds")?.parse().ok()?,
        desktop: fields.get("desktop")?.parse().ok()?,
    };
    rules.valid().then_some(rules)
}

pub fn save(rules: Rules) -> io::Result<()> {
    store(&directory()?.join("alerts.ini"), rules)
}

fn store(file: &Path, rules: Rules) -> io::Result<()> {
    if !rules.valid() {
        return Err(io::Error::other("提醒设置无效"));
    }
    let Rules {
        cpu_enabled,
        cpu_percent,
        memory_enabled,
        memory_mib,
        seconds,
        desktop,
    } = rules;
    let text = format!(
        "cpu_enabled={cpu_enabled}\ncpu_percent={cpu_percent}\nmemory_enabled={memory_enabled}\nmemory_mib={memory_mib}\nseconds={seconds}\ndesktop={desktop}\n"
    );
    replace(file, text.as_bytes())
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
fn saved_rules_round_trip_replace_and_reject_invalid_or_partial_values() {
    let dir = std::env::temp_dir().join(format!(
        "rustpulse 测试-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    let file = dir.join("alerts.ini");
    let rules = Rules {
        cpu_enabled: false,
        memory_mib: 2456,
        seconds: 60,
        ..Rules::default()
    };
    assert_eq!(read(&file).unwrap(), Rules::default());
    assert!(!dir.exists());
    store(&file, Rules::default()).unwrap();
    store(&file, rules).unwrap();
    assert_eq!(read(&file).unwrap(), rules);
    let saved = fs::read_to_string(&file).unwrap();
    fs::remove_file(file).unwrap();
    fs::remove_dir(dir).unwrap();
    assert!(parse("memory_enabled=true").is_none());
    assert!(parse(&saved.replace("seconds=60", "seconds=0")).is_none());
    assert!(parse(&saved.replace("cpu_percent=50", "cpu_percent=101")).is_none());
    assert!(parse(&saved.replace("memory_mib=2456", "memory_mib=0")).is_none());
    assert!(parse(&(saved + "seconds=5")).is_none());
}
