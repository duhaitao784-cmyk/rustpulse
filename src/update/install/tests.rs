use super::*;
use crate::update::Release;

fn sample() -> Package {
    // 同一份测试 EXE 带不同尾部标记，便于区分原件、成功的更新和回退后的文件。
    let mut bytes = fs::read(env::current_exe().unwrap()).unwrap();
    bytes.extend_from_slice(b"RustPulse test package");
    Package {
        release: Release {
            tag: CURRENT.into(),
            size: bytes.len(),
            digest: crate::update::hex(&Sha256::digest(&bytes)),
        },
        bytes,
    }
}

fn copy() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let exe = folder.path().join("系统脉搏 (便携版).exe");
    fs::copy(env::current_exe().unwrap(), &exe).unwrap();
    (folder, exe)
}

#[test]
fn current_exe_has_the_expected_product_resources() {
    let exe = env::current_exe().unwrap();
    assert!(matches_product(&exe, CURRENT));
    assert!(!matches_product(&exe, "v0.0.0"));
}

#[test]
fn reject_non_windows_files_and_mismatched_machine_types() {
    assert!(!x64_exe(b"Not an EXE"));
    let mut data = [0; 96];
    data[..2].copy_from_slice(b"MZ");
    data[60] = 64;
    data[64..70].copy_from_slice(b"PE\0\0\x4c\x01");
    assert!(!x64_exe(&data));
    data[60..64].fill(255);
    assert!(!x64_exe(&data));
}

#[test]
fn launch_failure_or_wrong_checksum_restores_the_original_without_leftovers() {
    let (dir, exe) = copy();
    let old = file_hash(&File::open(&exe).unwrap()).unwrap();
    let result = replace(&exe, sample(), |_, _| {
        Err(io::ErrorKind::PermissionDenied.into())
    });
    assert_eq!(result, Err("无法启动新版，已恢复原程序"));
    let mut corrupt = sample();
    corrupt.release.digest = "0".repeat(64);
    assert_eq!(
        replace(&exe, corrupt, |_, _| panic!("不应启动")),
        Err(INVALID)
    );
    assert_eq!(file_hash(&File::open(&exe).unwrap()).unwrap(), old);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn refuse_mismatched_product_locked_exe_or_conflicting_backup() {
    let (dir, exe) = copy();
    let mut wrong_version = sample();
    wrong_version.release.tag = "v99.0.0".into();
    assert_eq!(replace(&exe, wrong_version, |_, _| panic!()), Err(INVALID));
    let handle = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(&exe)
        .unwrap();
    assert_eq!(replace(&exe, sample(), |_, _| panic!()), Err(IN_USE));
    let digest = file_hash(&handle).unwrap();
    drop(handle);
    let old = backup(&exe, &digest);
    fs::write(&old, b"keep").unwrap();
    assert_eq!(replace(&exe, sample(), |_, _| panic!()), Err(IN_USE));
    clean_backup(&exe, &digest);
    assert_eq!(fs::read(old).unwrap(), b"keep");
    assert_eq!(file_hash(&File::open(&exe).unwrap()).unwrap(), digest);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    let blocked = exe.join("cannot-write.exe");
    assert_eq!(
        replace(&blocked, sample(), |_, _| panic!()),
        Err(WRITE_FAILED)
    );
}

#[test]
fn replace_a_running_portable_copy_and_preserve_its_data() {
    let current = env::current_exe().unwrap();
    if current.file_name().unwrap() == "系统脉搏 (便携版).exe"
        && env::var_os("RUSTPULSE_UPDATE_TEST_DIR").as_deref()
            == current.parent().map(Path::as_os_str)
    {
        // 只在临时目录中的子进程里替换运行中的文件。新进程以测试列表模式启动。
        replace(&current, sample(), |path, _| {
            let result = Command::new(path).arg("--list").output()?;
            assert!(result.status.success());
            Ok(())
        })
        .unwrap();
        return;
    }
    let (dir, exe) = copy();
    let data = dir.path().join("data");
    fs::create_dir(&data).unwrap();
    fs::write(data.join("alerts.ini"), "规则").unwrap();
    fs::write(data.join("daily-v1.json"), "日报").unwrap();
    let old = file_hash(&File::open(&exe).unwrap()).unwrap();
    let child = Command::new(&exe)
        .env("RUSTPULSE_UPDATE_TEST_DIR", dir.path())
        .args([
            "--exact",
            "update::install::tests::replace_a_running_portable_copy_and_preserve_its_data",
        ])
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert_eq!(
        file_hash(&File::open(&exe).unwrap()).unwrap(),
        sample().release.digest
    );
    assert_eq!(
        file_hash(&File::open(backup(&exe, &old)).unwrap()).unwrap(),
        old
    );
    clean_backup(&exe, &old);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_eq!(fs::read_to_string(data.join("alerts.ini")).unwrap(), "规则");
    assert_eq!(
        fs::read_to_string(data.join("daily-v1.json")).unwrap(),
        "日报"
    );
}
