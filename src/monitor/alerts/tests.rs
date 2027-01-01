use super::*;
use crate::model::{
    Metrics, Process, ProcessState, Sample, alerts::NotificationResult, network::NetworkSnapshot,
};
use std::time::SystemTime;

mod applications;
mod group;
mod quiet;
mod snapshots;

pub(super) fn process(id: u32, cpu: f32, mib: u64) -> Process {
    Process {
        key: ProcessKey {
            pid: id,
            started: Some(SystemTime::UNIX_EPOCH),
        },
        name: format!("worker-{id}.exe"),
        parent_pid: None,
        run_seconds: 10,
        cpu_ms: 0,
        state: ProcessState::Running,
        cpu_percent: Some(cpu),
        memory_bytes: Some(mib << 20),
        read_bytes_sec: None,
        write_bytes_sec: None,
    }
}

pub(super) fn frame(at: Instant, processes: Vec<Process>) -> Reading {
    Ok(Snapshot {
        wall_at: chrono::Local::now().fixed_offset(),
        sample: Sample {
            at,
            local_time: "12:34:56".to_owned(),
            metrics: Metrics::default(),
            rankings: Default::default(),
            process_history: crate::model::process_history::Frame::capture(&processes),
        },
        processes,
        network: NetworkSnapshot::empty(),
    })
}

pub(super) fn short() -> Rules {
    let mut rules = Rules::default();
    rules.single.seconds = 3;
    rules
}

#[test]
fn exact_boundary_is_based_on_elapsed_time_not_frame_count_and_spikes_rearm() {
    let mut d = Detector::new(short());
    let start = Instant::now();
    let mut tick = |millis: u64, value| {
        d.observe(&frame(
            start + Duration::from_millis(millis),
            vec![process(12, value, 1)],
        ))
    };
    for (t, v) in [
        (0, 100.0),
        (1000, 80.0),
        (2000, 49.99),
        (2400, 55.0),
        (3000, 59.0),
        (3300, 88.0),
        (4120, 50.0),
        (5399, 50.0),
    ] {
        assert!(tick(t, v).is_none());
    }
    let first = tick(5400, 50.0).unwrap().first;
    assert_eq!(
        (first.metric, first.duration.as_secs(), first.peak.value),
        (Metric::Cpu, 3, 88.0)
    );
    assert_eq!(
        first.trigger.at.unwrap(),
        start + Duration::from_millis(5400)
    );
    for i in 6..20 {
        assert!(tick(i * 1000, 97.0).is_none());
    }
    assert!(tick(20000, 47.0).is_none());
    for i in 21..24 {
        assert!(tick(i * 1000, 51.0).is_none());
    }
    assert_eq!(tick(24000, 55.0).unwrap().first.id, 2);
    let report = d.take_report().unwrap();
    assert_eq!(report.events.len(), 2);
    assert_eq!(report.events[0].status, Status::Active);
    let ended = &report.events[1];
    assert_eq!(
        (ended.status, ended.trigger.value, ended.peak.value),
        (Status::Recovered, 50.0, 97.0)
    );
    assert!(d.take_report().is_none());
}

#[test]
fn cpu_and_memory_track_independently_for_all_processes_and_merge_desktop_notices() {
    let mut d = Detector::new(short());
    let now = Instant::now();
    for i in 0..=4 {
        let mut processes: Vec<_> = (1..=8).map(|pid| process(pid, 0.0, 2048)).collect();
        processes[7].cpu_percent = Some(if i == 0 { 0.0 } else { 55.0 });
        processes[1].memory_bytes = Some(if i == 4 { 900 } else { 2048 << 20 });
        processes.reverse();
        let notice = d.observe(&frame(now + Duration::from_secs(i), processes));
        match i {
            3 => {
                let batch = notice.unwrap();
                assert_eq!(batch.count, 8);
                batch.complete(true);
            }
            4 => {
                let next = notice.unwrap();
                assert_eq!(next.first.metric, Metric::Cpu);
                next.complete(false);
            }
            _ => assert!(notice.is_none()),
        }
    }
    let report = d.take_report().unwrap();
    assert_eq!(report.events.len(), 9);
    for event in &report.events {
        let expected = if event.metric == Metric::Cpu {
            NotificationResult::Failed
        } else {
            NotificationResult::Submitted
        };
        assert_eq!(event.notification.get(), Some(&expected));
    }
    let recovered: Vec<_> = report
        .events
        .iter()
        .filter(|e| e.status == Status::Recovered)
        .map(|e| e.key.pid)
        .collect();
    assert_eq!(recovered, [2]);
    assert_eq!(report.leaders[0].as_ref().unwrap().pid, 8);
    assert_eq!(report.leaders[1].as_ref().unwrap().pid, 1);
}

