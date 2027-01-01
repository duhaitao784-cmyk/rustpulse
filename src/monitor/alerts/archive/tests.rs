//! 在独立临时目录验证文件锁、保存、清理和跨重启恢复。
use super::super::tests::{frame, process, short};
use super::*;
use crate::model::alerts::{AppRule, AppRules, MAX_ARCHIVED, Metric, Scope, Status};
use std::{fs, path::Path};

fn start(dir: &Path) -> Session {
    let mut worker = Session::new(
        Arc::new(Mutex::new(Detector::new(short()))),
        Some(dir.to_owned()),
    );
    worker.restore();
    worker
}

fn tick(d: &mut Detector, start: Instant, s: u64, cpu: f32) {
    d.observe(&frame(
        start + Duration::from_secs(s),
        vec![process(111, cpu, 100)],
    ));
}

fn sample_event() -> Alert {
    let mut d = Detector::new(short());
    let base = Instant::now();
    for s in 0..=4 {
        tick(&mut d, base, s, if s == 4 { 0.0 } else { 63.5 });
    }
    d.take_report().unwrap().events.remove(0)
}

#[test]
fn no_opt_in_creates_no_directory_and_enabling_saves_recent_events_immediately() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("data");
    let mut s = start(&dir);
    s.detector.lock().unwrap().log.push(sample_event());
    s.flush(true).unwrap();
    assert!(!dir.exists());
    s.apply(ArchiveAction::Enable, 1);
    let path = dir.join("alerts-v1.json");
    let json = fs::read_to_string(&path).unwrap();
    assert!(json.contains("worker-111.exe") && !json.contains("notification"));
    assert!(!json.contains("\"at\":") && !json.contains("\"id\":"));
    drop(s);
    let next = start(&dir);
    let r = next.detector.lock().unwrap().take_report().unwrap();
    assert!(r.archive.saving && r.archive.error.is_none());
    assert_eq!(r.archive.finished.len(), 1);
    assert!(r.events.is_empty());
    assert_eq!((r.last_id, r.muted_count), (0, 0));
    let restored = &r.archive.finished[0];
    assert_eq!(
        (restored.status, restored.metric, restored.trigger.value),
        (Status::Recovered, Metric::Cpu, 63.5)
    );
    assert!(restored.trigger.at.is_none() && restored.peak.at.is_none());
    assert_eq!(restored.id, 0);
    assert!(restored.notification.get().is_none());
}

#[test]
fn old_group_restores_muted_peaks_and_stops_at_last_sample_without_affecting_reused_pid() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    s.apply(ArchiveAction::Enable, 0);
    let mut rules = short();
    let limits = rules.single;
    rules.single = rules.group;
    rules.apps = AppRules::new(vec![AppRule {
        cooldown_minutes: 0,
        name: "Worker-1.exe".into(),
        scope: Scope::Group,
        enabled: true,
        muted: true,
        limits: Some(limits),
    }])
    .unwrap()
    .into();
    let base = Instant::now();
    let original = {
        let mut d = s.detector.lock().unwrap();
        d.configure(rules);
        for t in 0..=5 {
            let mut child = process(2, if t == 5 { 60.5 } else { 35.5 }, 100);
            child.parent_pid = Some(1);
            child.read_bytes_sec = Some(100.3);
            let mut rows = vec![process(1, 22.4, 100), child];
            if t == 5 {
                let mut other = process(3, 9.0, 100);
                other.parent_pid = Some(1);
                rows.push(other);
            }
            assert!(
                d.observe(&frame(base + Duration::from_secs(t), rows))
                    .is_none()
            );
        }
        d.take_report().unwrap().events.remove(0)
    };
    s.flush(true).unwrap();
    drop(s);
    let next = start(dir.path());
    let mut d = next.detector.lock().unwrap();
    let restored = d.take_report().unwrap();
    let old = &restored.archive.finished[0];
    assert_eq!(
        (old.status, old.scope, old.duration),
        (Status::Stopped, Scope::Group, Duration::from_secs(5))
    );
    assert!(old.origin.custom && old.origin.muted);
    assert_eq!(old.last_high, original.last_high);
    for (a, b) in [
        (&old.trigger, &original.trigger),
        (&old.peak, &original.peak),
    ] {
        assert_eq!(
            (a.wall_at, a.members, a.readings),
            (b.wall_at, b.members, b.readings)
        );
        assert_eq!(a.top.len(), b.top.len());
        assert!(a.at.is_none());
        for (member, src) in a.top.iter().zip(&b.top) {
            assert_eq!(
                (member.key, &member.name, member.readings),
                (src.key, &src.name, src.readings)
            );
        }
    }
    assert_eq!((old.trigger.members, old.peak.members), (2, 3));
    for t in 0..=3 {
        let notice = d.observe(&frame(
            base + Duration::from_secs(20 + t),
            vec![process(1, 91.0, 1)],
        ));
        assert_eq!(notice.is_some(), t == 3);
    }
    let r = d.take_report().unwrap();
    assert_eq!((r.last_id, r.muted_count, r.events[0].id), (1, 0, 1));
    assert_eq!(
        r.archive
            .rows(r.events.iter(), Local::now().date_naive())
            .len(),
        2
    );
    assert_eq!(r.archive.finished[0].status, Status::Stopped);
}

