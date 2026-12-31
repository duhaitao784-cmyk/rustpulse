use super::*;
use crate::model::alerts::{Limits, Scope};

fn grouped() -> Rules {
    Rules {
        group: Limits {
            cpu_enabled: true,
            cpu_percent: 50,
            memory_enabled: true,
            memory_mib: 4096,
            seconds: 3,
        },
        ..short()
    }
}

pub(super) fn child(pid: u32, parent: u32, cpu: f32, mib: u64) -> Process {
    Process {
        parent_pid: Some(parent),
        ..process(pid, cpu, mib)
    }
}

#[cfg(windows)]
#[test]
fn real_child_group_alert_matches_the_exact_working_sets_in_replay() {
    let mut collector = crate::monitor::Collector::new().unwrap();
    let parent = crate::actions::tests::actual_key(std::process::id());
    let (mut child, key) = crate::actions::tests::controlled_child();
    let mut rules = grouped();
    rules.single.cpu_enabled = false;
    rules.single.memory_enabled = false;
    rules.group.cpu_enabled = false;
    rules.group.memory_mib = 1;
    rules.desktop = false;
    let mut detector = Detector::new(rules);
    let start = Instant::now();
    // 只选测试进程和专用子进程，排除其他并发测试。使用确定的采样时间。
    let mut tick = |s| {
        let mut data = collector.sample().unwrap().processes;
        data.retain(|p| p.key == parent || p.key == key);
        frame(start + Duration::from_secs(s), data)
    };
    for s in 0..3 {
        assert!(detector.observe(&tick(s)).is_none());
    }
    let trigger = tick(3);
    detector.observe(&trigger);
    assert!(child.wait().unwrap().success());
    detector.observe(&tick(4));
    let report = detector.take_report().unwrap();
    let [event] = report.events.as_slice() else {
        panic!("应只触发一条组提醒")
    };
    assert_eq!(
        (event.key, event.trigger.members, event.status),
        (parent, 2, Status::GroupEnded)
    );
    let sample = trigger.unwrap().sample;
    assert_eq!(event.trigger.at.unwrap(), sample.at);
    let rows = sample.process_history.members(event.key);
    assert!(rows.iter().any(|row| row.key == key));
    let saved = event.trigger.top.iter().find(|row| row.key == key).unwrap();
    assert_eq!(saved.readings, sample.process_history.get(key).unwrap());
    assert_eq!(event.trigger.top.len(), 2);
    let bytes: u64 = rows
        .iter()
        .map(|row| row.readings.memory_bytes.unwrap())
        .sum();
    assert_eq!(event.trigger.value, bytes as f64 / 1_048_576.0);
}

#[test]
fn membership_changes_keep_timers_and_original_trigger_counts() {
    let mut detector = Detector::new(grouped());
    let start = Instant::now();
    for s in 0..=9 {
        // 所有进程自身都低于单进程阈值。CPU 从第 0 秒达标，内存从第 1 秒达标。
        let root = process(
            1,
            if s == 5 { 9.0 } else { 10.0 },
            if s == 0 { 1000 } else { 1096 },
        );
        let mut data = vec![root, child(2, 1, 20.0, 1500), child(3, 1, 20.0, 1500)];
        if s == 4 {
            data.push(child(4, 1, 25.0, 100));
        }
        let notice = detector.observe(&frame(start + Duration::from_secs(s), data));
        match s {
            3 | 9 => assert_eq!(notice.unwrap().first.metric, Metric::Cpu),
            4 => assert_eq!(notice.unwrap().first.metric, Metric::Memory),
            _ => assert!(notice.is_none()),
        }
    }
    let report = detector.take_report().unwrap();
    let [cpu, memory, previous] = report.events.as_slice() else {
        panic!("应有两条 CPU 和一条内存提醒");
    };
    assert!(
        report
            .events
            .iter()
            .all(|a| a.scope == Scope::Group && a.key.pid == 1)
    );
    assert_eq!((cpu.status, cpu.duration.as_secs()), (Status::Active, 3));
    assert_eq!(
        (
            previous.status,
            previous.trigger.value,
            previous.peak.value,
            previous.trigger.members
        ),
        (Status::Recovered, 50.0, 75.0, 3)
    );
    assert_eq!(
        (
            memory.trigger.value,
            memory.peak.value,
            memory.trigger.members,
            memory.duration.as_secs()
        ),
        (4196.0, 4196.0, 4, 8)
    );
    let leader = report.group_leaders[1].as_ref().unwrap();
    assert_eq!((leader.pid, leader.members, leader.value), (1, 3, 4096.0));
}

#[test]
fn partial_readings_interrupt_only_the_incomplete_metric() {
    let now = Instant::now();
    for missing in Metric::ALL {
        let mut detector = Detector::new(grouped());
        for s in 0..=8 {
            let mut member = child(4, 1, 1.0, 1);
            if s == 4 {
                match missing {
                    Metric::Cpu => member.cpu_percent = None,
                    Metric::Memory => member.memory_bytes = None,
                }
            }
            // 其余成员的读数仍然足够超标，缺测不能被当成完整采样。
            let data = vec![
                process(1, 20.0, 1500),
                child(2, 1, 20.0, 1500),
                child(3, 1, 20.0, 1500),
                member,
            ];
            detector.observe(&frame(now + Duration::from_secs(s), data));
        }
        let events = detector.take_report().unwrap().events;
        assert_eq!(events.len(), 3);
        let old = events
            .iter()
            .find(|a| a.status == Status::Interrupted)
            .unwrap();
        assert_eq!(old.metric, missing);
        assert_eq!(
            (events[0].metric, events[0].duration.as_secs()),
            (missing, 3)
        );
        let kept = events.iter().find(|a| a.metric != missing).unwrap();
        assert_eq!((kept.status, kept.duration.as_secs()), (Status::Active, 8));
    }
}

