//! 可选的本地日报缓存。缺少文件代表未开启，默认连目录也不创建。
use crate::model::daily::{Day, Summary};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
};

const LIMIT_BYTES: u64 = 16 * 1024 * 1024;
const LOCKED: &str = "日报文件正由其他窗口使用，当前窗口只在内存统计";
const INVALID: &str = "无法读取已有日报，已保留原文件并改用内存统计";
const FAILED: &str = "日报保存失败，请检查程序旁的 data 目录权限和磁盘空间";

pub(super) struct Store {
    file: Option<PathBuf>,
    guard: Option<File>,
    pub error: Option<&'static str>,
}

impl Store {
    pub fn new(directory: Option<PathBuf>) -> Self {
        Self {
            file: directory.map(|dir| dir.join("daily-v1.json")),
            guard: None,
            error: None,
        }
    }

    pub fn enabled(&self) -> bool {
        self.guard.is_some()
    }

    pub fn load(&mut self) -> Option<Summary> {
        let path = self.file.as_deref()?;
        match path.try_exists() {
            Ok(true) => {}
            Ok(false) => return None,
            Err(_) => {
                self.error = Some(INVALID);
                return None;
            }
        }
        let guard = match lock(path) {
            Ok(guard) => guard,
            Err(reason) => {
                self.error = Some(reason);
                return None;
            }
        };
        match read(path) {
            Some(data) => {
                self.guard = Some(guard);
                Some(data)
            }
            None => {
                self.error = Some(INVALID);
                None
            }
        }
    }

    pub fn write(&mut self, save: bool, data: &Summary) {
        self.error = self.try_write(save, data).err();
    }

    fn try_write(&mut self, save: bool, data: &Summary) -> Result<(), &'static str> {
        let path = self.file.as_deref().ok_or(FAILED)?;
        if !save {
            // 仅在用户确认停用时清除本功能自己持有的日报，不影响提醒设置。
            if self.enabled() {
                match fs::remove_file(path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => return Err("未能清除日报，请检查文件权限"),
                }
                self.guard = None;
            }
            return Ok(());
        }
        let fresh = if !self.enabled() {
            let guard = lock(path)?;
            // 其他窗口可能在本窗口启动后创建了日报，不允许用不完整的内存数据覆盖。
            if path.try_exists().map_err(|_| FAILED)? {
                return Err("已有日报文件，重启 RustPulse 后可重新读取");
            }
            Some(guard)
        } else {
            None
        };
        let bytes = serde_json::to_vec(data).map_err(|_| FAILED)?;
        if bytes.len() as u64 > LIMIT_BYTES {
            return Err("日报超出文件大小限制，已保留上一次保存的内容");
        }
        crate::settings::replace(path, &bytes).map_err(|_| FAILED)?;
        if let Some(guard) = fresh {
            self.guard = Some(guard)
        }
        Ok(())
    }
}

fn lock(path: &Path) -> Result<File, &'static str> {
    fs::create_dir_all(path.parent().ok_or(FAILED)?).map_err(|_| FAILED)?;
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(|_| FAILED)?;
    guard.try_lock().map_err(|_| LOCKED)?;
    Ok(guard)
}

fn read(path: &Path) -> Option<Summary> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(LIMIT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT_BYTES {
        return None;
    }
    let data: Summary = serde_json::from_slice(&bytes).ok()?;
    let valid = |day: &Day| {
        day.rows.iter().all(|r| {
            !r.name.is_empty()
                && r.observed_us <= day.covered_us
                && r.key.is_none_or(|k| k.pid != 0 && k.started.is_some())
                && r.byte_us <= u128::from(r.peak_bytes) * u128::from(r.observed_us)
        })
    };
    (valid(&data.today)
        && data
            .yesterday
            .as_ref()
            .is_none_or(|prev| valid(prev) && Some(prev.date) == data.today.date.pred_opt()))
    .then_some(data)
}