#[test]
fn clear_keeps_live_records_and_never_reintroduces_a_preexisting_active_event() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    s.apply(ArchiveAction::Enable, 0);
    let base = Instant::now();
    let step = |s: &Session, t, cpu| {
        tick(&mut s.detector.lock().unwrap(), base, t, cpu);
    };
    for t in 0..=3 {
        step(&s, t, 70.0);
    }
    s.flush(true).unwrap();
    s.apply(ArchiveAction::Clear, 1);
    for t in 4..6 {
        step(&s, t, 78.0);
    }
    step(&s, 6, 1.0);
    s.flush(true).unwrap();
    {
        let report = s.detector.lock().unwrap().take_report().unwrap();
        assert!(report.archive.saving && report.archive.finished.is_empty());
        assert_eq!(report.events.len(), 1);
        assert_eq!(report.events[0].status, Status::Recovered);
    }
    for t in 7..=10 {
        step(&s, t, 93.0);
    }
    step(&s, 11, 4.0);
    s.flush(true).unwrap();
    drop(s);
    let mut next = start(dir.path());
    let report = next.detector.lock().unwrap().take_report().unwrap();
    assert_eq!(report.archive.finished.len(), 1);
    assert_eq!(report.archive.finished[0].peak.value, 93.0);
    next.apply(ArchiveAction::Clear, 0);
    drop(next);
    let cleared = start(dir.path());
    let r = cleared.detector.lock().unwrap().take_report().unwrap();
    assert!(r.archive.saving && r.archive.finished.is_empty());
}

#[test]
fn lock_conflicts_and_failed_writes_preserve_the_last_valid_file_and_retry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let mut first = start(dir.path());
    let mut second = start(dir.path());
    first.apply(ArchiveAction::Enable, 0);
    let old = fs::read(&path).unwrap();
    second.apply(ArchiveAction::Enable, 0);
    let r = second.detector.lock().unwrap().take_report().unwrap();
    assert!(!r.archive.saving && r.archive.error.unwrap().contains("其他窗口"));
    let another = start(dir.path());
    assert!(another.store.is_none());
    second.apply(ArchiveAction::Disable, 0);
    assert_eq!(fs::read(&path).unwrap(), old);
    let obstruction = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&obstruction, b"busy").unwrap();
    first.detector.lock().unwrap().log.push(sample_event());
    assert!(first.flush(true).is_err());
    first.apply(ArchiveAction::Clear, 1);
    let r = first.detector.lock().unwrap().take_report().unwrap();
    assert!(r.archive.saving && r.archive.error.is_some());
    assert_eq!(r.archive.finished.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(fs::read(&obstruction).unwrap(), b"busy");
    fs::remove_file(obstruction).unwrap();
    first.flush(true).unwrap();
    drop(first);
    second.apply(ArchiveAction::Enable, 0);
    let r = second.detector.lock().unwrap().take_report().unwrap();
    assert!(r.archive.saving && r.archive.error.is_none());
    assert_eq!(r.archive.finished.len(), 1);
    for file in ["daily-v1.json", "alerts.ini", "appearance.ini"] {
        fs::write(dir.path().join(file), b"keep").unwrap();
    }
    second.apply(ArchiveAction::Disable, 0);
    drop(second);
    assert!(!path.exists());
    for file in ["daily-v1.json", "alerts.ini", "appearance.ini"] {
        assert_eq!(fs::read(dir.path().join(file)).unwrap(), b"keep");
    }
}

