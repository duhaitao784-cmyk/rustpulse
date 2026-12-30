use crate::model::network::NetworkSnapshot;

#[cfg(windows)]
mod win;

pub(super) fn sample() -> NetworkSnapshot {
    let mut snapshot = NetworkSnapshot::empty();
    #[cfg(windows)]
    win::collect(&mut snapshot);
    #[cfg(not(windows))]
    snapshot.failures.push(("仅支持 Windows", 0));
    snapshot
}
