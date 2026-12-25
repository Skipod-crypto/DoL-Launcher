$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\env.ps1"
Push-Location $PSScriptRoot
try {
    if (!(Test-Path "$toolchainBin\cargo.exe") -or !(Test-Path "$toolchainBin\rustc.exe")) { throw 'Project-local Rust toolchain required.' }
    if (!(Test-Path 'ui\node_modules\.bin\vite.cmd')) {
        npm.cmd --prefix ui ci --ignore-scripts
        if ($LASTEXITCODE) { throw 'Dependency installation failed.' }
    }
    npm.cmd --prefix ui run build
    if ($LASTEXITCODE) { throw 'Vue build failed.' }
    cargo test --release --locked --quiet
    if ($LASTEXITCODE) { throw 'Rust tests failed.' }
    cargo build --release --locked --quiet
    if ($LASTEXITCODE) { throw 'Rust build failed.' }
    $out = Join-Path $PSScriptRoot 'DoL-Launcher-v0.2.3-Xmas-Windows.exe'
    if (Test-Path $out) { throw 'An earlier executable exists; refusing to overwrite.' }
    Copy-Item "$env:CARGO_TARGET_DIR\release\dol-launcher.exe" $out
    Get-FileHash $out | Format-List
} finally { Pop-Location }
