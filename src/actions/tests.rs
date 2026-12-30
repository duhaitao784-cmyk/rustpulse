use super::*;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    time::Duration,
};

pub(crate) fn actual_key(pid: u32) -> ProcessKey {
    let time = win::started(pid).unwrap();
    let seconds = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let key = process_key(pid, seconds);
    assert_eq!(key.started, Some(time));
    key
}

#[test]
fn protects_self_system_and_unverified_processes() {
    let me = actual_key(std::process::id());
    let access = inspect(me);
    assert_eq!(
        access.path.unwrap().canonicalize().unwrap(),
        std::env::current_exe().unwrap().canonicalize().unwrap()
    );
    assert_eq!(access.terminate, Err(ActionError::SelfProcess));
    assert_eq!(
        execute(Action::Terminate, me),
        Err(ActionError::SelfProcess)
    );
    for pid in [0, 4] {
        let system = ProcessKey { pid, started: None };
        assert_eq!(
            execute(Action::Terminate, system),
            Err(ActionError::Protected)
        );
    }
    let unknown = ProcessKey {
        pid: 12345,
        started: None,
    };
    assert_eq!(
        execute(Action::Terminate, unknown),
        Err(ActionError::Unverified)
    );
    assert_eq!(
        execute(Action::Reveal, unknown),
        Err(ActionError::Unverified)
    );
}

// 被父测试单独启动时只等管道关闭。父测试意外退出时子进程也会自行退出。
#[test]
fn child_fixture() {
    if std::env::var_os("RUSTPULSE_TEST_PIPE").is_some() {
        let _ = std::io::stdin().read(&mut [0]);
    }
}

pub(crate) fn controlled_child() -> (Child, ProcessKey) {
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "actions::tests::child_fixture"])
        .env("RUSTPULSE_TEST_PIPE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let key = actual_key(child.id());
    (child, key)
}

#[test]
fn rejects_stale_identity_then_ends_only_our_child() {
    let (mut child, key) = controlled_child();
    let access = inspect(key);
    assert_eq!(
        access.path.unwrap().canonicalize().unwrap(),
        std::env::current_exe().unwrap().canonicalize().unwrap()
    );
    assert!(access.terminate.is_ok());
    let stale = ProcessKey {
        started: Some(key.started.unwrap() - Duration::from_nanos(100)),
        ..key
    };
    assert_eq!(execute(Action::Terminate, stale), Err(ActionError::Changed));
    assert_eq!(execute(Action::Reveal, stale), Err(ActionError::Changed));
    assert!(child.try_wait().unwrap().is_none());
    execute(Action::Terminate, key).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
    assert_eq!(inspect(key).path, Err(ActionError::Gone));
}
