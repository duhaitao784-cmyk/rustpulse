use super::*;
use crate::model::{
    ProcessKey,
    alerts::{AlertSnapshot, MAX_ARCHIVED, Origin, Status},
    process_history::Readings,
};

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
}

fn sample(name: &str, stamp: &str, seconds: u64) -> Alert {
    let wall_at = stamp
        .parse::<chrono::DateTime<chrono::FixedOffset>>()
        .unwrap();
    let start = wall_at - Duration::from_secs(5);
    let point = Arc::new(AlertSnapshot {
        at: None,
        wall_at,
        value: 3072.0,
        readings: Readings {
            memory_bytes: Some(3072 << 20),
            ..Default::default()
        },
        members: 1,
        top: Vec::new(),
    });
    Alert {
        id: 0,
        name: name.into(),
        key: ProcessKey {
            pid: 444,
            started: Some(std::time::UNIX_EPOCH),
        },
        metric: Metric::Memory,
        scope: Scope::Single,
        origin: Origin::default(),
        trigger: point.clone(),
        peak: point,
        limit: 2048.0,
        seconds: 5,
        start,
        duration: Duration::from_secs(seconds),
        last_high: start + Duration::from_secs(seconds),
        status: Status::Recovered,
        notification: Default::default(),
    }
}

fn simple(name: &str, seconds: u64) -> Arc<Alert> {
    Arc::new(sample(name, "2027-01-01T09:00:00+08:00", seconds))
}

#[test]
fn trigger_day_uses_saved_local_calendar_across_midnight_offsets_and_years() {
    let rows = [
        "2027-01-02T01:00:00+08:00",
        "2027-01-01T00:00:01+08:00", // 开始在上年，触发在元旦。
        "2026-12-31T23:59:59-07:00", // UTC 已是元旦，原始本地日期仍在昨天。
        "2026-12-26T14:24:00+08:00",
        "2026-12-25T14:24:00+08:00",
        "2026-12-03T14:24:00+08:00",
        "2026-12-02T14:24:00+08:00",
    ]
    .map(|stamp| Arc::new(sample("跨年.exe", stamp, 60)));
    for (period, len, n) in [
        (Period::Today, 1, 1),
        (Period::Yesterday, 1, 1),
        (Period::Week, 7, 3),
        (Period::Month, 30, 5),
    ] {
        let stats = Statistics::build(&rows, period, today(), Sort::Count);
        assert_eq!(stats.days.len(), len);
        assert_eq!(stats.counts, Counts { cpu: 0, memory: n });
        assert_eq!(stats.days[0].counts.total(), 1);
        assert_eq!(stats.ranking[0].total, Duration::from_secs(60 * n as u64));
        assert_eq!(
            stats.days.iter().map(|d| d.counts.total()).sum::<usize>(),
            n
        );
        if len > 1 {
            assert_eq!(stats.days[1].counts.total(), 0);
            assert_eq!(stats.days.last().unwrap().date, today());
        }
    }
    let stats = Statistics::build(&rows, Period::Yesterday, today(), Sort::Count);
    assert_eq!(stats.days[0].date, today().pred_opt().unwrap());
    assert!(Arc::ptr_eq(
        stats.ranking[0].peaks[Metric::Memory as usize]
            .as_ref()
            .unwrap(),
        &rows[2]
    ));
}