#[test]
fn pid_reuse_disappearance_missing_data_and_sampling_gaps_break_continuity() {
    let now = Instant::now();
    for reason in 0..=7 {
        let mut d = Detector::new(short());
        let mut high = process(56, 90.0, 4096);
        for second in 0..=3 {
            d.observe(&frame(
                now + Duration::from_secs(second),
                vec![high.clone()],
            ));
        }
        let at = now + Duration::from_secs(4);
        let changed = match reason {
            0 => frame(at, vec![]),
            1 => {
                high.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1));
                frame(at, vec![high])
            }
            2 => {
                high.cpu_percent = None;
                high.memory_bytes = None;
                frame(at, vec![high])
            }
            3 => {
                high.key.started = None;
                frame(at, vec![high])
            }
            4 => Err("漏采"),
            5 => frame(at + Duration::from_secs(1), vec![high]),
            6 => {
                high.cpu_percent = Some(f32::NAN);
                high.memory_bytes = Some(0);
                frame(at, vec![high])
            }
            _ => frame(now, vec![high]),
        };
        assert!(d.observe(&changed).is_none());
        let expected = if reason < 2 {
            Status::Exited
        } else {
            Status::Interrupted
        };
        let report = d.take_report().unwrap();
        assert_eq!(report.events.len(), 2);
        assert!(report.events.iter().all(|e| e.status == expected));
        assert!(
            d.observe(&frame(
                at + Duration::from_millis(1500),
                vec![process(56, 90.0, 4096)]
            ))
            .is_none()
        );
    }
}

#[test]
fn rules_are_independent_and_silencing_desktop_preserves_in_app_alerts() {
    let now = Instant::now();
    let mut d = Detector::new(short());
    let tick = |i| frame(now + Duration::from_secs(i), vec![process(12, 80.0, 3500)]);
    d.observe(&tick(0));
    d.observe(&tick(1));
    let mut quiet = short();
    quiet.single.cpu_enabled = false;
    quiet.desktop = false;
    d.configure(quiet);
    for i in 2..=5 {
        assert!(d.observe(&tick(i)).is_none());
    }
    let report = d.take_report().unwrap();
    assert_eq!(report.last_id, 1);
    assert_eq!(report.events[0].metric, Metric::Memory);
    assert!(report.events[0].notification.get().is_none());
    assert_eq!(report.events[0].duration.as_secs(), 5);
    d.configure(short());
    assert!(d.observe(&tick(6)).is_none());
    let mut higher = short();
    higher.single.memory_mib = 4096;
    d.configure(higher);
    let leaders = d.take_report().unwrap().leaders;
    assert!(leaders[0].is_some());
    assert!(leaders[1].is_none());
    for i in 7..9 {
        assert!(d.observe(&tick(i)).is_none());
    }
    assert_eq!(d.observe(&tick(9)).unwrap().first.metric, Metric::Cpu);
    let report = d.take_report().unwrap();
    assert_eq!(report.events[1].status, Status::RuleChanged);
    assert_eq!(report.events[1].limit, 2048.0);
}

#[test]
fn bounded_history_never_truncates_ongoing_events_or_retains_dead_tracks() {
    let now = Instant::now();
    let mut d = Detector::new(short());
    for t in 0..=4 {
        let processes = (1..=150)
            .filter(|&pid| t < 4 || pid == 1)
            .map(|pid| process(pid, 2.0, 3500))
            .collect();
        d.observe(&frame(now + Duration::from_secs(t), processes));
        if t == 3 {
            assert_eq!(d.take_report().unwrap().events.len(), 150);
        }
    }
    assert_eq!(d.streaks.len(), 1);
    let events = d.take_report().unwrap().events;
    assert_eq!(events.len(), MAX_FINISHED + 1);
    assert!(
        events
            .iter()
            .any(|e| e.status == Status::Active && e.key.pid == 1)
    );
    assert!(events.windows(2).all(|pair| pair[0].id > pair[1].id));
}

#[test]
fn recovering_does_not_change_the_trigger_order_or_timestamp() {
    let now = Instant::now();
    let mut detector = Detector::new(short());
    for second in 0..=5 {
        let cpu = if (1..=4).contains(&second) { 90.0 } else { 0.0 };
        detector.observe(&frame(
            now + Duration::from_secs(second),
            vec![process(4, cpu, 4096)],
        ));
        if second >= 4 {
            let report = detector.take_report().unwrap();
            let first = &report.events[0];
            assert_eq!((first.id, first.metric), (2, Metric::Cpu));
            assert_eq!(first.trigger.at.unwrap(), now + Duration::from_secs(4));
            assert_eq!(
                first.status,
                if second == 4 {
                    Status::Active
                } else {
                    Status::Recovered
                }
            );
            assert_eq!(report.events[1].status, Status::Active);
        }
    }
}
