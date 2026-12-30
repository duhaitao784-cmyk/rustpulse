use super::*;
use crate::model::{
    Metrics, Process, ProcessState, Sample,
    daily::{Entry, LIMIT, Metric},
    network::NetworkSnapshot,
};
use std::{fs, time::SystemTime};

const MIB: u64 = 1 << 20;

#[cfg(windows)]
#[test]
fn live_cpu_delta_is_bounded_by_windows_process_times_and_memory_matches_the_sample() {
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let cpu_ms = || {
        let mut times = [FILETIME::default(); 4];
        // SAFETY: 当前进程的伪句柄有效，不由调用方关闭。四个输出指向独立的 FILETIME。
        unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut times[0],
                &mut times[1],
                &mut times[2],
                &mut times[3],
            )
            .unwrap()
        };
        let ticks = |v: FILETIME| u64::from(v.dwHighDateTime) << 32 | u64::from(v.dwLowDateTime);
        (ticks(times[2]) + ticks(times[3])) / 10_000
    };
    let mut collector = super::super::collector::Collector::new().unwrap();
    let before_first = cpu_ms();
    let mut first = collector.sample().unwrap();
    let after_first = cpu_ms();
    let before_second = cpu_ms();
    let mut second = collector.sample().unwrap();
    let after_second = cpu_ms();
    // 保留真实进程读数，固定日期和间隔，使测试不受午夜、校时和机器速度影响。
    let anchor = DateTime::parse_from_rfc3339("2026-02-01T12:15:00+08:00").unwrap();
    first.wall_at = anchor;
    second.wall_at = anchor + Duration::from_secs(1);
    second.sample.at = first.sample.at + Duration::from_secs(1);
    let mut book = Book::default();
    book.record(&first);
    book.record(&second);
    let day = book.summary(anchor.date_naive()).today;
    let me = second
        .processes
        .iter()
        .find(|p| p.key.pid == std::process::id())
        .unwrap();
    let instance = day.rows.iter().find(|r| r.key == Some(me.key)).unwrap();
    let counted = instance.cpu_us.unwrap() / 1000;
    let previous = first.processes.iter().find(|p| p.key == me.key).unwrap();
    assert_eq!(counted, me.cpu_ms - previous.cpu_ms);
    let lower = before_second.saturating_sub(after_first);
    let upper = after_second.saturating_sub(before_first);
    assert!(
        (lower..=upper).contains(&counted),
        "{counted} ms, Windows bounds {lower}..={upper}"
    );
    assert_eq!(instance.average_memory(&day), me.memory_bytes);
    assert_eq!(instance.peak_bytes, me.memory_bytes.unwrap());
}

fn process(name: &str, pid: u32, cpu_ms: u64, mib: u64) -> Process {
    Process {
        name: name.into(),
        key: ProcessKey {
            pid,
            started: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(pid.into())),
        },
        cpu_ms,
        memory_bytes: (mib > 0).then_some(mib * MIB),
        state: ProcessState::Running,
        parent_pid: None,
        run_seconds: 0,
        cpu_percent: None,
        read_bytes_sec: None,
        write_bytes_sec: None,
    }
}

fn frame(start: Instant, ms: u64, processes: Vec<Process>) -> Snapshot {
    let wall_at = DateTime::parse_from_rfc3339("2026-01-31T08:00:00+08:00").unwrap()
        + Duration::from_millis(ms);
    Snapshot {
        wall_at,
        sample: Sample {
            at: start + Duration::from_millis(ms),
            local_time: wall_at.format("%T").to_string(),
            metrics: Metrics {
                logical_cpus: vec![None; 4],
                ..Default::default()
            },
            rankings: Default::default(),
            process_history: Default::default(),
        },
        processes,
        network: NetworkSnapshot::empty(),
    }
}

fn row<'a>(day: &'a Day, name: &str) -> &'a Entry {
    day.rows
        .iter()
        .find(|r| r.key.is_none() && r.name == name)
        .unwrap()
}

