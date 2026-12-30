//! 查询不到计时句柄时，按需读取本机 Win32_Process.CreationDate。
//! 查询在独立线程执行，既不阻塞快照，也不依赖进程事件订阅权限。
use super::{Duration, Instant, JoinHandle, Ledger, SystemTime, thread};
use chrono::{NaiveDateTime, TimeDelta};
use std::collections::HashMap;
use windows::{
    Win32::System::{
        Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
        },
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::VARIANT,
        Wmi::{
            IWbemClassObject, IWbemLocator, WBEM_FLAG_CONNECT_USE_MAX_WAIT, WBEM_FLAG_FORWARD_ONLY,
            WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator,
        },
    },
    core::{BSTR, Result, w},
};

type Births = HashMap<u64, SystemTime>;

#[derive(Default)]
pub(super) struct Backfill {
    job: Option<JoinHandle<Births>>,
    next: Option<Instant>,
}

impl Backfill {
    pub fn update(&mut self, ledger: &mut Ledger) {
        if self.job.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.job.take()
            && let Ok(births) = job.join()
        {
            ledger.resolve(births);
        }
        if !ledger.missing_start
            || self.job.is_some()
            || self.next.is_some_and(|t| t > Instant::now())
        {
            return;
        }
        ledger.missing_start = false;
        let ids = ledger.unresolved();
        if ids.is_empty() {
            return;
        }
        self.next = Some(Instant::now() + Duration::from_secs(3));
        self.job = thread::Builder::new()
            .name("rustpulse-start-times".into())
            .spawn(move || query(ids).unwrap_or_default())
            .ok();
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: 对应本线程成功的 CoInitializeEx，在所有 COM 对象销毁后调用。
        unsafe { CoUninitialize() }
    }
}

fn query(mut ids: HashMap<u32, u64>) -> Result<Births> {
    // SAFETY: 此线程独占所有接口，使用当前用户身份访问本机，只读取 PID 和创建时间。
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Apartment;
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let empty = BSTR::default();
        let service = locator.ConnectServer(
            &BSTR::from(r"ROOT\CIMV2"),
            &empty,
            &empty,
            &empty,
            WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
            &empty,
            None,
        )?;
        CoSetProxyBlanket(
            &service,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        let cursor = service.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT ProcessId, CreationDate FROM Win32_Process"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut births = Births::new();
        while !ids.is_empty() {
            let mut rows = [None];
            let mut count = 0;
            let status = cursor.Next(1500, &mut rows, &mut count);
            let [Some(row)] = rows else { break };
            if status.is_err() || count == 0 {
                break;
            }
            if let Some((id, at)) = read(&row, &mut ids) {
                births.insert(id, at);
            }
        }
        Ok(births)
    }
}

fn read(row: &IWbemClassObject, ids: &mut HashMap<u32, u64>) -> Option<(u64, SystemTime)> {
    let mut pid = VARIANT::default();
    let mut creation = VARIANT::default();
    // SAFETY: 参数为静态 UTF-16 字段名，输出由两个独立的 VARIANT 托管。
    unsafe {
        row.Get(w!("ProcessId"), 0, &mut pid, None, None).ok()?;
        let id = ids.remove(&u32::try_from(&pid).ok()?)?;
        row.Get(w!("CreationDate"), 0, &mut creation, None, None)
            .ok()?;
        Some((id, parse(&BSTR::try_from(&creation).ok()?.to_string())?))
    }
}

fn parse(value: &str) -> Option<SystemTime> {
    // CIM_DATETIME 的时区偏移是带符号的分钟数，不能当作 HHMM 或本地时间。
    if value.len() != 25 || !matches!(value.as_bytes()[21], b'+' | b'-') {
        return None;
    }
    let naive = NaiveDateTime::parse_from_str(value.get(..21)?, "%Y%m%d%H%M%S%.6f").ok()?;
    let minutes = value.get(21..)?.parse().ok()?;
    let utc = naive
        .checked_sub_signed(TimeDelta::minutes(minutes))?
        .and_utc();
    (utc.timestamp() > 0).then(|| utc.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cim_offsets_and_fractional_seconds_are_not_lost() {
        let expected = SystemTime::UNIX_EPOCH + Duration::new(10, 123456000);
        for input in [
            "19700101080010.123456+480",
            "19691231190010.123456-300",
            "19700101000010.123456+000",
        ] {
            assert_eq!(parse(input), Some(expected));
        }
        for invalid in ["", "19700101000010.123456+***", "00000000000000.000000+000"] {
            assert_eq!(parse(invalid), None);
        }
    }

    #[test]
    #[ignore = "需要本机开放 WMI 查询"]
    fn local_creation_date_matches_our_own_process_handle() {
        let pid = std::process::id();
        let started = super::super::Clock::capture(pid).unwrap().created;
        let result = query([(pid, 42)].into()).unwrap();
        let at = result[&42];
        let difference = at.max(started).duration_since(at.min(started)).unwrap();
        assert!(difference < Duration::from_millis(1), "{difference:?}");
    }
}
