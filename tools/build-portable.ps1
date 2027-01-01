#requires -Version 7.3
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string] $Tag
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location -LiteralPath "$PSScriptRoot/.."

$manifest = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
$package = $manifest.packages | Where-Object name -eq 'rustpulse'
if ($Tag -cne "v$($package.version)") {
    throw "标签 $Tag 与 Cargo.toml 版本 $($package.version) 不一致"
}

# 只取顶部版本，避免将旧版本的内容一起发布。
$log = Get-Content -LiteralPath CHANGELOG.md -Raw -Encoding utf8
$entry = ($log -split '(?m)^## ', 3)[1]
$heading, $changes = $entry -split '\r?\n', 2
if ($heading -cnotmatch "^$([regex]::Escape($Tag)) - [0-9]{4}-[0-9]{2}-[0-9]{2}$" -or
    !$changes -or $changes -notmatch '(?m)^- \S') {
    throw "CHANGELOG.md 顶部缺少 $Tag 的更新记录"
}

$target = 'x86_64-pc-windows-msvc'
cargo build --locked --release --target $target
cargo test --locked --release --target $target -- settings:: model::alerts::statistics:: monitor::alerts::tests::quiet:: monitor::alerts::archive::tests:: monitor::daily::tests::optional_summary monitor::daily::tests::blocked_data_directory update::

$bin = Get-Item -LiteralPath "target/$target/release/rustpulse.exe"
if ($bin.VersionInfo.ProductVersion -cne $package.version) {
    throw "EXE 的产品版本与 $Tag 不一致"
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
if (!$dumpbin) { throw '找不到 MSVC dumpbin.exe' }
$imports = & $dumpbin /nologo /dependents $bin.FullName
if (!($imports -match '^\s*kernel32\.dll\s*$')) { throw '无法确认 EXE 的 DLL 依赖' }
$crt = $imports -match '^\s*(vcruntime|msvcp|msvcr|concrt|ucrtbase|api-ms-win-crt-)\S*\.dll\s*$'
if ($crt) { throw "EXE 仍依赖动态运行库 $crt" }

Set-Content -LiteralPath (Join-Path $bin.DirectoryName 'changes.md') -Value $changes.Trim() -Encoding utf8NoBOM
Get-FileHash -LiteralPath $bin.FullName -Algorithm SHA256 | Format-List