#[test]
fn ranks_all_processes_by_cpu_delta_and_memory_time_including_closed_programs() {
    let t = Instant::now();
    let mut book = Book::default();
    let make = |ms, a, b, c, first, second| {
        frame(
            t,
            ms,
            vec![
                process("Browser.exe", 1, a, first),
                process("BROWSER.EXE", 2, b, second),
                process("game.exe", 3, c, 900),
            ],
        )
    };
    let base = make(0, 50_000, 90_000, 400_000, 1000, 1000);
    let date = base.wall_at.date_naive();
    book.record(&base);
    assert!(book.summary(date).today.rows.is_empty());
    book.record(&make(1000, 50_500, 90_500, 400_200, 800, 100));
    book.record(&make(1500, 50_550, 90_550, 400_400, 100, 900));
    book.record(&frame(t, 2500, vec![process("game.exe", 3, 400_800, 900)]));
    let day = book.summary(date).today;
    assert_eq!(day.covered_us, 2_500_000);
    let browser = row(&day, "Browser.exe");
    assert_eq!(browser.cpu_us, Some(1_100_000));
    assert_eq!(browser.average_cpu(&day), Some(11.0));
    assert_eq!(browser.average_memory(&day), Some(560 * MIB));
    assert_eq!(browser.peak_bytes, 1000 * MIB);
    assert_eq!(browser.observed_us, 1_500_000);
    assert_eq!(
        day.rows[day.ranked(Metric::Cpu, false)[0]].name,
        "Browser.exe"
    );
    assert_eq!(
        day.rows[day.ranked(Metric::Memory, false)[0]].name,
        "game.exe"
    );
    assert_eq!(
        day.rows[day.ranked(Metric::Peak, false)[0]].name,
        "Browser.exe"
    );
    assert_eq!(
        day.rows[day.ranked(Metric::Cpu, true)[0]].key.unwrap().pid,
        3
    );
    assert_eq!(day.ranked(Metric::Cpu, true).len(), 3);
}

#[test]
fn midnight_splits_the_interval_and_rotates_local_calendar_days() {
    let t = Instant::now();
    let mut book = Book::default();
    let mut sample = frame(t, 0, vec![process("a", 1, 1000, 512)]);
    sample.wall_at = DateTime::parse_from_rfc3339("2026-01-31T23:59:59.250+08:00").unwrap();
    book.record(&sample);
    sample.wall_at += Duration::from_secs(1);
    sample.sample.at += Duration::from_secs(1);
    sample.processes[0].cpu_ms = 1800;
    book.record(&sample);
    let today = sample.wall_at.date_naive();
    let result = book.summary(today);
    let prev = result.yesterday.unwrap();
    assert_eq!(prev.date.to_string(), "2026-01-31");
    assert_eq!(result.today.date.to_string(), "2026-02-01");
    assert_eq!(prev.covered_us, 750_000);
    assert_eq!(result.today.covered_us, 250_000);
    assert_eq!(row(&prev, "a").cpu_us, Some(600_000));
    assert_eq!(row(&result.today, "a").cpu_us, Some(200_000));
    assert_eq!(
        row(&result.today, "a").average_memory(&result.today),
        Some(512 * MIB)
    );
    sample.wall_at += Duration::from_secs(86400);
    sample.sample.at += Duration::from_secs(86400);
    book.record(&sample);
    let result = book.summary(sample.wall_at.date_naive());
    assert_eq!(result.yesterday.unwrap().date, today);
    assert_eq!(result.today.covered_us, 0);
    assert_eq!(book.days.len(), 1);
}

