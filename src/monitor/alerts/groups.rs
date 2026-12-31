//! 沿用历史帧里的整组读数和子树范围，每项指标单独处理重叠的提醒。
use super::{HashMap, Metric, Sample, Scope, Streak, Target, Track};
use crate::model::alerts::Rules;
use std::time::Duration;

pub(super) fn targets<'a>(
    sample: &'a Sample,
    rules: &Rules,
    previous: &HashMap<Track, Streak>,
) -> impl Iterator<Item = Target<'a>> + use<'a> {
    let mut groups: Vec<_> = sample
        .process_history
        .groups()
        .filter(|g| g.key.pid != 0)
        .map(|g| {
            let usage = g.usage;
            // 不完整的合计可能使阈值判断失真。仅中断缺测指标，另一个指标仍可触发。
            let mut readings = usage.readings;
            if usage.known[0] != usage.members {
                readings.cpu_percent = None;
            }
            if usage.known[1] != usage.members {
                readings.memory_bytes = None;
            }
            if usage.known[2] != usage.members {
                readings.read_bytes_sec = None;
            }
            if usage.known[3] != usage.members {
                readings.write_bytes_sec = None;
            }
            (
                g.start,
                Target {
                    key: g.key,
                    name: g.name,
                    rule: rules.effective(g.name, Scope::Group),
                    members: usage.members,
                    readings,
                    covered: [false; 2],
                },
            )
        })
        .collect();
    groups.sort_unstable_by_key(|(start, _)| *start);
    for metric in Metric::ALL {
        let index = metric as usize;
        let above = |group: &Target<'_>| {
            metric
                .reading(group.readings)
                .zip(metric.limit(group.rule.limits))
                .is_some_and(|(v, limit)| v >= limit)
        };
        let prior = |group: &Target<'_>| {
            previous
                .get(&(group.key, Scope::Group, metric))
                .filter(|s| s.matches_name(group.name))
        };

        // 已提醒且仍超标的组优先，沿深度优先序标记其后代。
        let mut active_end = 0;
        for (start, group) in &mut groups {
            if !above(group) {
                continue;
            }
            if prior(group).is_some_and(|s| s.alert.is_some()) {
                active_end = active_end.max(*start + group.members);
            } else if *start < active_end {
                group.covered[index] = true;
            }
        }
        // 倒序时后代先于祖先。下一个满足持续时间的组若在当前子树内，
        // 只提醒更具体的后代。不同分支的范围不相交，各自触发。
        let mut next = usize::MAX;
        for (start, group) in groups.iter_mut().rev() {
            if !above(group) || group.covered[index] {
                continue;
            }
            let streak = prior(group);
            if next < *start + group.members && !streak.is_some_and(|s| s.alert.is_some()) {
                group.covered[index] = true;
            } else if streak.is_some_and(|s| {
                sample.at.duration_since(s.since)
                    >= Duration::from_secs(u64::from(group.rule.limits.seconds))
            }) {
                next = *start;
            }
        }
    }
    groups.into_iter().map(|(_, target)| target)
}
