//! 只保存用户选择的模式，系统当前的明暗由 egui 在每次启动和运行时解析。
use egui::ThemePreference;
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const FILE: &str = "appearance.ini";
const MAX_BYTES: u64 = 64;

pub(crate) fn load(dir: &Path) -> io::Result<ThemePreference> {
    let file = match File::open(dir.join(FILE)) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ThemePreference::Light),
        Err(e) => return Err(e),
    };
    // 配置只有一行，限制启动时读取损坏文件的开销。
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 <= MAX_BYTES {
        match text.trim() {
            "theme=light" => return Ok(ThemePreference::Light),
            "theme=dark" => return Ok(ThemePreference::Dark),
            "theme=system" => return Ok(ThemePreference::System),
            _ => {}
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "外观设置无效"))
}

pub(crate) fn save(dir: &Path, preference: ThemePreference) -> io::Result<()> {
    let record = match preference {
        ThemePreference::Light => "theme=light\n",
        ThemePreference::Dark => "theme=dark\n",
        ThemePreference::System => "theme=system\n",
    };
    super::replace(&dir.join(FILE), record.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn saves_only_the_chosen_mode_and_leaves_other_portable_data_alone() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("便携版").join("data");
        assert_eq!(load(&dir).unwrap(), ThemePreference::Light);
        assert!(!dir.exists());
        fs::create_dir_all(&dir).unwrap();
        let alerts = dir.join("alerts.ini");
        let daily = dir.join("daily-v1.json");
        fs::write(&alerts, "old rules").unwrap();
        fs::write(&daily, "old report").unwrap();
        assert_eq!(load(&dir).unwrap(), ThemePreference::Light);
        for (mode, name) in [
            (ThemePreference::Dark, "dark"),
            (ThemePreference::System, "system"),
            (ThemePreference::Light, "light"),
        ] {
            save(&dir, mode).unwrap();
            assert_eq!(
                fs::read_to_string(dir.join(FILE)).unwrap(),
                format!("theme={name}\n")
            );
            assert_eq!(load(&dir).unwrap(), mode);
        }
        assert_eq!(fs::read_to_string(alerts).unwrap(), "old rules");
        assert_eq!(fs::read_to_string(daily).unwrap(), "old report");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
    }

    #[test]
    fn rejects_invalid_or_truncated_preferences_without_rewriting_them() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        fs::write(&file, "theme=system\r\n").unwrap();
        assert_eq!(load(dir.path()).unwrap(), ThemePreference::System);
        let too_long = format!("theme=dark{}unexpected", " ".repeat(MAX_BYTES as usize));
        for bytes in [
            b"".as_slice(),
            b"theme=",
            b"theme=auto",
            b"theme=dark\ntheme=light",
            b"theme=\xff",
            too_long.as_bytes(),
        ] {
            fs::write(&file, bytes).unwrap();
            assert!(load(dir.path()).is_err());
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
    }
}