#[test]
fn a_full_day_rolls_into_yesterday_without_storing_86400_snapshots() {
    let mut sample = frame(
        Instant::now(),
        0,
        vec![process("render.exe", 7, 4_000_000, 8192)],
    );
    sample.wall_at = DateTime::parse_from_rfc3339("2026-12-31T00:00:00+08:00").unwrap();
    let mut book = Book::default();
    book.record(&sample);
    for _ in 0..86_400 {
        sample.sample.at += Duration::from_secs(1);
        sample.wall_at += Duration::from_secs(1);
        sample.processes[0].cpu_ms += 1_500;
        book.record(&sample);
    }
    let summary = book.summary(sample.wall_at.date_naive());
    let yesterday = summary.yesterday.as_ref().unwrap();
    assert_eq!(summary.today.date.to_string(), "2027-01-01");
    assert_eq!(summary.today.covered_us, 0);
    assert_eq!(yesterday.covered_us, 86_400_000_000);
    assert_eq!(yesterday.rows.len(), 2);
    let job = row(yesterday, "render.exe");
    assert_eq!(job.cpu_us, Some(129_600_000_000));
    assert_eq!(job.average_cpu(yesterday), Some(37.5));
    assert_eq!(job.average_memory(yesterday), Some(8 * 1024 * MIB));
    // 高频、大内存进程的日积分会超出 u64，持久化也要完整保留。
    assert!(job.byte_us > u128::from(u64::MAX));
    let bytes = serde_json::to_vec(&summary).unwrap();
    let cached: Summary = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        row(&cached.yesterday.unwrap(), "render.exe").byte_us,
        job.byte_us
    );
}

#[test]
fn gaps_failures_clock_jumps_and_resets_never_inflate_totals() {
    let t = Instant::now();
    let mut tracker = Tracker::new();
    let slot = Mutex::new(Slot::default());
    let snap = |ms, cpu| frame(t, ms, vec![process("work", 1, cpu, 300)]);
    tracker.observe(&Ok(snap(0, 5)), &slot);
    tracker.observe(&Ok(snap(1000, 155)), &slot);
    tracker.observe_on(&Err("中断"), &slot, tracker.date);
    assert_eq!(
        slot.lock()
            .unwrap()
            .report
            .as_ref()
            .unwrap()
            .data
            .today
            .covered_us,
        1_000_000
    );
    assert_eq!(
        slot.lock().unwrap().report.as_ref().unwrap().error,
        Some("中断")
    );
    for (ms, cpu) in [(1600, 300), (7000, 9_000), (8000, 1)] {
        tracker.observe(&Ok(snap(ms, cpu)), &slot);
    }
    let mut jump = snap(9000, 50_000);
    jump.wall_at += Duration::from_secs(3600);
    tracker.observe(&Ok(jump), &slot);
    let report = slot.lock().unwrap().report.take().unwrap();
    let day = report.data.today;
    assert!(report.error.is_none());
    assert_eq!(day.covered_us, 2_000_000);
    assert_eq!(row(&day, "work").cpu_us, Some(150_000));
    assert_eq!(row(&day, "work").average_memory(&day), Some(300 * MIB));
}

#[test]
fn new_instances_get_only_their_own_time_and_unverified_pids_only_contribute_memory() {
    let t = Instant::now();
    let mut book = Book::default();
    let base = frame(t, 0, vec![process("old", 22, 100, 10)]);
    let born = SystemTime::from(base.wall_at) + Duration::from_millis(700);
    book.record(&base);
    let mut next = frame(
        t,
        1000,
        vec![process("new", 22, 45, 500), process("other", 23, 40, 100)],
    );
    next.processes[0].key.started = Some(born);
    next.processes[1].key.started = None;
    book.record(&next);
    let day = book.summary(next.wall_at.date_naive()).today;
    assert_eq!(row(&day, "new").observed_us, 300_000);
    assert_eq!(row(&day, "new").cpu_us, Some(45_000));
    assert_eq!(row(&day, "new").average_memory(&day), Some(150 * MIB));
    assert_eq!(row(&day, "other").cpu_us, None);
    assert_eq!(row(&day, "other").average_memory(&day), Some(100 * MIB));
    assert_eq!(day.ranked(Metric::Memory, true).len(), 1);
}

