param([ValidateSet('x64','arm64','x86')][string]$Arch='x64',[switch]$SkipBuild)
$triple = @{ x64=''; arm64='aarch64-pc-windows-msvc'; x86='i686-pc-windows-msvc' }[$Arch]
$flags = @()
$buildPath = 'release'
if ($triple) {
    $flags = @('--target',$triple)
    $buildPath = "$triple\release"
}
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (!$SkipBuild) {
    npm.cmd run build
    if ($LASTEXITCODE) { throw 'Frontend build failed' }
    cargo build --locked --release --bin DiskLensDesktop @flags
    if ($LASTEXITCODE) { throw 'Rust build failed' }
}
# Give the packager only the GUI binary. Keep the CLI and the original portable build untouched.
$stage = Join-Path $PSScriptRoot "target\installer-$Arch"
New-Item -ItemType Directory -Force -Path "$stage\src","$stage\target\$buildPath" | Out-Null
Copy-Item -LiteralPath 'Tauri.toml' -Destination $stage
Copy-Item -LiteralPath 'icons','dist' -Destination $stage -Recurse -Force
Copy-Item -LiteralPath "target\$buildPath\DiskLensDesktop.exe" -Destination "$stage\target\$buildPath\DiskLens.exe"
$version = (Select-String -Path 'Tauri.toml' -Pattern '^version = ').Line
@"
[package]
name = "DiskLens"
$version
edition = "2024"
"@ | Set-Content -Encoding ascii "$stage\Cargo.toml"
'fn main() {}' | Set-Content -Encoding ascii "$stage\src\main.rs"
Push-Location $stage
try {
    npx.cmd --yes @tauri-apps/cli@2.13.1 bundle --bundles nsis --ci @flags
    if ($LASTEXITCODE) { throw 'NSIS packaging failed' }
} finally {
    Pop-Location
}
