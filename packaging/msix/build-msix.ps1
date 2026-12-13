param(
    [switch]$Register
)

$ErrorActionPreference = 'Stop'

function Stop-Build([string]$Message) {
    Write-Host "build-msix: $Message" -ForegroundColor Red
    exit 1
}

$repo = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$tauri = Join-Path $repo 'src-tauri'
$release = Join-Path $tauri 'target\release'
$icons = Join-Path $tauri 'icons'
$out = Join-Path $tauri 'target\msix'
$layout = Join-Path $out 'layout'

$sdkBin = 'C:\Program Files (x86)\Windows Kits\10\bin'
$makeappx = Get-ChildItem $sdkBin -Recurse -Filter makeappx.exe -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq 'x64' } |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
    Select-Object -First 1
if (-not $makeappx) { Stop-Build 'makeappx.exe not found; install the Windows SDK' }

$config = Get-Content (Join-Path $tauri 'tauri.conf.json') -Raw | ConvertFrom-Json
if ($config.version -notmatch '^\d+\.\d+\.\d+$') { Stop-Build "version must look like 1.2.3 (got '$($config.version)')" }
$version = "$($config.version).0"

$binaries = 'agentcastle.exe', 'agentcastle-hook.exe', 'agentcastle-extra.exe', 'WebView2Loader.dll'
foreach ($name in $binaries) {
    if (-not (Test-Path (Join-Path $release $name))) { Stop-Build "$name is missing in target\release; run npx tauri build first" }
}

if ($Register) {
    $installed = Get-AppxPackage -Name 'AlamutLabs.AgentCastle'
    if ($installed) { Remove-AppxPackage -Package $installed.PackageFullName }
}

if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
New-Item -ItemType Directory -Path (Join-Path $layout 'Assets') -Force | Out-Null

foreach ($name in $binaries) { Copy-Item (Join-Path $release $name) $layout }
foreach ($name in 'StoreLogo.png', 'Square44x44Logo.png', 'Square150x150Logo.png') {
    Copy-Item (Join-Path $icons $name) (Join-Path $layout 'Assets')
}

$manifest = (Get-Content (Join-Path $PSScriptRoot 'AppxManifest.xml') -Raw).Replace('{VERSION}', $version)
[System.IO.File]::WriteAllText((Join-Path $layout 'AppxManifest.xml'), $manifest, (New-Object System.Text.UTF8Encoding $false))

$package = Join-Path $out "AgentCastle_${version}_x64.msix"
& $makeappx.FullName pack /d $layout /p $package /o | Out-Null
if ($LASTEXITCODE -ne 0) { Stop-Build "makeappx failed with exit code $LASTEXITCODE" }
Write-Host "build-msix: $package ($version)" -ForegroundColor Green

if ($Register) {
    Add-AppxPackage -Register (Join-Path $layout 'AppxManifest.xml')
    $pkg = Get-AppxPackage -Name 'AlamutLabs.AgentCastle'
    Write-Host "build-msix: registered $($pkg.PackageFullName)" -ForegroundColor Green
}
