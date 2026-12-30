//! Windows 允许给运行中的 EXE 改名。新文件放到原路径并成功启动后，才让旧实例正常退出。
use super::{Package, github::version};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{self, Command},
};
use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_SHARE_READ, GetFileVersionInfoSizeW, GetFileVersionInfoW, MoveFileW,
            VerQueryValueW,
        },
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    },
    core::{HSTRING, Owned},
};

const CURRENT: &str = concat!("v", env!("CARGO_PKG_VERSION"));
const WRITE_FAILED: &str = "无法写入程序目录，请检查权限和磁盘空间";
const INVALID: &str = "新版文件、版本号或架构不匹配，已停止更新";
const IN_USE: &str = "无法替换程序，请关闭其他实例并检查目录权限";
const RECOVERY: &str = "请将同目录的 .rustpulse-*.bak 备份改回原程序名";
const RESTART: &str = "--rustpulse-after-update";

fn file_hash(mut file: &File) -> io::Result<String> {
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(super::hex(&digest.finalize()));
        }
        digest.update(&buffer[..n]);
    }
}

fn x64_exe(bytes: &[u8]) -> bool {
    if bytes.len() < 64 || !bytes.starts_with(b"MZ") {
        return false;
    }
    let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    bytes
        .get(offset..)
        .is_some_and(|header| header.starts_with(b"PE\0\0\x64\x86"))
}

// build.rs 的 winresource 资源使用中性语言和 Unicode 字符串表。
fn matches_product(path: &Path, tag: &str) -> bool {
    let path = HSTRING::from(path);
    // SAFETY: 路径在调用期间有效，缓冲区按 DWORD 对齐，容量覆盖查询到的字节数。
    let len = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if !(1..=1024 * 1024).contains(&len) {
        return false;
    }
    let mut data = vec![0u32; (len as usize).div_ceil(4)];
    if unsafe { GetFileVersionInfoW(&path, None, len, data.as_mut_ptr().cast()) }.is_err() {
        return false;
    }
    let value = |name| {
        let key = HSTRING::from(format!(r"\StringFileInfo\000004b0\{name}"));
        let mut ptr = std::ptr::null_mut();
        let mut count = 0;
        // SAFETY: 使用上一步填充的版本块，查询结果由该块持有。先验证范围再复制字符串。
        if !unsafe { VerQueryValueW(data.as_ptr().cast(), &key, &mut ptr, &mut count) }.as_bool() {
            return None;
        }
        let start = (ptr as usize).checked_sub(data.as_ptr() as usize)?;
        let count = count as usize;
        if start % 2 != 0 || start > len as usize || count > (len as usize - start) / 2 {
            return None;
        }
        let words = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), count) };
        String::from_utf16(words.strip_suffix(&[0]).unwrap_or(words)).ok()
    };
    value("ProductName").as_deref() == Some("RustPulse")
        && value("ProductVersion").as_deref() == tag.strip_prefix('v')
}

fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    // SAFETY: 两个路径都由本进程构造并保持到调用结束。MoveFileW 不覆盖已有目标。
    unsafe { MoveFileW(&HSTRING::from(from), &HSTRING::from(to))? };
    Ok(())
}

fn backup(exe: &Path, hash: &str) -> PathBuf {
    exe.with_file_name(format!(".rustpulse-{hash}.bak"))
}

pub(super) fn restart(package: Package) -> Result<(), &'static str> {
    if version(&package.release.tag).ok_or(INVALID)? <= version(CURRENT).ok_or(INVALID)? {
        return Err(INVALID);
    }
    let exe = env::current_exe().map_err(|_| IN_USE)?;
    replace(&exe, package, |path, old_hash| {
        Command::new(path)
            .arg(RESTART)
            .arg(process::id().to_string())
            .arg(old_hash)
            .spawn()
            .map(|_| ())
    })
}

fn replace(
    exe: &Path,
    package: Package,
    launch: impl FnOnce(&Path, &str) -> io::Result<()>,
) -> Result<(), &'static str> {
    let Package { release, bytes } = package;
    if !x64_exe(&bytes) || bytes.len() != release.size {
        return Err(INVALID);
    }
    let mut temp = tempfile::Builder::new()
        .prefix(".rustpulse-")
        .suffix(".tmp")
        .tempfile_in(exe.parent().ok_or(WRITE_FAILED)?)
        .map_err(|_| WRITE_FAILED)?;
    temp.write_all(&bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| WRITE_FAILED)?;
    drop(bytes);
    let temp = temp.into_temp_path();
    // 先从磁盘复核临时文件，写入异常时完全不动运行中的程序。
    if File::open(&temp)
        .and_then(|file| file_hash(&file))
        .map_err(|_| WRITE_FAILED)?
        != release.digest
        || !matches_product(&temp, &release.tag)
    {
        return Err(INVALID);
    }

    // 另一个窗口可能已完成更新。不要用当前实例手中的旧包覆盖它。
    if !fs::symlink_metadata(exe).is_ok_and(|m| m.is_file()) || !matches_product(exe, CURRENT) {
        return Err("程序文件已变更，请重新打开后检查更新");
    }
    let old_hash = File::open(exe)
        .and_then(|file| file_hash(&file))
        .map_err(|_| IN_USE)?;
    let old = backup(exe, &old_hash);
    let staging = temp.to_path_buf();
    move_new(exe, &old).map_err(|_| IN_USE)?;
    if temp.persist_noclobber(exe).is_err() {
        move_new(&old, exe).map_err(|_| RECOVERY)?;
        return Err(WRITE_FAILED);
    }

    // 用禁止写入、删除的共享模式重新打开最终文件，直到 CreateProcess 完成。
    let result = (|| {
        let guard = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(exe)
            .map_err(|_| IN_USE)?;
        if file_hash(&guard).map_err(|_| INVALID)? != release.digest {
            return Err(INVALID);
        }
        launch(exe, &old_hash).map_err(|_| "无法启动新版，已恢复原程序")
    })();
    if result.is_err() {
        move_new(exe, &staging).map_err(|_| RECOVERY)?;
        move_new(&old, exe).map_err(|_| RECOVERY)?;
        let _ = fs::remove_file(staging);
    }
    result
}

pub fn finish_restart() {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some(RESTART.as_ref()) {
        return;
    }
    let Some(pid) = args
        .next()
        .and_then(|arg| arg.to_str()?.parse::<u32>().ok())
    else {
        return;
    };
    let Some(hash) = args.next().and_then(|arg| arg.into_string().ok()) else {
        return;
    };
    if pid == process::id()
        || args.next().is_some()
        || hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return;
    }
    // 等待旧进程正常保存日报、释放文件锁。只等待，不结束进程。
    // SAFETY: OpenProcess 返回的有效句柄交给 Owned 关闭，等待有明确的时间上限。
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let handle = Owned::new(handle);
            let _ = WaitForSingleObject(*handle, 15_000);
        }
    }
    if let Ok(exe) = env::current_exe() {
        clean_backup(&exe, &hash);
    }
}

fn clean_backup(exe: &Path, hash: &str) {
    // 命令行不能指定待删路径。只清理由旧文件内容命名、且内容仍然相符的同目录备份。
    let old = backup(exe, hash);
    if fs::symlink_metadata(&old).is_ok_and(|m| m.is_file())
        && File::open(&old)
            .and_then(|file| file_hash(&file))
            .is_ok_and(|actual| actual == hash)
    {
        let _ = fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests;
