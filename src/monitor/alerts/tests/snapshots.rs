use super::*;
use chrono::{DateTime, FixedOffset};

fn midnight() -> DateTime<FixedOffset> {
    "2027-01-01T00:00:00+08:00".parse().unwrap()
}

fn tick(start: Instant, s: u64, processes: Vec<Process>) -> Reading {
    let mut data = frame(start + Duration::from_secs(s), processes).unwrap();
    data.wall_at = midnight() - Duration::from_secs(2) + Duration::from_secs(s);
    data.sample.local_time = data.wall_at.format("%T").to_string();
    Ok(data)
}

#[test]
fn first_peak_can_precede_notification_and_a_higher_peak_replaces_only_that_snapshot() {
    let mut d = Detector::new(short());
    let base = Instant::now();
    for (s, cpu) in [50., 75., 75., 60.].into_iter().enumerate() {
        d.observe(&tick(base, s as u64, vec![process(1, cpu, 100 + s as u64)]));
    }
    let initial = d.take_report().unwrap().events.remove(0);
    assert_eq!(initial.start, midnight() - Duration::from_secs(2));
    assert_eq!(initial.seconds, 3);
    assert_eq!(initial.trigger.time(), "00:00:01");
    assert_eq!(initial.trigger.value, 60.);
    assert_eq!(initial.trigger.readings.memory_bytes, Some(103 << 20));
    assert_eq!(initial.peak.time(), "23:59:59");
    assert_eq!(initial.peak.at.unwrap(), base + Duration::from_secs(1));
    assert_eq!(initial.peak.value, 75.);
    assert!(initial.peak.top.is_empty());
    assert_eq!(initial.peak.members, 1);
    for (s, cpu) in [(4, 99.), (5, 99.), (6, 0.)] {
        assert!(
            d.observe(&tick(base, s, vec![process(1, cpu, 100 + s)]))
                .is_none()
        );
    }
    let end = d.take_report().unwrap().events.remove(0);
    assert!(Arc::ptr_eq(&end.trigger, &initial.trigger));
    assert_eq!(initial.peak.value, 75.);
    assert_eq!(end.peak.value, 99.);
    assert_eq!(end.peak.time(), "00:00:02");
    assert_eq!(end.peak.readings.memory_bytes, Some(104 << 20));
    assert_eq!(end.status, Status::Recovered);
    assert_eq!(end.last_high, midnight() + Duration::from_secs(3));
    assert_eq!(end.duration, Duration::from_secs(5));
}

#[test]
fn identical_trigger_and_peak_share_storage_and_rule_change_preserves_the_original_rule() {
    let base = Instant::now();
    let mut d = Detector::new(short());
    for s in 0..=3 {
        d.observe(&tick(base, s, vec![process(2, 0., 2048 + s)]));
    }
    let mut changed = short();
    changed.single.seconds = 90;
    changed.single.memory_mib = 4096;
    d.configure(changed);
    let event = d.take_report().unwrap().events.remove(0);
    assert_eq!(event.status, Status::RuleChanged);
    assert_eq!((event.seconds, event.limit), (3, 2048.));
    assert!(Arc::ptr_eq(&event.trigger, &event.peak));
    assert_eq!(event.last_high, event.trigger.wall_at);
}

fn group_rules() -> Rules {
    let mut rules = Rules::default();
    rules.single.cpu_enabled = false;
    rules.single.memory_enabled = false;
    rules.group.cpu_enabled = true;
    rules.group.memory_enabled = true;
    rules.group.seconds = 3;
    rules
}

fn tree(s: u64) -> Vec<Process> {
    let mut data = vec![process(1, 10., 1000)];
    for pid in 2..=8 {
        let mut p = process(pid, 5. + pid as f32, 780 - 40 * u64::from(pid));
        p.parent_pid = Some(1);
        if pid == 2 {
            p.key.started = None;
        }
        if pid == 3 {
            p.memory_bytes = Some(700 << 20);
        }
        if s == 1 && pid == 4 {
            p.memory_bytes = Some(2000 << 20);
            p.name = "before.exe".into();
        }
        if s >= 4 && pid == 4 {
            p.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(100));
            p.name = "replacement.exe".into();
            p.cpu_percent = Some(35.);
        }
        data.push(p);
    }
    if s >= 4 {
        data.remove(1);
    }
    data.reverse();
    data
}

