//! 归档与实时提醒分开，历史数据不参与计时、编号、通知或未读统计。
use super::{Alert, Status};
use chrono::NaiveDate;
use std::{cmp::Reverse, collections::VecDeque, sync::Arc};

pub const MAX_ARCHIVED: usize = 5_000;
pub const RETENTION_DAYS: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveAction {
    Enable,
    Clear,
    Disable,
}

#[derive(Clone, Debug, Default)]
pub struct Archive {
    pub saving: bool,
    pub busy: bool,
    pub error: Option<&'static str>,
    /// 只在记录结束、换日清理或用户操作时更新。打开列表时再合入仍在变化的事件。
    pub finished: Arc<VecDeque<Arc<Alert>>>,
    /// 用户清空时仍在运行的事件不应被随后一次写入重新带回。
    pub cleared_through: u64,
}

impl Archive {
    pub fn insert(&mut self, event: Arc<Alert>) {
        if !self.saving || event.id <= self.cleared_through {
            return;
        }
        let entries = Arc::make_mut(&mut self.finished);
        let order = |e: &Alert| (e.trigger.wall_at, e.id);
        let i = entries.partition_point(|other| order(other) > order(&event));
        if i < MAX_ARCHIVED {
            entries.insert(i, event);
            entries.truncate(MAX_ARCHIVED);
        }
    }

    pub fn retained(event: &Alert, today: NaiveDate) -> bool {
        today
            .signed_duration_since(event.trigger.wall_at.date_naive())
            .num_days()
            < RETENTION_DAYS
    }

    /// 文件和界面按同一份触发时间顺序截断。关闭保存时只展示本次实时列表。
    pub fn rows<'a>(
        &self,
        current: impl Iterator<Item = &'a Alert>,
        today: NaiveDate,
    ) -> Vec<Arc<Alert>> {
        let mut rows: Vec<_> = current
            .filter(|e| !self.saving || (e.status == Status::Active && e.id > self.cleared_through))
            .map(|e| Arc::new(e.clone()))
            .chain(self.finished.iter().cloned())
            .filter(|e| Self::retained(e, today))
            .collect();
        rows.sort_by_key(|e| Reverse((e.trigger.wall_at, e.id)));
        rows.truncate(MAX_ARCHIVED);
        rows
    }
}
