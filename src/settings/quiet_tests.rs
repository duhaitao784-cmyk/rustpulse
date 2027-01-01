use super::*;
use crate::model::alerts::{
    AppRule, Scope,
    quiet::{MAX_MINUTES, Snooze},
};
use chrono::{Duration, Utc};

fn change(mode: Mode) -> Change {
    Change {
        name: "Test.exe".into(),
        scope: Scope::Single,
        mode,
    }
}

#[test]
fn session_mutes_never_persist_and_timed_mutes_expire_on_schedule() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts.ini");
    let now = Utc::now();
    let end = now + Duration::hours(1);
    let mut rules = Rules::default();
    let mut session = change(Mode::Session);
    session.scope = Scope::Group;
    rules = session.apply(&rules, now).unwrap();
    save_quiet(dir.path(), &session).unwrap();
    assert!(!path.exists());
    save(dir.path(), &rules).unwrap();
    assert_eq!(load(dir.path()).unwrap(), Rules::default());
    assert!(!fs::read_to_string(&path).unwrap().contains("snoozes="));
    let timer = change(Mode::Until(end));
    rules = timer.apply(&rules, now).unwrap();
    save(dir.path(), &rules).unwrap();
    let loaded = load(dir.path()).unwrap();
    assert_eq!(loaded.snoozes.active(now).count(), 1);
    assert_eq!(
        loaded
            .snoozes
            .find("tESt.EXE", Scope::Single, now)
            .unwrap()
            .until,
        Some(end)
    );
    assert!(loaded.snoozes.find("Test.exe", Scope::Group, now).is_none());
    assert!(
        loaded
            .snoozes
            .find("Test.exe", Scope::Single, end)
            .is_none()
    );
    assert_eq!(rules.snoozes.active(end).count(), 1);
    save_quiet(dir.path(), &change(Mode::Resume)).unwrap();
    assert_eq!(load(dir.path()).unwrap(), Rules::default());
    save_quiet(dir.path(), &timer).unwrap();
    save_quiet(dir.path(), &change(Mode::Session)).unwrap();
    assert_eq!(load(dir.path()).unwrap(), Rules::default());
}

#[test]
fn quick_action_merges_only_the_addressed_rule_and_preserves_existing_limits() {
    let dir = tempfile::tempdir().unwrap();
    let mut rules = Rules::default();
    rules.single.cpu_percent = 38;
    let a = AppRule {
        name: "teSt.EXE".into(),
        scope: Scope::Single,
        enabled: true,
        muted: false,
        limits: Some(Limits {
            seconds: 31,
            ..rules.single
        }),
        cooldown_minutes: MAX_MINUTES,
    };
    let b = AppRule {
        scope: Scope::Group,
        limits: None,
        cooldown_minutes: 7,
        ..a.clone()
    };
    rules.apps = AppRules::new(vec![a.clone(), b.clone()]).unwrap().into();
    save(dir.path(), &rules).unwrap();
    save_quiet(dir.path(), &change(Mode::Always)).unwrap();
    let saved = load(dir.path()).unwrap();
    assert_eq!(saved.single, rules.single);
    assert_eq!(saved.apps.entries(), &[AppRule { muted: true, ..a }, b]);
    save_quiet(dir.path(), &change(Mode::Unmute)).unwrap();
    assert_eq!(load(dir.path()).unwrap(), rules);
    let mut disabled = rules.apps.entries().to_vec();
    disabled[0].enabled = false;
    rules.apps = AppRules::new(disabled).unwrap().into();
    save(dir.path(), &rules).unwrap();
    assert!(save_quiet(dir.path(), &change(Mode::Always)).is_err());
    assert_eq!(load(dir.path()).unwrap(), rules);
}

#[test]
fn missing_old_fields_default_to_off_and_malformed_new_values_never_overwrite_settings() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("alerts.ini");
    let prefix = "cpu_enabled=true\ncpu_percent=50\nmemory_enabled=true\nmemory_mib=2048\nseconds=15\ndesktop=true\n";
    let old = r#"{"name":"a.exe","scope":"group","enabled":true,"limits":null,"muted":true}"#;
    let legacy = format!("{prefix}applications=[{old}]\n");
    let rules = parse(&legacy).unwrap();
    assert_eq!(rules.apps.entries()[0].cooldown_minutes, 0);
    let malformed = |value: &str| {
        format!(
            "{prefix}applications=[{{\"cooldown_minutes\":{value},{}]\n",
            &old[1..]
        )
    };
    for invalid in ["-1", "1.5", "1441", "null", "true"] {
        assert!(parse(&malformed(invalid)).is_none());
    }
    let now = Utc::now();
    let item = Snooze {
        name: "Game.exe".into(),
        scope: Scope::Group,
        until: Some(now - Duration::seconds(5)),
    };
    let add = |items: Vec<Snooze>| {
        format!(
            "{legacy}snoozes={}\n",
            serde_json::to_string(&items).unwrap()
        )
    };
    assert_eq!(parse(&add(vec![item.clone()])).unwrap(), rules);
    assert!(
        parse(&add(vec![Snooze {
            until: None,
            ..item.clone()
        }]))
        .is_none()
    );
    assert!(
        parse(&add(vec![Snooze {
            name: "bad/path".into(),
            ..item.clone()
        }]))
        .is_none()
    );
    let input = add(vec![
        item.clone(),
        Snooze {
            name: "game.EXE".into(),
            ..item
        },
    ]);
    fs::write(&file, &input).unwrap();
    assert!(save_quiet(dir.path(), &change(Mode::Until(now + Duration::hours(1)))).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), input);
}

#[test]
fn ending_one_of_two_overlapping_mutes_preserves_the_other_and_the_custom_rule() {
    let dir = tempfile::tempdir().unwrap();
    let now = Utc::now();
    let until = now + Duration::hours(1);
    let mut rules = Rules::default();
    rules.apps = AppRules::new(vec![AppRule {
        name: "test.exe".into(),
        scope: Scope::Single,
        enabled: true,
        muted: true,
        limits: Some(Limits {
            seconds: 42,
            ..rules.single
        }),
        cooldown_minutes: 10,
    }])
    .unwrap()
    .into();
    let both = change(Mode::Until(until)).apply(&rules, now).unwrap();
    save(dir.path(), &both).unwrap();
    save_quiet(dir.path(), &change(Mode::Resume)).unwrap();
    assert_eq!(load(dir.path()).unwrap(), rules);
    save(dir.path(), &both).unwrap();
    save_quiet(dir.path(), &change(Mode::Unmute)).unwrap();
    let saved = load(dir.path()).unwrap();
    assert_eq!(saved.snoozes, both.snoozes);
    let mut expected = rules.apps.entries()[0].clone();
    expected.muted = false;
    assert_eq!(saved.apps.entries(), &[expected]);
}
