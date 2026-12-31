use super::*;
use crate::model::ProcessState;
use std::time::{Duration, SystemTime};

fn process(pid: u32, parent_pid: u32, start: u64) -> Process {
    Process {
        key: ProcessKey {
            pid,
            started: (start > 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(start)),
        },
        name: format!("p{pid}"),
        parent_pid: Some(parent_pid),
        run_seconds: 0,
        cpu_ms: 0,
        state: ProcessState::Running,
        cpu_percent: None,
        memory_bytes: None,
        read_bytes_sec: None,
        write_bytes_sec: None,
    }
}

fn tree(data: Vec<Process>) -> ProcessList {
    let mut list = ProcessList {
        tree_mode: true,
        ..Default::default()
    };
    list.update(data);
    list.sort_by(Column::Pid);
    list
}

fn rows(list: &ProcessList) -> Vec<(u32, usize)> {
    list.visible
        .iter()
        .map(|r| (list.data[r.index].key.pid, r.depth))
        .collect()
}

#[test]
fn comparison_bars_use_complete_readings_and_keep_their_scale_when_filtered() {
    let mut parent = process(1, 0, 1);
    parent.cpu_percent = Some(8.0);
    parent.memory_bytes = Some(32);
    let mut child = process(2, 1, 2);
    child.memory_bytes = Some(32);
    let mut other = process(3, 0, 3);
    other.cpu_percent = Some(2.0);
    other.memory_bytes = Some(16);
    let mut list = tree(vec![parent, child, other]);
    let fraction =
        |list: &ProcessList, column, i: usize| list.scale.fraction(column, &list.usage[i]);
    // 父进程组缺少子进程的 CPU 读数，内存却是完整的。
    assert_eq!(fraction(&list, Column::Cpu, 0), None);
    assert_eq!(fraction(&list, Column::Cpu, 1), None);
    assert_eq!(fraction(&list, Column::Cpu, 2), Some(1.0));
    assert_eq!(fraction(&list, Column::Memory, 0), Some(1.0));
    assert_eq!(fraction(&list, Column::Memory, 2), Some(0.25));
    list.data[1].cpu_percent = Some(0.0);
    list.fold_all(true);
    assert_eq!(fraction(&list, Column::Cpu, 0), Some(1.0));
    assert_eq!(fraction(&list, Column::Cpu, 1), None);
    list.query = "p3".into();
    list.search_changed();
    assert_eq!(list.visible.len(), 1);
    assert_eq!(fraction(&list, Column::Cpu, 2), Some(0.25));
    assert_eq!(fraction(&list, Column::Memory, 2), Some(0.25));
    list.grouped = false;
    list.rebuild();
    assert_eq!(fraction(&list, Column::Memory, 2), Some(0.5));
    list.update(Vec::new());
    assert!(list.usage.is_empty());
}

#[test]
fn subtree_totals_keep_independent_coverage_and_leave_the_snapshot_untouched() {
    let mut root = process(1, 0, 1);
    root.cpu_percent = Some(2.5);
    root.memory_bytes = Some(10);
    let mut child = process(2, 1, 2);
    child.memory_bytes = Some(20);
    child.read_bytes_sec = Some(0.0);
    let mut leaf = process(3, 2, 3);
    leaf.cpu_percent = Some(4.0);
    leaf.memory_bytes = Some(40);
    let mut list = tree(vec![root, child, leaf]);
    let total = list.usage[0];
    assert_eq!(total.members, 3);
    assert_eq!((total.cpu.known, total.cpu.value()), (2, Some(6.5)));
    assert_eq!((total.memory.known, total.memory.value()), (3, Some(70)));
    assert_eq!((total.read.known, total.read.value()), (1, Some(0.0)));
    assert_eq!((total.write.known, total.write.value()), (0, None));
    assert_eq!(list.usage[1].memory.value(), Some(60));
    assert_eq!(list.data[0].memory_bytes, Some(10));
    assert_eq!(list.data[1].cpu_percent, None);

    for (tree_mode, grouped) in [(true, false), (false, true)] {
        list.tree_mode = tree_mode;
        list.grouped = grouped;
        list.rebuild();
        assert_eq!(list.usage[0].members, 1);
        assert_eq!(list.usage[0].cpu.value(), Some(2.5));
        assert_eq!(list.usage[0].memory.value(), Some(10));
    }
}

#[test]
fn resource_sort_uses_group_values_at_each_level_and_keeps_unknown_groups_last() {
    for column in [Column::Cpu, Column::Memory, Column::Read, Column::Write] {
        let measured = |pid, parent, value: u32| {
            let mut p = process(pid, parent, 1);
            match column {
                Column::Cpu => p.cpu_percent = Some(value as f32),
                Column::Memory => p.memory_bytes = Some(u64::from(value)),
                Column::Read => p.read_bytes_sec = Some(value as f32),
                Column::Write => p.write_bytes_sec = Some(value as f32),
                _ => unreachable!(),
            }
            p
        };
        let mut list = tree(vec![
            measured(1, 0, 0),
            process(2, 1, 1),
            measured(3, 2, 6),
            measured(4, 1, 4),
            measured(5, 0, 8),
            process(6, 0, 1),
            process(7, 6, 1),
        ]);
        list.sort_by(column);
        assert_eq!(
            rows(&list),
            [(1, 0), (2, 1), (3, 2), (4, 1), (5, 0), (6, 0), (7, 1)]
        );
        list.sort_by(column);
        assert_eq!(
            rows(&list),
            [(5, 0), (1, 0), (4, 1), (2, 1), (3, 2), (6, 0), (7, 1)]
        );
        list.fold_all(true);
        assert_eq!(rows(&list), [(5, 0), (1, 0), (6, 0)]);
        list.grouped = false;
        list.rebuild();
        assert_eq!(rows(&list), [(1, 0), (5, 0), (6, 0)]);
    }
}