#[test]
fn malformed_and_unrecognized_archives_are_not_partially_loaded_or_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let mut bad = sample_event();
    Arc::make_mut(&mut bad.peak).value = 0.0;
    let invalid = serde_json::json!({"version":1,"events":[sample_event(),bad]}).to_string();
    for contents in [
        invalid.as_str(),
        r#"{"version":2,"events":[]}"#,
        r#"{"version":1,"events":["#,
        r#"{"events":[]}"#,
    ] {
        fs::write(&path, contents).unwrap();
        let mut s = start(dir.path());
        s.apply(ArchiveAction::Enable, 0);
        s.flush(true).unwrap();
        let r = s.detector.lock().unwrap().take_report().unwrap();
        assert!(!r.archive.saving && r.archive.finished.is_empty());
        assert!(r.archive.error.unwrap().contains("保留原文件"));
        drop(s);
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    }
}

#[test]
fn retention_uses_trigger_calendar_day_and_limits_the_combined_live_and_saved_rows() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    s.apply(ArchiveAction::Enable, 0);
    let sample = sample_event();
    let today = sample.trigger.wall_at.date_naive();
    let dated = |days| {
        let mut e = sample.clone();
        let delta = chrono::Duration::days(days);
        e.start -= delta;
        Arc::make_mut(&mut e.trigger).wall_at -= delta;
        Arc::make_mut(&mut e.peak).wall_at -= delta;
        e.last_high -= delta;
        e
    };
    {
        let mut d = s.detector.lock().unwrap();
        for days in [30, 29, 1, 0] {
            let mut event = dated(days);
            event.id = days as u64 + 1;
            d.log.push(event);
        }
        d.log.prune(today);
        assert_eq!(d.log.archive.finished.len(), 3);
        d.log.prune(today.succ_opt().unwrap());
        assert_eq!(d.log.archive.finished.len(), 2);
        for id in 50..=MAX_ARCHIVED as u64 + 50 {
            d.log.push(Alert {
                id,
                ..sample.clone()
            });
        }
        assert_eq!(d.log.recent.len(), MAX_FINISHED);
        assert_eq!(d.log.archive.finished.len(), MAX_ARCHIVED);
        let mut live = sample.clone();
        live.id = 9999;
        live.status = Status::Active;
        let rows = d.log.archive.rows(std::iter::once(&live), today);
        assert_eq!(rows.len(), MAX_ARCHIVED);
        assert_eq!(rows[0].id, 9999);
        assert_eq!(rows.last().unwrap().id, 52);
    }
    s.flush(true).unwrap();
    drop(s);
    let loaded = start(dir.path());
    assert_eq!(
        loaded.detector.lock().unwrap().log.archive.finished.len(),
        MAX_ARCHIVED
    );
}

