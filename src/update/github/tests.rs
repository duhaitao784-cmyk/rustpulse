use super::*;
use serde_json::json;

fn payload() -> serde_json::Value {
    json!({
        "tag": "v0.17.0", "file": "rustpulse.exe", "size": 4,
        "sha256": crate::update::hex(&Sha256::digest(b"data"))
    })
}

fn available() -> Release {
    parse(&serde_json::to_vec(&payload()).unwrap(), "v0.17.0").unwrap()
}

#[test]
fn compare_numeric_stable_versions_and_never_downgrade() {
    let location = format!("{RELEASES}/tag/v0.17.0");
    for current in ["v0.1.9", "v0.9.101", "v0.16.100"] {
        assert_eq!(newer_tag(&location, current).unwrap(), Some("v0.17.0"));
    }
    for current in ["v0.17.0", "v0.17.1", "v0.18.0", "v1.0.0"] {
        assert!(newer_tag(&location, current).unwrap().is_none());
    }
    for bad in [
        "",
        "main",
        "0.1.0",
        "v1",
        "v1.3",
        "v1.3.0.0",
        "v1.0.0-rc1",
        "v1.00.0",
        "v1.0.+1",
        "v65536.1.0",
        "v1.2.3/file",
    ] {
        assert!(version(bad).is_none(), "{bad}");
    }
}

#[test]
fn reject_other_repositories_or_malformed_manifests() {
    for location in [
        "https://example.org/releases/tag/v0.17.0",
        "https://github.com/other/rustpulse/releases/tag/v0.17.0",
        &format!("{RELEASES}/tag/v0.17.0-rc1"),
        &format!("{RELEASES}/tag/v0.17.0/other"),
    ] {
        assert!(newer_tag(location, "v0.16.1").is_err());
    }
    for (field, value) in [
        ("tag", json!("v0.17.1")),
        ("size", json!(0)),
        ("size", json!(MAX_EXE + 1)),
        ("file", json!("setup.exe")),
        ("sha256", json!(null)),
        ("sha256", json!("abcd")),
        ("sha256", json!("g".repeat(64))),
    ] {
        let mut data = payload();
        data[field] = value;
        assert!(parse(&serde_json::to_vec(&data).unwrap(), "v0.17.0").is_err());
    }
    assert!(parse(b"not-json", "v0.17.0").is_err());
}

#[test]
fn allow_only_https_github_asset_redirects() {
    assert!(asset_redirect("https://release-assets.githubusercontent.com/file?sig=test").is_some());
    for url in [
        "http://release-assets.githubusercontent.com/a",
        "https://example.org",
        "https://release-assets.githubusercontent.com.example.org/a",
        "https://release-assets.githubusercontent.com@example.org/a",
        "https://example.org@objects.githubusercontent.com/test",
        "https://objects.githubusercontent.com:80/a",
        "/file",
    ] {
        assert!(asset_redirect(url).is_none(), "{url}");
    }
}

#[test]
fn download_checks_exact_size_checksum_interruptions_and_cancellation() {
    let mut last = 0;
    let package = receive(available(), &b"data"[..], |n| {
        last = n;
        true
    })
    .unwrap();
    assert_eq!(package.bytes, b"data");
    assert_eq!(last, 4);
    for bad in [b"dat".as_slice(), b"Data", b"data!"] {
        assert_eq!(receive(available(), bad, |_| true).err(), Some(INTEGRITY));
    }
    assert_eq!(
        receive(available(), &b"data"[..], |_| false).err(),
        Some("已取消下载")
    );
    let broken = std::io::repeat(0).take(5);
    assert!(receive(available(), broken, |_| true).is_err());
}

#[test]
#[ignore = "在线验证 GitHub 最新正式版的元数据和实际附件，仅读取，不安装"]
fn live_github_release() {
    let release = latest("v0.0.0").unwrap().unwrap();
    let size = release.size;
    let mut last = 0;
    let package = download(release, |n| {
        assert!(n >= last && n <= size);
        last = n;
        true
    })
    .unwrap();
    assert_eq!(last, size);
    assert!(package.bytes.starts_with(b"MZ"));
    println!(
        "{} · {} bytes · SHA-256 {}",
        package.release.tag, last, package.release.digest
    );
}
