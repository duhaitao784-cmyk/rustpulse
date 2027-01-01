use super::*;
use crate::model::alerts::{AppRule, AppRules, Limits, Origin};
use group::child;

fn app(name: &str, scope: Scope, limits: Option<Limits>) -> AppRule {
    AppRule {
        cooldown_minutes: 0,
        name: name.into(),
        scope,
        enabled: true,
        limits,
        muted: limits.is_none(),
    }
}

fn with_apps(entries: Vec<AppRule>) -> Rules {
    Rules {
        apps: AppRules::new(entries).unwrap().into(),
        ..short()
    }
}

fn named(name: &str, pid: u32, cpu: f32, mib: u64) -> Process {
    Process {
        name: name.into(),
        ..process(pid, cpu, mib)
    }
}

#[cfg(windows)]
#[test]
fn saved_rules_detect_a_real_group_and_quiet_its_two_individual_processes() {
    let mut collector = crate::monitor::Collector::new().unwrap();
    let name = std::env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_uppercase();
    let limits = Limits {
        cpu_enabled: false,
        memory_mib: 1,
        ..short().single
    };
    let mut rules = with_apps(vec![
        app(&name, Scope::Single, None),
        app(&name, Scope::Group, Some(limits)),
    ]);
    rules.single = limits;
    let dir = tempfile::tempdir().unwrap();
    crate::settings::save(dir.path(), &rules).unwrap();
    let mut d = Detector::new(crate::settings::load(dir.path()).unwrap());
    let parent = crate::actions::tests::actual_key(std::process::id());
    let (mut child, key) = crate::actions::tests::controlled_child();
    let start = Instant::now();
    for s in 0..=3 {
        let mut data = collector.sample().unwrap().processes;
        data.retain(|p| p.key == parent || p.key == key);
        let notice = d.observe(&frame(start + Duration::from_secs(s), data));
        if s == 3 {
            let batch = notice.unwrap();
            assert_eq!(
                (batch.first.scope, batch.first.key, batch.count),
                (Scope::Group, parent, 1)
            );
            assert!(batch.first.origin.custom && !batch.first.origin.muted);
            assert_eq!(batch.first.trigger.top.len(), 2);
        } else {
            assert!(notice.is_none());
        }
    }
    assert!(child.wait().unwrap().success());
    let r = d.take_report().unwrap();
    assert_eq!((r.last_id, r.muted_count), (3, 2));
    let singles: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.scope == Scope::Single)
        .collect();
    assert!(singles.iter().all(|e| e.origin.muted));
    let bytes: u64 = singles
        .iter()
        .map(|e| e.trigger.readings.memory_bytes.unwrap())
        .sum();
    assert_eq!(r.events[0].trigger.readings.memory_bytes, Some(bytes));
}

#[test]
fn full_name_overrides_only_its_scope_and_each_instance_has_its_own_timer() {
    let limits = Limits {
        cpu_percent: 25,
        memory_enabled: false,
        seconds: 5,
        ..short().single
    };
    let mut d = Detector::new(with_apps(vec![app(
        "CODE.exe",
        Scope::Single,
        Some(limits),
    )]));
    let start = Instant::now();
    for s in 0..=7 {
        let rows = vec![
            named("Code.exe", 1, 25.0, 5000),
            named("code.EXE", 2, if s < 2 { 24.99 } else { 27.0 }, 5000),
            named("xcode.exe", 3, 25.0, 2048),
            named("Code.exe.bak", 4, 25.0, 1),
        ];
        let notice = d.observe(&frame(start + Duration::from_secs(s), rows));
        match s {
            3 => {
                let e = notice.unwrap().first;
                assert_eq!((e.key.pid, e.metric, e.limit), (3, Metric::Memory, 2048.0));
                assert_eq!(e.origin, Origin::default());
            }
            5 | 7 => {
                let e = notice.unwrap().first;
                assert_eq!(e.key.pid, if s == 5 { 1 } else { 2 });
                assert_eq!((e.metric, e.limit, e.seconds), (Metric::Cpu, 25.0, 5));
                assert!(e.origin.custom && !e.origin.muted);
            }
            _ => assert!(notice.is_none()),
        }
    }
    let r = d.take_report().unwrap();
    assert_eq!((r.last_id, r.muted_count), (3, 0));
    assert_eq!(r.leaders[1].as_ref().unwrap().pid, 3);
}