#[test]
fn worker_flushes_on_drop_and_respects_a_pending_disable_before_exit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let create = || {
        let d = Arc::new(Mutex::new(Detector::new(short())));
        let writer = Writer::start(d.clone(), Some(dir.path().to_owned()));
        let deadline = Instant::now() + Duration::from_secs(10);
        while d.lock().unwrap().log.archive.busy {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        (d, writer)
    };
    let (d, writer) = create();
    d.lock().unwrap().log.push(sample_event());
    writer.request(ArchiveAction::Enable);
    drop(writer);
    assert!(path.exists());
    let (d, writer) = create();
    assert_eq!(d.lock().unwrap().log.archive.finished.len(), 1);
    let base = Instant::now();
    for t in 0..=3 {
        tick(&mut d.lock().unwrap(), base, t, 91.0);
    }
    drop(writer);
    let (d, writer) = create();
    assert_eq!(d.lock().unwrap().log.archive.finished.len(), 2);
    writer.request(ArchiveAction::Disable);
    drop(writer);
    assert!(!path.exists());
}

#[test]
fn new_and_finished_events_are_batched_and_active_peaks_are_checkpointed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let mut s = start(dir.path());
    s.apply(ArchiveAction::Enable, 0);
    let original = Instant::now();
    let read = || -> Vec<Alert> {
        let file: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        serde_json::from_value(file["events"].clone()).unwrap()
    };
    for t in 0..=3 {
        tick(&mut s.detector.lock().unwrap(), original, t, 55.0);
    }
    s.flush(false).unwrap();
    assert_eq!(read()[0].peak.value, 55.0);
    tick(&mut s.detector.lock().unwrap(), original, 4, 83.0);
    s.last_write = Some(Instant::now() - UPDATE);
    s.flush(false).unwrap();
    assert_eq!(read()[0].peak.value, 55.0);
    s.last_write = Some(Instant::now() - CHECKPOINT);
    s.flush(false).unwrap();
    let active = read();
    assert_eq!(
        (active.len(), active[0].peak.value, active[0].status),
        (1, 83.0, Status::Active)
    );
    tick(&mut s.detector.lock().unwrap(), original, 5, 22.0);
    s.flush(false).unwrap();
    assert_eq!(read()[0].status, Status::Active);
    s.last_write = Some(Instant::now() - UPDATE);
    s.flush(false).unwrap();
    let done = read();
    assert_eq!(
        (done.len(), done[0].peak.value, done[0].status),
        (1, 83.0, Status::Recovered)
    );
}

#[test]
fn rollover_and_restore_prune_expired_records_even_when_no_new_alerts_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let mut old = sample_event();
    let thirty_days = chrono::Duration::days(30);
    Arc::make_mut(&mut old.trigger).wall_at -= thirty_days;
    Arc::make_mut(&mut old.peak).wall_at -= thirty_days;
    old.start -= thirty_days;
    old.last_high -= thirty_days;
    let initial = serde_json::json!({"version":1,"events":[&old]});
    let empty = serde_json::json!({"version":1,"events":[]});
    fs::write(&path, initial.to_string()).unwrap();
    let mut s = start(dir.path());
    let file = || serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(file(), empty);
    // 模拟跨过午夜前已写入、窗口中仍保留的第 30 天记录。
    s.date = Local::now().date_naive().pred_opt().unwrap();
    s.last_write = Some(Instant::now());
    fs::write(&path, initial.to_string()).unwrap();
    {
        let mut d = s.detector.lock().unwrap();
        d.log.archive.insert(Arc::new(old));
        assert_eq!(d.log.archive.finished.len(), 1);
        assert!(!d.log.changed);
    }
    s.flush(false).unwrap();
    assert_eq!(file(), empty);
    assert!(s.detector.lock().unwrap().log.archive.finished.is_empty());
}

