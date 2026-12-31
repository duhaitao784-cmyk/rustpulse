use super::{Column, Usage};
use crate::model::process_group::Total;

impl<T: Copy + Default> Total<T> {
    pub(super) fn format(self, members: usize, format: fn(Option<T>) -> String) -> String {
        let mut text = format(self.value());
        if self.known > 0 && self.known < members {
            text.push('*');
        }
        text
    }
}

/// 比较同一列的完整读数。先对全部进程定标，避免筛选或折叠让同一读数看起来变大。
#[derive(Default)]
pub(super) struct Scale {
    cpu: f32,
    memory: u64,
}

impl Scale {
    pub fn new(rows: &[Usage]) -> Self {
        let mut scale = Self::default();
        for row in rows {
            if let Some(cpu) = Self::cpu(row) {
                scale.cpu = scale.cpu.max(cpu);
            }
            if let Some(memory) = Self::memory(row) {
                scale.memory = scale.memory.max(memory);
            }
        }
        scale
    }

    fn cpu(row: &Usage) -> Option<f32> {
        row.cpu
            .value()
            .filter(|x| row.cpu.known == row.members && x.is_finite() && *x > 0.0)
    }

    fn memory(row: &Usage) -> Option<u64> {
        row.memory
            .value()
            .filter(|x| row.memory.known == row.members && *x > 0)
    }

    pub fn fraction(&self, column: Column, row: &Usage) -> Option<f32> {
        match column {
            Column::Cpu if self.cpu > 0.0 => Some(Self::cpu(row)? / self.cpu),
            Column::Memory if self.memory > 0 => {
                Some(Self::memory(row)? as f32 / self.memory as f32)
            }
            _ => None,
        }
    }
}