#[test]
fn parents_precede_descendants_and_only_siblings_swap_when_sorted() {
    let mut list = tree(vec![
        process(1, 5, 3),
        process(7, 0, 1),
        process(3, 6, 2),
        process(5, 6, 2),
        process(6, 0, 1),
    ]);
    assert_eq!(rows(&list), [(6, 0), (3, 1), (5, 1), (1, 2), (7, 0)]);
    assert_eq!(list.visible[0].children, 2);
    assert_eq!(list.visible[1].guides, 1);
    list.sort_by(Column::Pid);
    assert_eq!(rows(&list), [(7, 0), (6, 0), (5, 1), (1, 2), (3, 1)]);
    assert_eq!(list.visible[3].guides, 2);
    list.tree_mode = false;
    list.rebuild();
    assert_eq!(list.order(), (Column::Cpu, false));
    assert_eq!(rows(&list), [(1, 0), (3, 0), (5, 0), (6, 0), (7, 0)]);
}

#[test]
fn missing_late_self_and_cyclic_parents_do_not_lose_or_repeat_processes() {
    let mut data = vec![
        process(1, 9, 0),
        process(8, 9, 0),
        process(9, 8, 0),
        process(2, 999, 3),
        process(3, 3, 1),
        process(4, 5, 1),
        process(5, 0, 2),
        process(6, 4, 1),
    ];
    let expected = [
        (2, 0),
        (3, 0),
        (4, 0),
        (6, 1),
        (5, 0),
        (8, 0),
        (9, 1),
        (1, 2),
    ];
    let mut list = tree(data.clone());
    assert_eq!(rows(&list), expected);
    assert_eq!(list.usage[1].members, 3); // 8 → 9 → 1，环中的成员只算一次
    assert_eq!(list.usage[2].members, 2);
    data.reverse();
    list.update(data);
    assert_eq!(rows(&list), expected);
    list.query = "p1".into();
    list.search_changed();
    assert_eq!(rows(&list), [(8, 0), (9, 1), (1, 2)]);
}

#[test]
fn folds_follow_instances_across_refresh_and_new_children_not_reused_pids() {
    let root = process(1, 0, 1);
    let parent = process(2, 1, 2);
    let child = process(3, 2, 3);
    let mut list = tree(vec![root.clone(), parent.clone(), child.clone()]);
    list.toggle(parent.key);
    list.toggle(root.key);
    list.update(Vec::new());
    assert!(list.visible.is_empty());
    list.update(vec![
        child.clone(),
        parent.clone(),
        root.clone(),
        process(4, 2, 3),
    ]);
    assert_eq!(rows(&list), [(1, 0)]);
    list.toggle(root.key);
    assert_eq!(rows(&list), [(1, 0), (2, 1)]);
    list.update(vec![
        root,
        process(2, 1, 4),
        child.clone(),
        process(5, 2, 5),
    ]);
    assert_eq!(rows(&list), [(1, 0), (2, 1), (5, 2), (3, 0)]);
    assert_eq!(list.usage[0].members, 3);
    assert_eq!(list.usage[1].members, 2); // 复用 PID 2 后不再包含旧子进程 3
    list.update(vec![child, process(5, 2, 5)]);
    assert_eq!(rows(&list), [(3, 0), (5, 0)]);
}

#[test]
fn filter_counts_matches_once_and_keeps_separate_disclosure_state() {
    let mut list = tree(vec![
        process(4, 0, 1),
        process(5, 4, 2),
        process(13, 5, 3),
        process(14, 5, 3),
        process(6, 4, 2),
    ]);
    list.fold_all(true);
    list.query = " P1 ".into();
    list.search_changed();
    assert_eq!(list.matched, 2);
    assert_eq!(rows(&list), [(4, 0), (5, 1), (13, 2), (14, 2)]);
    assert!(list.visible[0].context && !list.visible[2].context);
    list.toggle(list.data[1].key);
    list.rebuild();
    assert_eq!(rows(&list), [(4, 0), (5, 1)]);
    list.query = "14".into();
    list.search_changed();
    assert_eq!(rows(&list), [(4, 0), (5, 1), (14, 2)]);
    list.query.clear();
    list.search_changed();
    assert_eq!(rows(&list), [(4, 0)]);
    list.toggle(list.data[0].key);
    assert_eq!(rows(&list), [(4, 0), (5, 1), (6, 1)]);
}

#[test]
fn deep_process_chains_do_not_depend_on_the_call_stack_or_guide_width() {
    let mut list = tree((1..=10_000).rev().map(|i| process(i, i - 1, 1)).collect());
    assert_eq!(list.visible.last().unwrap().depth, 9_999);
    list.query = "10000".into();
    list.search_changed();
    assert_eq!(list.matched, 1);
    assert_eq!(list.visible.len(), 10_000);
    list.fold_all(true);
    assert_eq!(rows(&list), [(1, 0)]);
    assert_eq!(list.usage[list.visible[0].index].members, 10_000);
}
