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