#[test]
fn same_name_merges_instances_but_separates_scopes_metrics_and_peak_sources() {
    let mut cpu = sample("Code.EXE", "2027-01-01T01:10:10+08:00", 23);
    cpu.key.pid = 123;
    cpu.metric = Metric::Cpu;
    cpu.origin = Origin {
        custom: true,
        muted: true,
    };
    cpu.limit = 50.0;
    for (point, value) in [(&mut cpu.trigger, 55.0), (&mut cpu.peak, 87.5)] {
        let point = Arc::make_mut(point);
        point.value = value;
        point.readings.cpu_percent = Some(value as f32);
    }
    let mut other = cpu.clone();
    other.name = "code.exe".into();
    other.key.pid = 124;
    other.origin.muted = false;
    Arc::make_mut(&mut other.peak).value = 80.0;
    let mut group = sample("code.exe", "2027-01-01T01:11:10+08:00", 70);
    group.scope = Scope::Group;
    group.status = Status::Stopped;
    group.origin.muted = true;
    let rows = [
        Arc::new(cpu),
        Arc::new(other),
        simple("CODE.exe", 34),
        Arc::new(group),
        simple("VSCode.exe", 14),
    ];
    let stats = Statistics::build(&rows, Period::Today, today(), Sort::Count);
    assert_eq!(stats.counts, Counts { cpu: 2, memory: 3 });
    assert_eq!(stats.days[0].counts, stats.counts);
    assert_eq!((stats.apps, stats.muted, stats.ranking.len()), (2, 2, 3));
    assert_eq!(stats.longest, Duration::from_secs(70));
    let first = &stats.ranking[0];
    assert_eq!(first.scope, Scope::Single);
    assert_eq!(first.counts, Counts { cpu: 2, memory: 1 });
    assert_eq!(first.muted, 1);
    assert_eq!(first.total, Duration::from_secs(80));
    assert_eq!(first.longest, Duration::from_secs(34));
    assert!(Arc::ptr_eq(
        first.peaks[Metric::Cpu as usize].as_ref().unwrap(),
        &rows[0]
    ));
    assert!(Arc::ptr_eq(
        first.peaks[Metric::Memory as usize].as_ref().unwrap(),
        &rows[2]
    ));
    assert_eq!(stats.ranking[1].scope, Scope::Group);
    assert!(stats.ranking[1].peaks[Metric::Cpu as usize].is_none());
    assert_eq!(stats.ranking[2].name.as_ref(), "VSCode.exe");
}

#[test]
fn sorting_uses_unrounded_durations_and_breaks_ties_consistently() {
    let mut slight = simple("z.exe", 45);
    Arc::make_mut(&mut slight).duration += Duration::from_millis(100);
    let mut rows = vec![
        simple("many.exe", 10),
        simple("many.exe", 10),
        simple("many.exe", 10),
        simple("total.exe", 40),
        simple("total.exe", 40),
        simple("b.exe", 45),
        slight,
        simple("a.exe", 45),
    ];
    for _ in 0..2 {
        let mut stats = Statistics::build(&rows, Period::Month, today(), Sort::Count);
        let order = |s: &Statistics| {
            s.ranking
                .iter()
                .map(|e| e.name.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            order(&stats),
            ["many.exe", "total.exe", "z.exe", "a.exe", "b.exe"]
        );
        stats.sort(Sort::Total);
        assert_eq!(
            order(&stats),
            ["total.exe", "z.exe", "a.exe", "b.exe", "many.exe"]
        );
        stats.sort(Sort::Longest);
        assert_eq!(
            order(&stats),
            ["z.exe", "a.exe", "b.exe", "total.exe", "many.exe"]
        );
        rows.reverse();
    }
}

#[test]
fn full_history_and_empty_results_leave_no_stale_counts_or_missing_days() {
    let mut rows = Vec::new();
    for i in 0..MAX_ARCHIVED {
        let mut event = simple(&format!("task-{:04}.exe", i % 1000), 10);
        Arc::make_mut(&mut event).origin.muted = i % 5 == 0;
        rows.push(event);
    }
    let full = Statistics::build(&rows, Period::Month, today(), Sort::Count);
    assert_eq!(
        (full.apps, full.ranking.len(), full.muted),
        (1000, 1000, 1000)
    );
    assert_eq!(full.counts.total(), MAX_ARCHIVED);
    assert_eq!(full.days[29].counts.total(), MAX_ARCHIVED);
    assert!(
        full.ranking
            .iter()
            .all(|r| r.total == Duration::from_secs(50))
    );
    assert_eq!(full.ranking[999].name.as_ref(), "task-0999.exe");
    let empty = Statistics::build(&[], Period::Week, today(), Sort::Count);
    assert!(empty.ranking.is_empty());
    assert_eq!(
        (
            empty.days.len(),
            empty.apps,
            empty.muted,
            empty.counts.total()
        ),
        (7, 0, 0, 0)
    );
    assert!(empty.days.iter().all(|day| day.counts == Counts::default()));
}
