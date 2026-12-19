$ErrorActionPreference = 'Stop'
$tools = Join-Path $PSScriptRoot '.tools'
$env:CARGO_HOME = "$tools\cargo"
$env:RUSTUP_HOME = "$tools\rustup"
$env:CARGO_TARGET_DIR = "$tools\target"
$env:npm_config_cache = "$tools\npm"
$env:npm_config_audit = 'false'
$env:npm_config_fund = 'false'
$env:CARGO_BUILD_JOBS = '10'
$env:TEMP = $env:TMP = "$tools\tmp"
$toolchainBin = "$env:RUSTUP_HOME\toolchains\stable-x86_64-pc-windows-msvc\bin"
$env:PATH = "$toolchainBin;$env:CARGO_HOME\bin;$env:PATH"
$env:CARGO_HTTP_MULTIPLEXING = 'false'
$env:CARGO_HTTP_TIMEOUT = '80'
New-Item -Path $env:TEMP -ItemType Directory -Force | Out-Null
