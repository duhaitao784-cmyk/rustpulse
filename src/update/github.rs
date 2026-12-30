use super::{Package, Release};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{io::Read, time::Duration};
use ureq::{
    Agent, Body,
    http::{StatusCode, Uri},
    tls::{RootCerts, TlsConfig, TlsProvider},
};

pub const RELEASES: &str = "https://github.com/duhaitao784-cmyk/rustpulse/releases";
const MAX_EXE: usize = 64 * 1024 * 1024;
const NETWORK: &str = "无法连接 GitHub，请检查网络后重试";
const INVALID: &str = "GitHub 返回的版本信息不完整，请稍后重试";
const MISSING: &str = "新版便携文件尚未就绪，请稍后重试";
const INTEGRITY: &str = "文件大小或 SHA-256 校验失败，已丢弃下载";

#[derive(Deserialize)]
struct Manifest {
    tag: String,
    file: String,
    size: usize,
    sha256: String,
}

// 与 Windows 的三段式产品版本使用相同的数值范围。拒绝前导零、后缀和路径字符。
pub(super) fn version(tag: &str) -> Option<[u16; 3]> {
    let mut parts = tag.strip_prefix('v')?.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if part != n.to_string() {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn newer_tag<'a>(location: &'a str, current: &str) -> Result<Option<&'a str>, &'static str> {
    let tag = location
        .strip_prefix(RELEASES)
        .and_then(|s| s.strip_prefix("/tag/"))
        .ok_or(INVALID)?;
    let newer = version(tag).ok_or(INVALID)? > version(current).ok_or(INVALID)?;
    Ok(newer.then_some(tag))
}

fn parse(bytes: &[u8], tag: &str) -> Result<Release, &'static str> {
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    if manifest.tag != tag
        || manifest.file != "rustpulse.exe"
        || !(1..=MAX_EXE).contains(&manifest.size)
        || manifest.sha256.len() != 64
        || !manifest.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(INVALID);
    }
    Ok(Release {
        tag: manifest.tag,
        size: manifest.size,
        digest: manifest.sha256.to_ascii_lowercase(),
    })
}

fn client(seconds: u64) -> Agent {
    Agent::config_builder()
        .user_agent(concat!("RustPulse/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_global(Some(Duration::from_secs(seconds)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .new_agent()
}

fn http_error(status: StatusCode) -> &'static str {
    match status.as_u16() {
        403 | 429 => "GitHub 暂时限制访问，请稍后重试",
        404 => MISSING,
        _ => "GitHub 暂时无法提供更新，请稍后重试",
    }
}

pub(super) fn check() -> Result<Option<Release>, &'static str> {
    latest(concat!("v", env!("CARGO_PKG_VERSION")))
}

fn latest(current: &str) -> Result<Option<Release>, &'static str> {
    if !cfg!(target_arch = "x86_64") {
        return Err("目前仅提供 Windows x64 便携版更新");
    }
    // 先读正式版的标签。没有更新时只需一次 HEAD，无需匿名 API 配额或用户令牌。
    let agent = client(20);
    let response = agent
        .head(format!("{RELEASES}/latest"))
        .call()
        .map_err(|_| NETWORK)?;
    if !response.status().is_redirection() {
        return Err(http_error(response.status()));
    }
    let location = response
        .headers()
        .get("location")
        .and_then(|h| h.to_str().ok())
        .ok_or(INVALID)?;
    let Some(tag) = newer_tag(location, current)? else {
        return Ok(None);
    };
    let bytes = asset(&agent, tag, "rustpulse-update.json")?
        .with_config()
        .limit(16 * 1024)
        .read_to_vec()
        .map_err(|_| INVALID)?;
    parse(&bytes, tag).map(Some)
}

// Releases 通常用带时效签名的地址下发文件。只允许 GitHub 的 HTTPS 附件域名。
fn asset_redirect(location: &str) -> Option<Uri> {
    let uri: Uri = location.parse().ok()?;
    (uri.scheme_str() == Some("https")
        && matches!(
            uri.authority()?.as_str(),
            "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
        ))
    .then_some(uri)
}

fn asset(agent: &Agent, tag: &str, file: &str) -> Result<Body, &'static str> {
    let mut response = agent
        .get(format!("{RELEASES}/download/{tag}/{file}"))
        .call()
        .map_err(|_| NETWORK)?;
    if matches!(
        response.status(),
        StatusCode::FOUND | StatusCode::TEMPORARY_REDIRECT
    ) {
        let location = response
            .headers()
            .get("location")
            .and_then(|h| h.to_str().ok())
            .and_then(asset_redirect)
            .ok_or("下载地址异常，已停止更新")?;
        response = agent.get(location).call().map_err(|_| NETWORK)?;
    }
    if response.status() != StatusCode::OK {
        return Err(http_error(response.status()));
    }
    Ok(response.into_body())
}

pub(super) fn download(
    release: Release,
    progress: impl FnMut(usize) -> bool,
) -> Result<Package, &'static str> {
    let body = asset(&client(300), &release.tag, "rustpulse.exe")?;
    receive(release, body.into_reader(), progress)
}

fn receive(
    release: Release,
    mut input: impl Read,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Package, &'static str> {
    let mut bytes = Vec::with_capacity(release.size);
    let mut block = [0; 64 * 1024];
    let mut reported = 0;
    loop {
        let n = input
            .read(&mut block)
            .map_err(|_| "下载中断，请检查网络后重试")?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > release.size {
            return Err(INTEGRITY);
        }
        bytes.extend_from_slice(&block[..n]);
        if bytes.len() - reported >= release.size / 100 || bytes.len() == release.size {
            reported = bytes.len();
            if !progress(reported) {
                return Err("已取消下载");
            }
        }
    }
    if bytes.len() != release.size || super::hex(&Sha256::digest(&bytes)) != release.digest {
        return Err(INTEGRITY);
    }
    Ok(Package { release, bytes })
}

#[cfg(test)]
mod tests;
