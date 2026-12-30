use super::*;
use crate::model::{ProcessKey, ProcessState};

fn process(pid: u32, cpu_percent: Option<f32>, memory_bytes: Option<u64>) -> Process {
    Process {
        key: ProcessKey { pid, started: None },
        name: format!("程序{pid}.exe"),
        parent_pid: None,
        run_seconds: 1,
        cpu_ms: 100,
        state: ProcessState::Running,
        cpu_percent,
        memory_bytes,
        read_bytes_sec: None,
        write_bytes_sec: None,
    }
}

fn pids(list: &[RankedProcess]) -> Vec<u32> {
    list.iter().map(|p| p.key.pid).collect()
}

#[test]
fn rankings_preserve_exact_identity_across_pid_reuse_and_unverified_samples() {
    let mut data = [process(42, Some(50.0), Some(8192))];
    let unknown = Rankings::capture(&data);
    let start = std::time::SystemTime::UNIX_EPOCH;
    data[0].key.started = Some(start);
    let original = Rankings::capture(&data);
    data[0].key.started = Some(start + Duration::from_nanos(100));
    let reused = Rankings::capture(&data);
    for (cpu, memory, started) in [
        (unknown.cpu, unknown.memory, None),
        (original.cpu, original.memory, Some(start)),
        (reused.cpu, reused.memory, data[0].key.started),
    ] {
        let expected = ProcessKey { pid: 42, started };
        assert_eq!(cpu[0].key, expected);
        assert_eq!(memory[0].key, expected);
    }
}

#[test]
fn rankings_are_separate_deterministic_and_own_their_values() {
    let mut data: Vec<_> = (1..=12)
        .rev()
        .map(|n| process(n, Some(n as f32), Some((13 - n) as u64 * 1024)))
        .collect();
    let ranked = Rankings::capture(&data);
    assert_eq!(pids(&ranked.cpu), [12, 11, 10, 9, 8]);
    assert_eq!(pids(&ranked.memory), [1, 2, 3, 4, 5]);
    data[0].name = "replacement.exe".into();
    data[0].cpu_percent = None;
    data[0].memory_bytes = None;
    drop(data);
    assert_eq!(ranked.cpu[0].name.as_ref(), "程序12.exe");
    assert_eq!(ranked.cpu[0].cpu_percent, Some(12.0));
    assert_eq!(ranked.cpu[0].memory_bytes, Some(1024));
    assert_eq!(ranked.memory[0].cpu_percent, Some(1.0));
}

#[test]
fn partial_samples_keep_valid_zero_and_exclude_unknown_values_per_metric() {
    let data = [
        process(9, Some(f32::NAN), Some(1024)),
        process(1, None, None),
        process(2, Some(0.0), None),
        process(3, Some(f32::INFINITY), Some(2048)),
        process(4, Some(-1.0), None),
        process(5, Some(0.2), Some(3072)),
    ];
    let ranked = Rankings::capture(&data);
    assert_eq!(pids(&ranked.cpu), [5, 2]);
    assert_eq!(pids(&ranked.memory), [5, 3, 9]);
    assert_eq!(ranked.memory[1].cpu_percent, None);
    assert_eq!(ranked.cpu[1].memory_bytes, None);
    let warmup = Rankings::capture(&[process(1, None, Some(500))]);
    assert!(warmup.cpu.is_empty());
    assert_eq!(pids(&warmup.memory), [1]);
}

#[test]
fn ties_at_the_cutoff_do_not_depend_on_enumeration_order() {
    let mut data: Vec<_> = (1..=1000)
        .map(|n| process(n, Some(0.0), Some(100)))
        .collect();
    for _ in 0..3 {
        data.rotate_left(253);
        data.reverse();
        let ranked = Rankings::capture(&data);
        assert_eq!(pids(&ranked.cpu), [1, 2, 3, 4, 5]);
        assert_eq!(pids(&ranked.memory), [1, 2, 3, 4, 5]);
    }
}
