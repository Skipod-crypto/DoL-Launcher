#requires -Version 7.4
<#
Windows pwsh, after loading the local SDK/NDK/JDK 21 environment, npm ci
and cargo fetch. Run with & .\android\build.ps1, not by dot-sourcing it.
-SkipUI and -SkipRust trust the existing dist and arm64 release respectively.
Keep the PKCS12 file and its DPAPI blob together under the same Windows user.
This self-signed identity is for personal testing, not production distribution.
#>
[CmdletBinding()]
param(
    [switch]$SkipUI,
    [switch]$SkipRust,
    [string]$KeyDir,
    [string]$OutputDir
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows) { throw 'Requires Windows CurrentUser DPAPI.' }
$repo = Split-Path -Parent $PSScriptRoot

function Invoke-Tool([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with code $LASTEXITCODE" }
}

function Require-File([string]$Path) {
    if (-not [IO.File]::Exists($Path) -or (Get-Item -LiteralPath $Path).Length -eq 0) {
        throw "Missing or empty input: $Path"
    }
}

function External-Directory([string]$Path) {
    $full = [IO.Path]::GetFullPath($Path, $repo)
    $relative = [IO.Path]::GetRelativePath($repo, $full)
    if (-not [IO.Path]::IsPathRooted($relative) -and -not $relative.StartsWith('..\') -and $relative -ne '..') {
        throw "Choose a directory outside the checkout: $full"
    }
    return [IO.Directory]::CreateDirectory($full).FullName
}

# Only the child process receives the password. Never include it in arguments,
# logs, the caller's environment, or an on-disk plaintext password file.
function Invoke-WithPassword([string]$Program, [string[]]$Arguments, [byte[]]$Secret) {
    $info = [Diagnostics.ProcessStartInfo]::new($Program)
    $info.UseShellExecute = $false
    foreach ($arg in $Arguments) { $info.ArgumentList.Add($arg) }
    $info.Environment['DOL_APK_PASSWORD'] = [Convert]::ToBase64String($Secret)
    $child = [Diagnostics.Process]::Start($info)
    try {
        $child.WaitForExit()
        if ($child.ExitCode -ne 0) { throw "$Program exited with code $($child.ExitCode)" }
    } finally {
        $child.Dispose()
    }
}

function Sign-Apk([string]$InputApk, [string]$SignedApk) {
    $store = Join-Path $KeyDir 'personal.p12'
    $blob = Join-Path $KeyDir 'personal.dpapi'
    $scope = [Security.Cryptography.DataProtectionScope]::CurrentUser
    $aliasName = 'dol-personal'
    if ([IO.File]::Exists($store) -ne [IO.File]::Exists($blob)) {
        throw "Incomplete signing identity. Restore the original pair in $KeyDir; refusing to replace it."
    }
    $create = -not [IO.File]::Exists($store)
    if ($create) {
        $secret = [Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
    } else {
        $secret = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($blob), $null, $scope)
    }
    try {
        if ($create) {
            $protectedBytes = [Security.Cryptography.ProtectedData]::Protect($secret, $null, $scope)
            $stream = [IO.File]::Open($blob, 'CreateNew', 'Write', 'None')
            try { $stream.Write($protectedBytes) } finally { $stream.Dispose() }
            Invoke-WithPassword $keytool @('-genkeypair', '-noprompt', '-keystore', $store,
                '-storetype', 'PKCS12', '-alias', $aliasName, '-storepass:env', 'DOL_APK_PASSWORD',
                '-keyalg', 'RSA', '-keysize', '3072', '-validity', '10000', '-dname', 'CN=DoL Personal Test') $secret
        }
        Invoke-WithPassword $java @('-jar', $signer, 'sign', '--ks', $store, '--ks-type', 'PKCS12',
            '--ks-key-alias', $aliasName, '--ks-pass', 'env:DOL_APK_PASSWORD', '--key-pass', 'env:DOL_APK_PASSWORD',
            '--v4-signing-enabled', 'false', '--out', $SignedApk, $InputApk) $secret
    } finally {
        [Array]::Clear($secret, 0, $secret.Length)
    }
}

$sdk = $env:ANDROID_HOME ?? $env:ANDROID_SDK_ROOT
if (-not $sdk -or -not $env:JAVA_HOME -or -not $env:CARGO_TARGET_DIR) {
    throw 'Load ANDROID_HOME (or ANDROID_SDK_ROOT), JAVA_HOME and CARGO_TARGET_DIR first.'
}
$tools = Get-ChildItem -LiteralPath (Join-Path $sdk 'build-tools') -Directory |
    Where-Object Name -Match '^36\.\d+\.\d+$' | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (-not $tools) { throw 'Android SDK Build-Tools 36.x required.' }
$platform = Join-Path $sdk 'platforms/android-36/android.jar'
$aapt = Join-Path $tools.FullName 'aapt2.exe'
$zipalign = Join-Path $tools.FullName 'zipalign.exe'
$d8 = Join-Path $tools.FullName 'lib/d8.jar'
$signer = Join-Path $tools.FullName 'lib/apksigner.jar'
$java = Join-Path $env:JAVA_HOME 'bin/java.exe'
$javac = Join-Path $env:JAVA_HOME 'bin/javac.exe'
$jar = Join-Path $env:JAVA_HOME 'bin/jar.exe'
$keytool = Join-Path $env:JAVA_HOME 'bin/keytool.exe'
$manifest = Join-Path $PSScriptRoot 'AndroidManifest.xml'
$icon = Join-Path $repo 'desktop/icons/icon.png'
$dist = Join-Path $repo 'desktop/ui/dist'
$target = 'aarch64-linux-android'
$native = Join-Path $env:CARGO_TARGET_DIR "$target/release/libdol_android.so"
foreach ($file in @($platform, $aapt, $zipalign, $d8, $signer, $java, $javac, $jar, $keytool, $manifest, $icon)) {
    Require-File $file
}

$xml = [xml][IO.File]::ReadAllText($manifest)
$package = $xml.DocumentElement.GetAttribute('package')
$versionName = $xml.DocumentElement.GetAttribute('versionName', 'http://schemas.android.com/apk/res/android')
if ($package -cne 'local.dol.launcher' -or $versionName -notmatch '^[0-9A-Za-z][0-9A-Za-z.+_-]*$') {
    throw 'Expected local.dol.launcher and a filename-safe android:versionName in the manifest.'
}
$environmentRoot = Split-Path -Parent $env:CARGO_TARGET_DIR
if (-not $KeyDir) { $KeyDir = Join-Path $environmentRoot 'keys/local.dol.launcher' }
if (-not $OutputDir) { $OutputDir = Join-Path $environmentRoot 'apks' }
$KeyDir = External-Directory $KeyDir
$OutputDir = External-Directory $OutputDir
$buildId = (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '-' + [guid]::NewGuid().ToString('N').Substring(0,8)
$work = Join-Path $OutputDir "work/$buildId"
$final = Join-Path $OutputDir "$package-v$versionName-arm64-v8a-$buildId.apk"
$res = Join-Path $work 'res'
$generated = Join-Path $work 'generated'
$classes = Join-Path $work 'classes'
$dex = Join-Path $work 'dex'
foreach ($folder in @((Join-Path $res 'drawable'), $generated, $classes, $dex)) {
    $null = [IO.Directory]::CreateDirectory($folder)
}
Write-Host "Build workspace: $work"

Push-Location -LiteralPath $repo
try {
    if (-not $SkipUI) { Invoke-Tool 'npm.cmd' @('--prefix', 'desktop/ui', 'run', 'build') }
    Require-File (Join-Path $dist 'index.html')
    if (-not $SkipRust) {
        Invoke-Tool 'cargo' @('build', '--locked', '--release', '--target', $target, '--manifest-path', 'android/Cargo.toml')
    }
    Require-File $native
} finally {
    Pop-Location
}

$sourceRes = Join-Path $PSScriptRoot 'res'
if (Test-Path -LiteralPath $sourceRes -PathType Container) {
    Get-ChildItem -LiteralPath $sourceRes -File -Filter '*.xml' -Recurse | ForEach-Object {
        $dest = Join-Path $res ([IO.Path]::GetRelativePath($sourceRes, $_.FullName))
        $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
        [IO.File]::Copy($_.FullName, $dest)
    }
}
[IO.File]::Copy($icon, (Join-Path $res 'drawable/icon.png'))
$resources = Join-Path $work 'resources.zip'
$unsigned = Join-Path $work 'unsigned.apk'
$aligned = Join-Path $work 'aligned.apk'
$signed = Join-Path $work 'signed.apk'
Invoke-Tool $aapt @('compile', '--dir', $res, '-o', $resources)
Invoke-Tool $aapt @('link', '-o', $unsigned, '-I', $platform, '--manifest', $manifest,
    '--min-sdk-version', '24', '--target-sdk-version', '36', '--java', $generated, $resources)

$sources = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'java'), $generated -Filter '*.java' -File -Recurse |
    Sort-Object FullName | Select-Object -ExpandProperty FullName)
Invoke-Tool $javac (@('-encoding', 'UTF-8', '--release', '8', '-Xlint:-options',
    '-proc:none', '-classpath', $platform, '-d', $classes) + $sources)
$bytecode = Join-Path $work 'classes.jar'
Invoke-Tool $jar @('--create', '--file', $bytecode, '-C', $classes, '.')
Invoke-Tool $java @('-cp', $d8, 'com.android.tools.r8.D8', '--release', '--min-api', '24',
    '--lib', $platform, '--output', $dex, $bytecode)
Require-File (Join-Path $dex 'classes.dex')

# Add dist directly, avoiding AAPT's default exclusions for hidden assets.
$soEntry = 'lib/arm64-v8a/libdol_android.so'
$archive = [IO.Compression.ZipFile]::Open($unsigned, 'Update')
try {
    foreach ($asset in (Get-ChildItem -LiteralPath $dist -File -Force -Recurse | Sort-Object FullName)) {
        $name = 'assets/ui/' + [IO.Path]::GetRelativePath($dist, $asset.FullName).Replace('\', '/')
        $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $asset.FullName, $name, 'Optimal')
    }
    foreach ($file in (Get-ChildItem -LiteralPath $dex -File -Filter 'classes*.dex')) {
        $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $file.Name, 'NoCompression')
    }
    $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $native, $soEntry, 'NoCompression')
} finally {
    $archive.Dispose()
}
Invoke-Tool $zipalign @('-P', '16', '4', $unsigned, $aligned)
Sign-Apk $aligned $signed
Invoke-Tool $zipalign @('-c', '-P', '16', '4', $signed)
Invoke-Tool $java @('-jar', $signer, 'verify', '--verbose', '--print-certs', $signed)
$archive = [IO.Compression.ZipFile]::OpenRead($signed)
try {
    foreach ($name in @('AndroidManifest.xml', 'classes.dex', 'assets/ui/index.html', $soEntry, 'resources.arsc')) {
        $entry = $archive.GetEntry($name)
        if (-not $entry -or -not $entry.Length) { throw "Missing or empty APK entry: $name" }
        if ($name -in @($soEntry, 'resources.arsc') -and $entry.CompressedLength -ne $entry.Length) {
            throw "Expected uncompressed APK entry: $name"
        }
    }
} finally {
    $archive.Dispose()
}
[IO.File]::Copy($signed, $final, $false)
Write-Host "SHA256: $((Get-FileHash -LiteralPath $final -Algorithm SHA256).Hash)"
Write-Output $final