#[test]
fn churn_preserves_leaders_and_aggregate_totals_without_keeping_every_instance() {
    let t = Instant::now();
    let mut book = Book::default();
    let rows = |n| {
        (1..=850)
            .rev()
            .map(|pid| process("worker", pid, n * pid as u64, 851 - pid as u64))
            .collect()
    };
    book.record(&frame(t, 0, rows(0)));
    book.record(&frame(t, 1000, rows(1)));
    let last = frame(t, 2000, vec![]);
    book.record(&last);
    let day = book.summary(last.wall_at.date_naive()).today;
    assert!(day.rows.len() <= 3 * LIMIT + 1);
    assert_eq!(day.ranked(Metric::Cpu, true).len(), LIMIT);
    assert_eq!(
        day.rows[day.ranked(Metric::Cpu, true)[0]].key.unwrap().pid,
        850
    );
    assert_eq!(
        day.rows[day.ranked(Metric::Memory, true)[0]]
            .key
            .unwrap()
            .pid,
        1
    );
    assert_eq!(row(&day, "worker").cpu_us, Some(850 * 851 / 2 * 1000));
}

#[test]
fn optional_summary_survives_restart_without_counting_offline_time_or_overwriting_a_lock() {
    let dir = std::env::temp_dir().join(format!(
        "rustpulse-daily-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    let t = Instant::now();
    let slot = Mutex::new(Slot::default());
    let mut tracker = Tracker::new();
    tracker.store = Store::new(Some(dir.clone()));
    assert!(tracker.store.load().is_none());
    assert!(tracker.store.error.is_none());
    let snap = |ms, cpu| frame(t, ms, vec![process("测试.exe", 5, cpu, 2048)]);
    tracker.observe(&Ok(snap(0, 100)), &slot);
    tracker.observe(&Ok(snap(1000, 400)), &slot);
    assert!(!dir.exists());
    slot.lock().unwrap().save = Some(true);
    tracker.observe(&Ok(snap(2000, 800)), &slot);
    assert!(tracker.store.enabled());
    assert!(tracker.store.error.is_none());
    let mut other = Store::new(Some(dir.clone()));
    assert!(other.load().is_none() && other.error.is_some());
    tracker.observe(&Ok(snap(3000, 1000)), &slot);
    tracker.finish(&slot);
    drop(tracker);
    let restored = Store::new(Some(dir.clone())).load().unwrap();
    let date = restored.today.date;
    assert_eq!(row(&restored.today, "测试.exe").cpu_us, Some(900_000));
    let mut book = Book::restore(restored);
    book.record(&snap(90000, 100000));
    book.record(&snap(91000, 100100));
    let resumed = book.summary(date);
    assert_eq!(resumed.today.covered_us, 4_000_000);
    assert_eq!(row(&resumed.today, "测试.exe").cpu_us, Some(1_000_000));
    assert_eq!(resumed.today.ranked(Metric::Cpu, true).len(), 1);
    let mut store = Store::new(Some(dir.clone()));
    store.load().unwrap();
    store.write(false, &resumed);
    let path = dir.join("daily-v1.json");
    assert!(!path.exists());
    fs::write(&path, "invalid").unwrap();
    let mut invalid = Store::new(Some(dir.clone()));
    assert!(invalid.load().is_none() && invalid.error.is_some());
    invalid.write(true, &resumed);
    assert_eq!(fs::read_to_string(&path).unwrap(), "invalid");
    fs::remove_file(path).unwrap();
    fs::remove_file(dir.join("daily-v1.lock")).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn blocked_data_directory_keeps_the_report_in_memory_and_preserves_the_obstruction() {
    // 用同名文件模拟无法创建 data 目录，测试不依赖当前用户的写权限。
    let path = std::env::temp_dir().join(format!(
        "rustpulse-blocked-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    fs::write(&path, "保留原文件").unwrap();
    let mut tracker = Tracker::new();
    tracker.store = Store::new(Some(path.clone()));
    assert!(tracker.store.load().is_none());
    let t = Instant::now();
    let slot = Mutex::new(Slot::default());
    tracker.observe(&Ok(frame(t, 0, vec![])), &slot);
    slot.lock().unwrap().save = Some(true);
    tracker.observe(&Ok(frame(t, 1000, vec![])), &slot);
    let report = slot.into_inner().unwrap().report.unwrap();
    assert!(!report.saving && report.storage_error.is_some());
    assert_eq!(report.data.today.covered_us, 1_000_000);
    assert_eq!(fs::read_to_string(&path).unwrap(), "保留原文件");
    fs::remove_file(path).unwrap();
}
