use super::*;
use crate::model::alerts::{
    AppRule, AppRules,
    quiet::{Category, Change, Mode, Preview, Suppression},
};
use chrono::{DateTime, Utc};

fn rules() -> Rules {
    let mut rules = short();
    let apps = [Scope::Single, Scope::Group].map(|scope| AppRule {
        name: "TEST.exe".to_owned(),
        scope,
        muted: false,
        limits: None,
        enabled: true,
        cooldown_minutes: 1,
    });
    rules.apps = AppRules::new(apps.into()).unwrap().into();
    rules
}

fn application(id: u32, cpu: f32, mib: u64) -> Process {
    Process {
        name: "Test.EXE".into(),
        ..process(id, cpu, mib)
    }
}

fn clock() -> DateTime<Utc> {
    "2027-01-01T00:00:00Z".parse().unwrap()
}

fn reading(base: Instant, s: u64, processes: Vec<Process>) -> Reading {
    let mut result = frame(base + Duration::from_secs(s), processes);
    result.as_mut().unwrap().wall_at = (clock() + Duration::from_secs(s)).fixed_offset();
    result
}

fn trigger(d: &mut Detector, base: Instant, start: u64, id: u32) -> Option<Notice> {
    for s in start..start + 3 {
        assert!(
            d.observe(&reading(base, s, vec![application(id, 75.0, 100)]))
                .is_none()
        );
    }
    d.observe(&reading(base, start + 3, vec![application(id, 80.0, 100)]))
}

fn change(mode: Mode) -> Change {
    Change {
        name: "tESt.exe".into(),
        scope: Scope::Single,
        mode,
    }
}

#[test]
fn cooldown_uses_the_first_allowed_trigger_across_pids_and_never_extends_on_suppression() {
    let base = Instant::now();
    let mut d = Detector::new(rules());
    for (offset, pid, expect) in [
        (0, 11, true),
        (7, 12, false),
        (55, 13, false),
        (60, 14, true),
    ] {
        let notice = trigger(&mut d, base, offset, pid);
        assert_eq!(notice.is_some(), expect);
        if let Some(n) = notice {
            n.complete(true);
        }
        assert!(
            d.observe(&reading(
                base,
                offset + 4,
                vec![application(pid, 96.0, 100)]
            ))
            .is_none()
        );
    }
    let report = d.take_report().unwrap();
    assert_eq!((report.last_id, report.muted_count), (4, 2));
    assert_eq!(report.events.len(), 4);
    for event in &report.events {
        let muted = matches!(event.key.pid, 12 | 13);
        assert_eq!(event.origin.muted, muted);
        assert_eq!(
            event.origin.quiet,
            muted.then_some(Suppression::Cooldown(1))
        );
        assert_eq!(event.notification.get().is_some(), !muted);
        assert_eq!((event.trigger.value, event.peak.value), (80.0, 96.0));
    }
    let preview = Preview::simulate(&report, "test.exe", Scope::Single, 1, clock().date_naive());
    assert_eq!(
        preview,
        Preview {
            eligible: 4,
            kept: 2,
            excluded: 0
        }
    );
}

#[test]
fn independent_resources_and_scopes_share_neither_cooldown_nor_notification_receipts() {
    let base = Instant::now();
    let mut config = rules();
    config.group = config.single;
    let mut d = Detector::new(config);
    let batch = |i| {
        let mut second = application(2, 65.0, 2300);
        second.name = "test.exe".into();
        reading(
            base,
            i,
            vec![
                application(1, 60.0, 2100),
                group::child(7, 1, 0.0, 1),
                second,
                process(4, 70.0, 1),
            ],
        )
    };
    for s in 0..3 {
        assert!(d.observe(&batch(s)).is_none());
    }
    let notice = d.observe(&batch(3)).unwrap();
    assert_eq!(notice.count, 5);
    notice.complete(false);
    let report = d.take_report().unwrap();
    assert_eq!((report.last_id, report.muted_count), (7, 2));
    for e in &report.events {
        assert_eq!(
            e.notification.get().copied(),
            (!e.origin.muted).then_some(NotificationResult::Failed)
        );
        assert_eq!(e.origin.muted, e.key.pid == 2 && e.scope == Scope::Single);
    }
    assert_eq!(
        report
            .events
            .iter()
            .filter(|e| e.scope == Scope::Group)
            .count(),
        2
    );
}

