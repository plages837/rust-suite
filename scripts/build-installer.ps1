$ErrorActionPreference = "Stop"

# Packages all built Rust Suite apps + Android APK into payload zip and compiles RustSuite-Setup.exe
$root = Split-Path -Parent $PSScriptRoot
$payloadDir = "C:\rust-suite-installer\src-tauri\payload"
$payloadZip = Join-Path $payloadDir "rust-suite-payload.zip"
New-Item -ItemType Directory -Force -Path $payloadDir | Out-Null
if (Test-Path $payloadZip) { Remove-Item $payloadZip -Force }

$files = @{
    "rust-suite-hub.exe" = "C:\rust-suite-hub\src-tauri\target\release\rust-suite-hub.exe"
    "task-manager.exe"   = "C:\task-manager\src-tauri\target\release\task-manager.exe"
    "rust-explorer.exe"  = "C:\rust-explorer\src-tauri\target\release\rust-explorer.exe"
    "rust-taskbar.exe"   = "C:\rust-taskbar\src-tauri\target\release\rust-taskbar.exe"
    "rust-harness.exe"   = "C:\rust-harness\src-tauri\target\release\rust-harness.exe"
    "rust-remote.exe"    = "C:\rust-remote\src-tauri\target\release\rust-remote.exe"
    "RustRemote.apk"     = "C:\rust-remote-android\app\build\outputs\apk\debug\app-debug.apk"
}

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($payloadZip, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($entryName in $files.Keys) {
        $src = $files[$entryName]
        if (-not (Test-Path $src)) { throw "Missing artifact: $src" }
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $src, $entryName, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
        $mb = [math]::Round((Get-Item $src).Length / 1MB, 2)
        Write-Host "Packed $entryName ($mb MB)"
    }
} finally {
    $zip.Dispose()
}

$zipMb = [math]::Round((Get-Item $payloadZip).Length / 1MB, 2)
Write-Host "Payload ZIP ready: $payloadZip ($zipMb MB)"

Get-Process -Name "rust-suite-installer" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Set-Location "C:\rust-suite-installer\src-tauri"
cargo test -- --nocapture
if (-not $?) { exit 1 }

Set-Location "C:\rust-suite-installer"
& "C:\rust-explorer\node_modules\.bin\tauri.cmd" build --no-bundle
if (-not $?) { exit 1 }

$distDir = Join-Path $root "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null
Copy-Item "C:\rust-suite-installer\src-tauri\target\release\rust-suite-installer.exe" (Join-Path $distDir "RustSuite-Setup.exe") -Force
Copy-Item "C:\rust-remote-android\app\build\outputs\apk\debug\app-debug.apk" (Join-Path $distDir "RustRemote.apk") -Force
Write-Host ("DONE! Setup exe: " + (Join-Path $distDir "RustSuite-Setup.exe"))
