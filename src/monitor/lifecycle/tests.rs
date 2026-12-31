use super::*;
use crate::model::lifecycle::{RETAIN_EXITED, Record};

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn entry(pid: u32, parent: u32, start: u64) -> Observation {
    Observation {
        pid,
        parent,
        name: format!("task-{pid}.exe"),
        sequence: Some(start),
        started: Some(at(start)),
    }
}

fn take(book: &mut Ledger) -> Report {
    book.take_report(Duration::from_millis(50)).unwrap()
}

fn live(report: &Report, pid: u32) -> &Record {
    report
        .rows
        .iter()
        .find(|r| r.pid == pid && r.exited.is_none())
        .unwrap()
}

#[test]
fn same_name_pid_reuse_never_changes_the_original_parent_or_duration() {
    let mut book = Ledger::default();
    book.reconcile(vec![entry(7, 5, 30), entry(5, 1, 10)], at(40), |_| None);
    let first = take(&mut book);
    let original = live(&first, 5);
    let child = live(&first, 7);
    assert!(original.initial && child.initial);
    assert_eq!(
        child.parent.as_ref().unwrap().instance.as_ref().unwrap().0,
        original.id
    );
    assert_eq!(child.lifetime(at(40)).unwrap(), Duration::from_secs(10));
    book.reconcile(vec![entry(5, 1, 41), entry(7, 5, 30)], at(42), |_| None);
    let second = take(&mut book);
    let old = second.rows.iter().find(|p| p.id == original.id).unwrap();
    assert_eq!(old.exited.unwrap().at, at(42));
    assert!(!old.exited.unwrap().exact);
    assert!(original.exited.is_none());
    assert_ne!(live(&second, 5).id, original.id);
    assert!(!live(&second, 5).initial);
    assert_eq!(
        live(&second, 7)
            .parent
            .as_ref()
            .unwrap()
            .instance
            .as_ref()
            .unwrap()
            .0,
        original.id
    );
    book.reconcile(vec![entry(5, 1, 41)], at(60), |_| None);
    let last = take(&mut book);
    let ended = last.rows.iter().find(|p| p.pid == 7).unwrap();
    assert_eq!(ended.lifetime(at(300)), Some(Duration::from_secs(30)));
    assert_eq!(
        ended.parent.as_ref().unwrap().instance.as_ref().unwrap().0,
        original.id
    );
    assert_eq!(ended.activity(), at(60));
}

#[test]
fn missing_or_younger_parents_and_unreadable_start_are_not_invented() {
    let mut book = Ledger::default();
    let mut unknown = entry(10, 9, 4);
    unknown.started = None;
    book.reconcile(
        vec![
            unknown,
            entry(8, 9, 4),
            entry(9, 99, 7),
            entry(11, 11, 1),
            entry(12, 0, 6),
        ],
        at(20),
        |_| None,
    );
    let report = take(&mut book);
    for pid in [8, 9, 10] {
        let parent = live(&report, pid).parent.as_ref().unwrap();
        assert!(parent.instance.is_none());
        assert_eq!(parent.pid, if pid == 9 { 99 } else { 9 });
    }
    assert_eq!(live(&report, 10).started, None);
    assert_eq!(live(&report, 10).first_seen, at(20));
    assert_eq!(live(&report, 10).lifetime(at(35)), None);
    for pid in [11, 12] {
        assert!(live(&report, pid).parent.is_none());
    }
}

#[test]
fn failed_or_empty_scans_preserve_processes_until_a_complete_snapshot() {
    let mut book = Ledger::default();
    book.reconcile(vec![entry(1, 0, 1)], at(2), |_| None);
    let id = live(&take(&mut book), 1).id;
    book.fail("test");
    let failure = take(&mut book);
    assert_eq!(failure.error, Some("test"));
    assert_eq!(live(&failure, 1).id, id);
    book.reconcile(vec![], at(3), |_| None);
    assert!(live(&take(&mut book), 1).exited.is_none());
    book.reconcile(vec![entry(1, 0, 1)], at(6), |_| None);
    let recovery = take(&mut book);
    assert_eq!(recovery.error, None);
    assert_eq!(recovery.rows.len(), 1);
    assert_eq!(live(&recovery, 1).id, id);
    book.reconcile(vec![entry(1, 0, 1)], at(7), |_| None);
    assert!(book.take_report(Duration::ZERO).is_none());
}

#[test]
fn rolling_history_retains_active_instances_and_caps_only_completed_records() {
    let mut book = Ledger::default();
    for i in 1..=RETAIN_EXITED as u64 + 4 {
        book.reconcile(vec![entry(1, 0, 1), entry(4, 1, i)], at(i + 1), |_| None);
    }
    let report = take(&mut book);
    assert_eq!(report.rows.len(), RETAIN_EXITED + 2);
    assert_eq!(report.discarded, 3);
    assert_eq!(live(&report, 1).started, Some(at(1)));
    assert!(
        !report
            .rows
            .iter()
            .any(|p| p.pid == 4 && p.started == Some(at(1)))
    );
}

