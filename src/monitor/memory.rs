use crate::model::{Memory, MemoryDetails};

pub(super) fn sample(system: &sysinfo::System) -> Option<Memory> {
    let total_bytes = system.total_memory();
    let available_bytes = system.available_memory();
    (total_bytes > 0 && available_bytes <= total_bytes).then(|| Memory {
        total_bytes,
        available_bytes,
        details: details(),
    })
}

#[cfg(windows)]
fn details() -> Option<MemoryDetails> {
    use windows::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
    let mut info = PERFORMANCE_INFORMATION::default();
    // SAFETY: 输出结构已初始化，长度与绑定中的结构大小一致。失败时仍展示物理内存。
    let ok =
        unsafe { K32GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32) };
    if !ok.as_bool() || info.PageSize == 0 {
        return None;
    }
    let bytes = |pages: usize| (pages as u64).checked_mul(info.PageSize as u64);
    Some(MemoryDetails {
        committed: bytes(info.CommitTotal)?,
        commit_limit: bytes(info.CommitLimit)?,
        commit_peak: bytes(info.CommitPeak)?,
        system_cache: bytes(info.SystemCache)?,
        paged_pool: bytes(info.KernelPaged)?,
        nonpaged_pool: bytes(info.KernelNonpaged)?,
    })
}

#[cfg(not(windows))]
fn details() -> Option<MemoryDetails> {
    None
}
