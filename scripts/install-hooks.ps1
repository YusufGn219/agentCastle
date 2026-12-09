$ErrorActionPreference = 'Stop'

$repoRoot = (git rev-parse --show-toplevel).Trim()
$hooksDir = (git rev-parse --git-path hooks).Trim()
if (-not [System.IO.Path]::IsPathRooted($hooksDir)) {
    $hooksDir = Join-Path $repoRoot $hooksDir
}

$custom = git config --get core.hooksPath
if ($custom) {
    git config --unset core.hooksPath
    Write-Host "install-hooks: removed core.hooksPath ($custom)"
}

New-Item -ItemType Directory -Force -Path $hooksDir | Out-Null

$source = Join-Path $PSScriptRoot 'hooks'
foreach ($hook in Get-ChildItem -File $source) {
    $target = Join-Path $hooksDir $hook.Name
    Copy-Item -Force $hook.FullName $target
    Write-Host "install-hooks: $($hook.Name) -> $target"
}
