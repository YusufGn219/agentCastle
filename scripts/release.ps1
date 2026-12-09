param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$Source = 'preprod'
)

$ErrorActionPreference = 'Stop'

function Stop-Release([string]$Message) {
    Write-Host "release: $Message" -ForegroundColor Red
    exit 1
}

function Invoke-Git {
    $output = & git @args
    if ($LASTEXITCODE -ne 0) { Stop-Release "git $($args -join ' ') failed" }
    return $output
}

if ($Version -notmatch '^v\d+\.\d+\.\d+$') {
    Stop-Release "version must look like v1.2.3 (got '$Version')"
}

$branch = (Invoke-Git rev-parse --abbrev-ref HEAD).Trim()
if ($branch -eq 'prod') {
    Stop-Release "run this from $Source, not from prod (prod is moved without checking it out)"
}

$repoRoot = (Invoke-Git rev-parse --show-toplevel).Trim()
$hooksDir = (Invoke-Git rev-parse --git-path hooks).Trim()
if (-not [System.IO.Path]::IsPathRooted($hooksDir)) { $hooksDir = Join-Path $repoRoot $hooksDir }
$installedHook = Join-Path $hooksDir 'pre-push'
$repoHook = Join-Path $PSScriptRoot 'hooks\pre-push'
if (git config --get core.hooksPath) {
    Stop-Release 'core.hooksPath is set; run scripts\install-hooks.ps1 first'
}
if (-not (Test-Path $installedHook)) {
    Stop-Release 'pre-push hook is not installed; run scripts\install-hooks.ps1 first'
}
if ((Get-FileHash $installedHook).Hash -ne (Get-FileHash $repoHook).Hash) {
    Stop-Release 'installed pre-push hook is out of date; run scripts\install-hooks.ps1 first'
}

$null = git rev-parse --verify --quiet "refs/tags/$Version"
if ($LASTEXITCODE -eq 0) {
    Stop-Release "tag $Version already exists"
}

$null = git rev-parse --verify --quiet "refs/heads/$Source"
if ($LASTEXITCODE -ne 0) {
    Stop-Release "branch $Source does not exist"
}

$null = git rev-parse --verify --quiet 'refs/heads/prod'
if ($LASTEXITCODE -ne 0) {
    Stop-Release 'branch prod does not exist'
}

$checker = Join-Path $PSScriptRoot 'check-release.ps1'
& powershell -NoProfile -ExecutionPolicy Bypass -File $checker -Ref $Source
if ($LASTEXITCODE -ne 0) {
    Stop-Release "$Source did not pass check-release; nothing was changed"
}

$parent = (Invoke-Git rev-parse 'refs/heads/prod').Trim()
$sourceTree = (Invoke-Git rev-parse "$Source^{tree}").Trim()
$prodTree = (Invoke-Git rev-parse 'refs/heads/prod^{tree}').Trim()

if ($sourceTree -eq $prodTree) {
    Stop-Release "$Source has no changes compared to prod"
}

$commit = (Invoke-Git commit-tree $sourceTree -p $parent -m "Release $Version").Trim()
Invoke-Git update-ref -m "release $Version" refs/heads/prod $commit $parent | Out-Null
Invoke-Git tag -a $Version -m "Release $Version" $commit | Out-Null

Write-Host "release: prod is now $Version ($($commit.Substring(0, 8))), tree of $Source" -ForegroundColor Green
Write-Host ''
Write-Host 'Push when ready:'
Write-Host '  git push origin --all'
Write-Host '  git push origin --tags'
Write-Host '  git push public prod'
Write-Host "  git push public $Version"