#[test]
fn deadline_is_exclusive_and_silence_neither_restarts_a_streak_nor_schedules_late_notices() {
    let base = Instant::now();
    let mut d = Detector::new(rules());
    d.observe(&reading(base, 0, vec![application(1, 67.0, 1)]));
    let end = clock() + Duration::from_secs(9);
    d.configure(change(Mode::Until(end)).apply(&rules(), clock()).unwrap());
    for s in 1..=5 {
        assert!(
            d.observe(&reading(base, s, vec![application(1, 67.0, 1)]))
                .is_none()
        );
    }
    let report = d.take_report().unwrap();
    assert_eq!(report.events[0].origin.quiet, Some(Suppression::Until(end)));
    assert_eq!(
        report.events[0].trigger.at,
        Some(base + Duration::from_secs(3))
    );
    // 同一事件跨过到期时间仍然保持原状态，新的事件恰好到期时可通知。
    for s in 6..=10 {
        let notice = d.observe(&reading(
            base,
            s,
            vec![application(1, 90.0, 1), application(2, 64.0, 1)],
        ));
        assert_eq!(notice.is_some(), s == 9);
    }
    let report = d.take_report().unwrap();
    assert_eq!((report.last_id, report.muted_count), (2, 1));
    assert_eq!(report.events[0].origin.category(), Category::Normal);
    assert_eq!(report.events[1].origin.category(), Category::Temporary);
    assert_eq!(report.events[1].duration.as_secs(), 10);
    assert_eq!(report.events[1].peak.value, 90.0);
}

#[test]
fn no_desktop_still_cools_and_rule_edits_only_reset_the_relevant_windows() {
    let base = Instant::now();
    let mut config = rules();
    config.desktop = false;
    let mut d = Detector::new(config.clone());
    assert!(trigger(&mut d, base, 0, 1).is_none());
    assert_eq!(d.take_report().unwrap().muted_count, 0);
    config.desktop = true;
    config.single.memory_mib = 3456;
    d.configure(config.clone());
    assert!(trigger(&mut d, base, 7, 2).is_none());
    d.configure(change(Mode::Session).apply(&config, clock()).unwrap());
    assert!(trigger(&mut d, base, 14, 3).is_none());
    let mut restored = config.clone();
    restored.single.cpu_percent = 66;
    d.configure(restored);
    assert!(trigger(&mut d, base, 21, 4).is_some());
    d.configure(short());
    assert!(trigger(&mut d, base, 28, 5).is_some());
    let r = d.take_report().unwrap();
    assert_eq!(r.muted_count, 2);
    assert_eq!(r.events[2].origin.quiet, Some(Suppression::Session));
    assert_eq!(r.events[3].origin.quiet, Some(Suppression::Cooldown(1)));
}

#[test]
fn muted_events_never_start_a_cooldown_or_erase_existing_limits() {
    let base = Instant::now();
    let muted = change(Mode::Always).apply(&rules(), clock()).unwrap();
    let mut d = Detector::new(muted.clone());
    assert!(trigger(&mut d, base, 0, 1).is_none());
    let restored = change(Mode::Unmute).apply(&muted, clock()).unwrap();
    assert_eq!(restored, rules());
    d.configure(restored);
    assert!(trigger(&mut d, base, 6, 1).is_some());
    assert!(trigger(&mut d, base, 12, 2).is_none());
    let report = d.take_report().unwrap();
    assert_eq!(report.events[2].origin.category(), Category::Manual);
    assert_eq!(report.events[0].origin.category(), Category::Cooldown);
    let preview = Preview::simulate(&report, "TEST.EXE", Scope::Single, 0, clock().date_naive());
    assert_eq!(
        preview,
        Preview {
            eligible: 2,
            kept: 2,
            excluded: 1
        }
    );
}
