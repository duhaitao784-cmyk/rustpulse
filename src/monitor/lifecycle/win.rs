//! Windows 11 优先读取精简进程表。旧版 Windows 使用 Tool Help 的完整进程快照。
use super::Observation;
use std::{mem::size_of, time::Duration};
use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::{
        Foundation::{ERROR_NO_MORE_FILES, STATUS_BUFFER_TOO_SMALL, STATUS_INFO_LENGTH_MISMATCH},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    },
    core::Owned,
};

#[derive(Default)]
pub(super) struct Scanner {
    buffer: Vec<u64>,
    compatible: bool,
}

impl Scanner {
    pub fn interval(&self) -> Duration {
        // 精简进程表只查身份变化。无需更改系统计时器分辨率，实际间隔由调度器决定。
        Duration::from_millis(if self.compatible { 150 } else { 15 })
    }

    pub fn scan(&mut self) -> Option<Vec<Observation>> {
        if !self.compatible {
            if let Some(rows) = self.basic() {
                return Some(rows);
            }
            // 只在能够取得完整替代快照时切换。失败的一轮不发布半张进程表。
            let rows = tool_help()?;
            self.compatible = true;
            return Some(rows);
        }
        tool_help()
    }

    fn basic(&mut self) -> Option<Vec<Observation>> {
        // Windows SDK winternl.h 的 SystemBasicProcessInformation，windows-rs 0.62 尚未命名。
        const BASIC_PROCESSES: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(252);
        const MAX_BYTES: usize = 32 * 1024 * 1024;
        if self.buffer.is_empty() {
            self.buffer.resize(8192, 0);
        }
        loop {
            let capacity = self.buffer.len() * size_of::<u64>();
            let mut written = 0;
            // SAFETY: 缓冲区按 8 字节对齐，大小以字节传入，调用期间不会重新分配。
            let status = unsafe {
                NtQuerySystemInformation(
                    BASIC_PROCESSES,
                    self.buffer.as_mut_ptr().cast(),
                    capacity as u32,
                    &mut written,
                )
            };
            let length = written as usize;
            if matches!(
                status,
                STATUS_INFO_LENGTH_MISMATCH | STATUS_BUFFER_TOO_SMALL
            ) {
                let next = length.max(capacity * 2);
                if next > MAX_BYTES {
                    return None;
                }
                self.buffer.resize(next.div_ceil(size_of::<u64>()), 0);
                continue;
            }
            if status.0 < 0 || length > capacity {
                return None;
            }
            // SAFETY: 已验证写入长度；下次写入前，解析器会把需要的数据复制到自有内存中。
            let bytes =
                unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), length) };
            return parse(bytes);
        }
    }
}

// 对应 SYSTEM_BASICPROCESS_INFORMATION 及其末尾的 UNICODE_STRING。
// Buffer 只用于计算当前缓冲区内的相对位置，不直接解引用。
#[repr(C)]
#[derive(Clone, Copy)]
struct Basic {
    next: u32,
    pid: usize,
    parent: usize,
    sequence: u64,
    length: u16,
    maximum: u16,
    buffer: usize,
}

fn parse(bytes: &[u8]) -> Option<Vec<Observation>> {
    let mut offset = 0usize;
    let mut rows = Vec::with_capacity(384);
    loop {
        let header = bytes.get(offset..offset.checked_add(size_of::<Basic>())?)?;
        // SAFETY: 检查了完整结构长度，只读取整数，允许非对齐输入。
        let entry = unsafe { header.as_ptr().cast::<Basic>().read_unaligned() };
        if entry.pid != 0 {
            let pid = u32::try_from(entry.pid).ok()?;
            let name = if entry.length == 0 {
                format!("PID {pid}")
            } else {
                if entry.length > entry.maximum || !entry.length.is_multiple_of(2) {
                    return None;
                }
                let start = entry.buffer.checked_sub(bytes.as_ptr() as usize)?;
                let data = bytes.get(start..start.checked_add(usize::from(entry.length))?)?;
                let units = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_ne_bytes);
                char::decode_utf16(units)
                    .map(|v| v.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect()
            };
            rows.push(Observation {
                pid,
                parent: u32::try_from(entry.parent).ok()?,
                name,
                sequence: Some(entry.sequence),
                started: None,
            });
        }
        if entry.next == 0 {
            break;
        }
        if (entry.next as usize) < size_of::<Basic>() {
            return None;
        }
        offset = offset.checked_add(entry.next as usize)?;
    }
    (!rows.is_empty()).then_some(rows)
}

pub(super) fn tool_help() -> Option<Vec<Observation>> {
    // SAFETY: 只取本机进程列表，句柄在所有返回路径由 Owned 负责释放。dwSize 精确对应结构。
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        Process32FirstW(*snapshot, &mut entry).ok()?;
        let mut rows = Vec::new();
        loop {
            if entry.th32ProcessID != 0 {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&v| v == 0)
                    .unwrap_or(entry.szExeFile.len());
                rows.push(Observation {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    name: String::from_utf16_lossy(&entry.szExeFile[..end]),
                    sequence: None,
                    started: None,
                });
            }
            if let Err(error) = Process32NextW(*snapshot, &mut entry) {
                return (error.code() == ERROR_NO_MORE_FILES.to_hresult() && !rows.is_empty())
                    .then_some(rows);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn native_rows_check_name_ranges_and_do_not_return_a_truncated_list() {
        let size = size_of::<Basic>();
        let mut bytes = vec![0_u8; size + 2];
        let name = bytes.as_ptr() as usize + size;
        let pid = offset_of!(Basic, pid);
        let len = offset_of!(Basic, length);
        let buffer = offset_of!(Basic, buffer);
        bytes[pid..pid + size_of::<usize>()].copy_from_slice(&123_usize.to_ne_bytes());
        bytes[len..len + 4].copy_from_slice(&[2, 0, 2, 0]);
        bytes[buffer..buffer + size_of::<usize>()].copy_from_slice(&name.to_ne_bytes());
        bytes[size..].copy_from_slice(&('程' as u16).to_ne_bytes());
        let valid = parse(&bytes).unwrap();
        assert_eq!(valid[0].pid, 123);
        assert_eq!(valid[0].name, "程");
        assert!(parse(&bytes[..size - 1]).is_none());
        assert!(parse(&bytes[..size]).is_none());
        bytes[..4].copy_from_slice(&(size as u32).to_ne_bytes());
        assert!(parse(&bytes).is_none());
        bytes[..4].fill(0);
        bytes[len] = 1;
        assert!(parse(&bytes).is_none());
        bytes[len] = 2;
        bytes[buffer..buffer + size_of::<usize>()].fill(0);
        assert!(parse(&bytes).is_none());
    }
}