#[test]
fn reused_pid_starts_a_new_group_and_losing_the_last_child_ends_it() {
    let mut detector = Detector::new(grouped());
    let now = Instant::now();
    for s in 0..=8 {
        let mut root = process(1, 30.0, 20);
        let mut member = child(2, 1, 30.0, 30);
        if s >= 4 {
            root.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(100));
            member.key.started = root.key.started;
        }
        let data = if s == 8 {
            vec![root]
        } else {
            vec![root, member]
        };
        let notice = detector.observe(&frame(now + Duration::from_secs(s), data));
        assert_eq!(notice.is_some(), s == 3 || s == 7);
    }
    let report = detector.take_report().unwrap();
    assert_eq!(report.events.len(), 2);
    assert_eq!(report.events[0].status, Status::GroupEnded);
    assert_eq!(report.events[1].status, Status::Exited);
    assert_ne!(report.events[0].key, report.events[1].key);
    assert!(report.group_leaders[0].is_none());
}

#[test]
fn simultaneous_nested_groups_notify_once_per_innermost_branch_in_any_order() {
    let mut detector = Detector::new(grouped());
    let start = Instant::now();
    for s in 0..=5 {
        // 根组也超标，但两个子组分别达标，不能再按根重复提醒。
        let mut data = vec![
            process(1, 0.0, 10),
            child(2, 1, 25.0, 20),
            child(3, 2, 25.0, 30),
            child(4, 1, 20.0, 40),
            child(5, 4, 30.0, 50),
        ];
        if s % 2 == 1 {
            data.reverse();
        }
        let notice = detector.observe(&frame(start + Duration::from_secs(s), data));
        if s == 3 {
            assert_eq!(notice.unwrap().count, 2);
        } else {
            assert!(notice.is_none());
        }
    }
    let report = detector.take_report().unwrap();
    let leader = report.group_leaders[0].as_ref().unwrap();
    assert_eq!((leader.pid, leader.value, leader.covered), (1, 100.0, true));
    let mut ids: Vec<_> = report.events.iter().map(|a| a.key.pid).collect();
    ids.sort_unstable();
    assert_eq!(ids, [2, 4]);
}

#[test]
fn a_busy_sibling_does_not_inherit_the_previous_branch_time_through_an_ancestor() {
    let mut detector = Detector::new(grouped());
    let start = Instant::now();
    for s in 0..=8 {
        let (a, b) = if s < 4 { (30.0, 0.0) } else { (0.0, 30.0) };
        let data = vec![
            process(1, 0.0, 10),
            child(2, 1, a, 10),
            child(3, 2, a, 10),
            child(4, 1, b, 10),
            child(5, 4, b, 10),
        ];
        let notice = detector.observe(&frame(start + Duration::from_secs(s), data));
        let expected = match s {
            3 => Some(2),
            7 => Some(4),
            _ => None,
        };
        assert_eq!(notice.map(|n| n.first.key.pid), expected);
    }
    let events = detector.take_report().unwrap().events;
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].status, Status::Recovered);
    assert_eq!(events[0].duration.as_secs(), 4);
}

#[test]
fn active_parent_stays_the_only_alert_until_it_recovers_or_the_stream_breaks() {
    let mut rules = grouped();
    rules.desktop = false;
    let mut detector = Detector::new(rules);
    let start = Instant::now();
    for s in 0..=8 {
        let mut data = vec![process(1, 30.0, 10), child(2, 1, 20.0, 10)];
        if s >= 4 {
            data.push(child(3, 2, 35.0, 10));
        }
        assert!(
            detector
                .observe(&frame(start + Duration::from_secs(s), data))
                .is_none()
        );
    }
    detector.observe(&Err("漏采"));
    let report = detector.take_report().unwrap();
    assert_eq!(report.events.len(), 1);
    assert!(report.group_leaders.iter().all(Option::is_none));
    let event = &report.events[0];
    assert_eq!(
        (event.key.pid, event.trigger.members, event.peak.value),
        (1, 2, 85.0)
    );
    assert_eq!(event.status, Status::Interrupted);
    assert!(event.notification.get().is_none());
}

#[test]
fn shared_notice_keeps_both_scopes_and_changing_one_rule_preserves_the_other() {
    let mut rules = grouped();
    let mut detector = Detector::new(rules.clone());
    let start = Instant::now();
    let tick = |s| {
        frame(
            start + Duration::from_secs(s),
            vec![process(1, 60.0, 10), child(2, 1, 2.0, 10)],
        )
    };
    for s in 0..3 {
        assert!(detector.observe(&tick(s)).is_none());
    }
    let notice = detector.observe(&tick(3)).unwrap();
    assert_eq!(notice.count, 2);
    notice.complete(true);
    rules.group.cpu_percent = 70;
    detector.configure(rules);
    assert!(detector.observe(&tick(4)).is_none());
    let report = detector.take_report().unwrap();
    assert_eq!(report.events.len(), 2);
    assert_ne!(report.events[0].scope, report.events[1].scope);
    for a in &report.events {
        assert_eq!(a.notification.get(), Some(&NotificationResult::Submitted));
        match a.scope {
            Scope::Single => assert_eq!((a.status, a.duration.as_secs()), (Status::Active, 4)),
            Scope::Group => assert_eq!((a.status, a.limit), (Status::RuleChanged, 50.0)),
        }
    }
}