#[cfg(windows)]
#[test]
fn real_child_times_and_parent_match_windows() {
    use crate::actions::tests::controlled_child;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::{FILETIME, HANDLE},
        System::Threading::GetProcessTimes,
    };
    let worker = Lifecycle::start().unwrap();
    let get = |predicate: &dyn Fn(&Report) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(r) = worker.poll()
                && predicate(&r)
            {
                return r;
            }
            assert!(Instant::now() < deadline, "等待追踪记录超时");
            thread::sleep(Duration::from_millis(20));
        }
    };
    let initial = get(&|r| r.since.is_some());
    eprintln!(
        "processes={} verified={} interval={:?}",
        initial.rows.len(),
        initial.rows.iter().filter(|r| r.started.is_some()).count(),
        initial.interval
    );
    let parent = live(&initial, std::process::id());
    let (mut child, key) = controlled_child();
    let original = get(&|r| r.rows.iter().any(|p| p.pid == key.pid));
    let record = live(&original, key.pid);
    assert_eq!(record.started, key.started);
    assert!(!record.initial);
    let captured = record.parent.as_ref().unwrap();
    assert_eq!(captured.pid, std::process::id());
    assert_eq!(captured.instance.as_ref().unwrap().0, parent.id);
    // 独立的性能采集器只在进程存活时采样，直到子进程退出后才用追踪记录回查。
    let sample = super::super::collector::Collector::new()
        .unwrap()
        .sample()
        .unwrap()
        .sample;
    // 只关闭专用测试进程的输入管道，让它自行正常退出。
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    let mut out = [FILETIME::default(); 4];
    // SAFETY: 子进程已正常退出，Child 依然持有原始句柄，四个时间字段独立。
    unsafe {
        GetProcessTimes(
            HANDLE(child.as_raw_handle()),
            &mut out[0],
            &mut out[1],
            &mut out[2],
            &mut out[3],
        )
        .unwrap();
    }
    let ticks = ((out[1].dwHighDateTime as u64) << 32) | out[1].dwLowDateTime as u64;
    let expected =
        SystemTime::UNIX_EPOCH + Duration::from_nanos((ticks - 116_444_736_000_000_000) * 100);
    drop(child);
    let last = get(&|r| {
        r.rows
            .iter()
            .any(|p| p.id == record.id && p.exited.is_some())
    });
    let ended = last.rows.iter().find(|p| p.id == record.id).unwrap();
    eprintln!(
        "after backfill: {}/{} start times",
        last.rows.iter().filter(|p| p.started.is_some()).count(),
        last.rows.len()
    );
    assert!(ended.exited.unwrap().exact);
    assert_eq!(ended.exited.unwrap().at, expected);
    let readings = sample
        .process_history
        .get(ended.key())
        .expect("退出记录应能匹配到原实例的采样");
    let child_memory = readings.memory_bytes.unwrap();
    let history = [sample].into();
    let points = crate::model::process_history::snapshot(&history, parent.key(), None);
    let group = points[0]
        .group
        .expect("子进程退出后仍可回看父进程当时的整组读数");
    // 其他并行测试也可能持有子进程，因此只对已知成员检查下限。
    assert!(group.members >= 2);
    assert!(
        group.readings.memory_bytes.unwrap()
            >= points[0].readings.memory_bytes.unwrap() + child_memory
    );
    assert_eq!(ended.parent.as_ref().unwrap().pid, parent.pid);
    assert!(record.exited.is_none());
    assert_eq!(last.rows.iter().filter(|p| p.id == record.id).count(), 1);
}

#[cfg(windows)]
#[test]
fn late_births_match_only_the_requested_instance_and_preserve_previous_snapshots() {
    let mut book = Ledger::default();
    let unknown = |pid, seq| Observation {
        started: None,
        ..entry(pid, 0, seq)
    };
    book.reconcile(
        vec![unknown(9, 1), entry(11, 9, 6), unknown(14, 2)],
        at(20),
        |_| None,
    );
    let requests = book.unresolved();
    let old = take(&mut book);
    book.reconcile(vec![unknown(9, 1), unknown(14, 3)], at(22), |_| None);
    let replacement = live(&take(&mut book), 14).id;
    book.resolve(
        [
            (requests[&9], at(4)),
            (requests[&14], at(21)),
            (replacement, at(30)),
        ]
        .into(),
    );
    let report = take(&mut book);
    assert_eq!(live(&report, 9).started, Some(at(4)));
    assert_eq!(live(&old, 9).started, None);
    assert!(
        report
            .rows
            .iter()
            .filter(|p| p.pid == 14)
            .all(|p| p.started.is_none())
    );
    let child = report.rows.iter().find(|p| p.pid == 11).unwrap();
    assert!(child.exited.is_some());
    assert_eq!(
        child.parent.as_ref().unwrap().instance.as_ref().unwrap().0,
        requests[&9]
    );
}

#[cfg(windows)]
#[test]
fn compatible_snapshots_keep_an_entire_child_lifetime_between_two_ui_reads() {
    let mut book = Ledger::default();
    let sample = |book: &mut Ledger| {
        let rows = win::tool_help().unwrap();
        book.reconcile(rows, SystemTime::now(), Clock::capture);
    };
    sample(&mut book);
    let before = take(&mut book);
    let (mut child, key) = crate::actions::tests::controlled_child();
    sample(&mut book);
    // 最后一张表在子进程退出前抓取，等它退出后才处理，不能误建第二个同号实例。
    let last_live = win::tool_help().unwrap();
    let captured = SystemTime::now();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    book.reconcile(last_live, captured, Clock::capture);
    drop(child);
    sample(&mut book);
    let after = take(&mut book);
    assert_eq!(after.rows.iter().filter(|r| r.pid == key.pid).count(), 1);
    let record = after
        .rows
        .iter()
        .find(|r| r.pid == key.pid && r.started == key.started)
        .unwrap();
    assert!(record.exited.unwrap().exact);
    assert!(!record.initial);
    let parent = live(&before, std::process::id());
    assert_eq!(
        record.parent.as_ref().unwrap().instance.as_ref().unwrap().0,
        parent.id
    );
}