#[test]
fn clear_request_keeps_newer_events_that_completed_while_the_request_was_pending() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    s.apply(ArchiveAction::Enable, 0);
    let base = Instant::now();
    let through = {
        let mut d = s.detector.lock().unwrap();
        for t in 0..=3 {
            tick(&mut d, base, t, 55.0);
        }
        let through = d.last_id;
        tick(&mut d, base, 4, 22.0);
        for t in 5..=8 {
            tick(&mut d, base, t, 88.0);
        }
        tick(&mut d, base, 9, 0.0);
        assert_eq!(d.log.archive.finished.len(), 2);
        through
    };
    s.apply(ArchiveAction::Clear, through);
    s.flush(false).unwrap();
    drop(s);
    let restarted = start(dir.path());
    let r = restarted.detector.lock().unwrap().take_report().unwrap();
    assert_eq!(r.archive.finished.len(), 1);
    assert_eq!(r.archive.finished[0].peak.value, 88.0);
    assert_eq!(r.archive.finished[0].status, Status::Recovered);
}

#[test]
fn oversized_archive_and_unwritable_directory_leave_the_previous_files_intact() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let bytes = 64 * 1024 * 1024 + 1;
    fs::File::create(&path).unwrap().set_len(bytes).unwrap();
    let mut s = start(dir.path());
    s.apply(ArchiveAction::Enable, 0);
    assert!(s.store.is_none());
    assert!(s.detector.lock().unwrap().log.archive.error.is_some());
    assert_eq!(fs::metadata(&path).unwrap().len(), bytes);
    let mut blocked = start(&path);
    blocked.apply(ArchiveAction::Enable, 0);
    let r = blocked.detector.lock().unwrap().take_report().unwrap();
    assert!(!r.archive.saving && r.archive.error.is_some() && !r.archive.busy);
    assert_eq!(fs::metadata(&path).unwrap().len(), bytes);
}

#[test]
fn suppression_reasons_survive_restore_and_invalid_state_keeps_original_file() {
    use crate::model::alerts::quiet::{Category, Suppression};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let event = sample_event();
    let end = event.trigger.wall_at.to_utc() + Duration::from_secs(30);
    let mut rows = vec![event.clone(); 5];
    rows[1].origin.muted = true;
    rows[2].origin.suppress(Suppression::Session);
    rows[3].origin.suppress(Suppression::Until(end));
    rows[4].origin.suppress(Suppression::Cooldown(12));
    let mut saved = serde_json::json!({"version":1,"events":rows});
    for index in 0..=1 {
        assert!(saved["events"][index]["origin"].get("quiet").is_none());
    }
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    let s = start(dir.path());
    let report = s.detector.lock().unwrap().take_report().unwrap();
    assert!(report.archive.error.is_none() && report.archive.saving);
    assert_eq!(
        report
            .archive
            .finished
            .iter()
            .map(|e| e.origin.category())
            .collect::<Vec<_>>(),
        [
            Category::Normal,
            Category::Manual,
            Category::Temporary,
            Category::Temporary,
            Category::Cooldown
        ]
    );
    assert_eq!(
        report.archive.finished[3].origin.quiet,
        Some(Suppression::Until(end))
    );
    assert_eq!((report.last_id, report.muted_count), (0, 0));
    drop(s);
    for reason in [
        serde_json::json!({"cooldown":0}),
        serde_json::json!({"cooldown":1441}),
        serde_json::json!({"until":event.trigger.wall_at}),
        serde_json::json!("invalid"),
    ] {
        saved["events"][4]["origin"]["quiet"] = reason;
        let data = serde_json::to_vec(&saved).unwrap();
        fs::write(&path, &data).unwrap();
        let worker = start(dir.path());
        assert!(worker.detector.lock().unwrap().log.archive.error.is_some());
        drop(worker);
        assert_eq!(fs::read(&path).unwrap(), data);
    }
    saved["events"][4]["origin"]["quiet"] = serde_json::json!("session");
    saved["events"][4]["origin"]["muted"] = serde_json::json!(false);
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(
        start(dir.path())
            .detector
            .lock()
            .unwrap()
            .log
            .archive
            .error
            .is_some()
    );
}