#[test]
fn a_changed_name_cannot_reuse_another_apps_streak_or_peak() {
    let start = Instant::now();
    let mut d = Detector::new(with_apps(vec![app("new.exe", Scope::Single, None)]));
    for s in 0..=7 {
        let (name, value) = match s {
            0..=3 => ("old.exe", 95.0),
            4..=5 => ("new.exe", 55.0),
            _ => ("NEW.EXE", 60.0),
        };
        let notice = d.observe(&frame(
            start + Duration::from_secs(s),
            vec![named(name, 1, value, 100)],
        ));
        assert_eq!(notice.is_some(), s == 3);
    }
    let report = d.take_report().unwrap();
    let [new, old] = report.events.as_slice() else {
        panic!("更名后应重新计时")
    };
    assert_eq!(old.status, Status::Interrupted);
    assert_eq!(
        (new.duration.as_secs(), new.peak.value, new.origin.muted),
        (3, 60.0, true)
    );
}

#[test]
fn group_rule_uses_only_the_root_and_can_run_with_both_global_scopes_off() {
    let limits = Limits {
        cpu_enabled: false,
        memory_mib: 150,
        ..short().single
    };
    let mut rules = with_apps(vec![
        app("worker-1.exe", Scope::Group, Some(limits)),
        app("worker-4.exe", Scope::Group, Some(limits)),
        app("worker-1.exe", Scope::Single, None),
    ]);
    rules.single = rules.group;
    assert!(rules.enabled() && !rules.scope_enabled(Scope::Single));
    let mut d = Detector::new(rules);
    let start = Instant::now();
    for s in 0..=4 {
        let rows = vec![
            process(1, 80.0, 100),
            child(2, 1, 1.0, 50),
            process(3, 0.0, 200),
            child(4, 3, 0.0, 400),
        ];
        let notice = d.observe(&frame(start + Duration::from_secs(s), rows));
        if s == 3 {
            let batch = notice.unwrap();
            assert_eq!(batch.count, 1);
            let e = batch.first;
            assert_eq!(
                (e.key.pid, e.scope, e.metric, e.limit),
                (1, Scope::Group, Metric::Memory, 150.0)
            );
            assert!(e.origin.custom && !e.origin.muted);
            assert_eq!(e.trigger.top.len(), 2);
        } else {
            assert!(notice.is_none());
        }
    }
    let r = d.take_report().unwrap();
    assert_eq!(r.last_id, 1);
    assert!(r.group_leaders[0].is_none());
    assert_eq!(r.group_leaders[1].as_ref().unwrap().pid, 1);
    assert!(r.leaders.iter().all(Option::is_none));
}

#[test]
fn nested_groups_compare_their_own_deadlines_and_keep_independent_branches() {
    let base = Limits {
        cpu_percent: 40,
        ..short().single
    };
    for (child_seconds, expected) in [(3, 2), (5, 1)] {
        let mut d = Detector::new(with_apps(vec![
            app("worker-1.exe", Scope::Group, Some(base)),
            app(
                "worker-2.exe",
                Scope::Group,
                Some(Limits {
                    cpu_percent: 25,
                    seconds: child_seconds,
                    ..base
                }),
            ),
            app("worker-4.exe", Scope::Group, Some(base)),
        ]));
        let start = Instant::now();
        for s in 0..=7 {
            let rows = vec![
                process(1, 15.0, 1),
                child(2, 1, 5.0, 1),
                child(3, 2, 20.0, 1),
                process(4, 20.0, 1),
                child(5, 4, 20.0, 1),
            ];
            let notice = d.observe(&frame(start + Duration::from_secs(s), rows));
            if s == 3 {
                assert_eq!(notice.unwrap().count, 2);
            } else {
                assert!(notice.is_none());
            }
        }
        let mut pids: Vec<_> = d
            .take_report()
            .unwrap()
            .events
            .iter()
            .map(|e| e.key.pid)
            .collect();
        pids.sort();
        assert_eq!(pids, [expected, 4]);
    }
}