#[test]
fn rankings_follow_the_original_metric_members_and_instance_after_expiry_and_pid_reuse() {
    let mut d = Detector::new(group_rules());
    let now = Instant::now();
    for s in 0..=4 {
        d.observe(&tick(now, s, tree(s)));
    }
    d.observe(&tick(now, 5, vec![process(1, 0., 10)]));
    d.observe(&tick(now, 900, Vec::new()));
    let report = d.take_report().unwrap();
    assert_eq!(report.events.len(), 2);
    let get = |metric| report.events.iter().find(|a| a.metric == metric).unwrap();
    let memory = get(Metric::Memory);
    let cpu = get(Metric::Cpu);
    let order =
        |snapshot: &AlertSnapshot| snapshot.top.iter().map(|m| m.key.pid).collect::<Vec<_>>();
    assert_eq!(memory.status, Status::GroupEnded);
    assert_eq!(memory.trigger.members, 8);
    assert_eq!(order(&memory.trigger), [1, 2, 3, 4, 5]);
    assert_eq!(memory.trigger.top[1].key.started, None);
    assert_eq!(memory.peak.members, 8);
    assert_eq!(order(&memory.peak), [4, 1, 2, 3, 5]);
    assert_eq!(&*memory.peak.top[0].name, "before.exe");
    assert_eq!(memory.peak.at.unwrap(), now + Duration::from_secs(1));
    assert_eq!(memory.peak.top[0].readings.memory_bytes, Some(2000 << 20));
    assert_eq!(order(&cpu.trigger), [8, 7, 6, 1, 5]);
    assert_eq!(cpu.peak.members, 7);
    assert_eq!(cpu.peak.at.unwrap(), now + Duration::from_secs(4));
    assert_eq!(order(&cpu.peak), [4, 8, 7, 6, 1]);
    assert_eq!(&*cpu.peak.top[0].name, "replacement.exe");
    assert_ne!(cpu.peak.top[0].key, memory.peak.top[0].key);
}

#[test]
fn long_running_alert_keeps_its_trigger_and_tracks_new_highs_beyond_the_history_window() {
    let mut d = Detector::new(group_rules());
    let start = Instant::now();
    let mut trigger = None;
    for s in 0..=1250 {
        let mut child = process(2, 36., 800);
        child.parent_pid = Some(1);
        let root = process(1, if s == 1249 { 45. } else { 20. }, 100);
        let notice = d.observe(&tick(start, s, vec![child, root]));
        if s == 3 {
            trigger = Some(notice.unwrap().first.trigger);
        } else {
            assert!(notice.is_none());
        }
    }
    let report = d.take_report().unwrap();
    assert_eq!(report.events.len(), 1);
    let e = &report.events[0];
    assert!(Arc::ptr_eq(trigger.as_ref().unwrap(), &e.trigger));
    assert_eq!(e.duration.as_secs(), 1250);
    assert_eq!((e.trigger.value, e.peak.value), (56., 81.));
    assert_eq!(e.trigger.top[0].key.pid, 2);
    assert_eq!(e.peak.top[0].key.pid, 1);
    assert_eq!(e.peak.at.unwrap(), start + Duration::from_secs(1249));
}

#[test]
fn incomplete_secondary_totals_are_unknown_and_interruption_does_not_move_the_end_time() {
    let mut d = Detector::new(group_rules());
    let start = Instant::now();
    for s in 0..=3 {
        let mut data = tree(s);
        data[0].cpu_percent = None;
        data[1].write_bytes_sec = Some(5.);
        d.observe(&tick(start, s, data));
    }
    d.observe(&Err("采样失败"));
    let report = d.take_report().unwrap();
    assert_eq!(report.events.len(), 1);
    let e = &report.events[0];
    assert_eq!(e.status, Status::Interrupted);
    assert_eq!(e.last_high, e.trigger.wall_at);
    assert_eq!(e.trigger.readings.cpu_percent, None);
    assert_eq!(e.peak.readings.write_bytes_sec, None);
    assert_eq!(e.trigger.top.len(), 5);
}