#[test]
fn muted_records_retain_both_snapshots_but_never_join_or_lead_a_notification() {
    let mut quiet = app("worker-3.exe", Scope::Single, Some(short().single));
    quiet.muted = true;
    let mut d = Detector::new(with_apps(vec![
        app("worker-1.exe", Scope::Single, None),
        quiet,
        app("worker-5.exe", Scope::Single, None),
    ]));
    let start = Instant::now();
    for s in 0..=5 {
        let rows = (1..=5)
            .map(|id| {
                process(
                    id,
                    1.0,
                    match s {
                        0 => 3100,
                        4 => 4500,
                        5 => 100,
                        _ => 2300,
                    },
                )
            })
            .collect();
        let notice = d.observe(&frame(start + Duration::from_secs(s), rows));
        if s == 3 {
            let notice = notice.unwrap();
            assert_eq!((notice.first.key.pid, notice.count), (2, 2));
            notice.complete(true);
        } else {
            assert!(notice.is_none());
        }
    }
    let r = d.take_report().unwrap();
    assert_eq!((r.last_id, r.muted_count), (5, 3));
    for e in r.events {
        assert_eq!(e.origin.muted, e.key.pid % 2 == 1);
        assert_eq!(e.origin.custom, e.key.pid == 3);
        assert_eq!(
            e.notification.get().copied(),
            (!e.origin.muted).then_some(NotificationResult::Submitted)
        );
        assert_eq!(
            (e.trigger.value, e.peak.value, e.status),
            (2300.0, 4500.0, Status::Recovered)
        );
    }
}

#[test]
fn muting_preserves_time_and_changing_a_limit_restarts_only_the_affected_metric() {
    let start = Instant::now();
    let mut d = Detector::new(short());
    let tick = |s| {
        frame(
            start + Duration::from_secs(s),
            vec![process(1, 80.0, 3000), process(2, 80.0, 1)],
        )
    };
    d.observe(&tick(0));
    d.observe(&tick(1));
    let mut entry = app("WORKER-1.EXE", Scope::Single, None);
    d.configure(with_apps(vec![entry.clone()]));
    d.observe(&tick(2));
    let first = d.observe(&tick(3)).unwrap();
    assert_eq!((first.count, first.first.key.pid), (1, 2));
    entry.muted = false;
    entry.limits = Some(Limits {
        cpu_percent: 75,
        ..short().single
    });
    d.configure(with_apps(vec![entry.clone()]));
    let before = d.take_report().unwrap();
    assert_eq!(before.events[2].status, Status::RuleChanged);
    assert!(before.events[2].origin.muted);
    assert_eq!(before.events[2].limit, 50.0);
    for s in 4..7 {
        assert!(d.observe(&tick(s)).is_none());
    }
    let second = d.observe(&tick(7)).unwrap();
    assert_eq!((second.count, second.first.limit), (1, 75.0));
    entry.enabled = false;
    d.configure(with_apps(vec![entry]));
    d.observe(&tick(8));
    d.configure(short());
    d.observe(&tick(9));
    d.observe(&tick(10));
    let fallback = d.observe(&tick(11)).unwrap().first;
    assert_eq!((fallback.limit, fallback.origin), (50.0, Origin::default()));
    let r = d.take_report().unwrap();
    assert_eq!((r.last_id, r.muted_count), (5, 2));
    assert_eq!(r.events[1].status, Status::RuleChanged);
    for e in &r.events[2..4] {
        assert_eq!((e.duration.as_secs(), e.status), (11, Status::Active));
    }
    assert!(r.events[3].origin.muted);
}

#[test]
fn silent_only_follows_global_changes_and_history_eviction_does_not_create_unread_events() {
    let start = Instant::now();
    let mut rules = with_apps(vec![app("静音.exe", Scope::Single, None)]);
    rules.single.memory_mib = 1024;
    let mut d = Detector::new(rules);
    for s in 0..=4 {
        let rows = if s == 4 {
            vec![]
        } else {
            (1..=150)
                .map(|id| named("静音.EXE", id, 0.0, 1024))
                .collect()
        };
        assert!(
            d.observe(&frame(start + Duration::from_secs(s), rows))
                .is_none()
        );
    }
    let r = d.take_report().unwrap();
    assert_eq!(
        (r.events.len(), r.last_id, r.muted_count),
        (MAX_FINISHED, 150, 150)
    );
    assert!(
        r.events
            .iter()
            .all(|e| e.limit == 1024.0 && e.origin.muted && !e.origin.custom)
    );
}
