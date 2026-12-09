param(
    [string]$Ref = 'HEAD'
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

$script:findings = New-Object System.Collections.Generic.List[string]

function Add-Finding([string]$Path, [int]$Line, [string]$Reason) {
    $script:findings.Add("${Path}:${Line}: $Reason")
}

function Get-LineNumber([string]$Text, [int]$Index) {
    $count = 1
    for ($k = 0; $k -lt $Index; $k++) {
        if ($Text[$k] -eq "`n") { $count++ }
    }
    return $count
}

function Test-IdentChar([char]$c) {
    return [char]::IsLetterOrDigit($c) -or $c -eq '_'
}

function Find-CStyleComments([string]$Path, [string]$Text, [string]$Lang) {
    $n = $Text.Length
    $i = 0
    $modes = New-Object System.Collections.Generic.Stack[object]
    $braceDepth = 0
    $inTemplate = $false

    while ($i -lt $n) {
        $c = $Text[$i]
        $next = if ($i + 1 -lt $n) { $Text[$i + 1] } else { [char]0 }

        if ($inTemplate) {
            if ($c -eq '\') { $i += 2; continue }
            if ($c -eq '`') { $inTemplate = $false; $i++; continue }
            if ($c -eq '$' -and $next -eq '{') {
                $modes.Push($braceDepth)
                $braceDepth = 0
                $inTemplate = $false
                $i += 2
                continue
            }
            $i++
            continue
        }

        if ($c -eq '/' -and $next -eq '/') {
            Add-Finding $Path (Get-LineNumber $Text $i) 'line comment'
            while ($i -lt $n -and $Text[$i] -ne "`n") { $i++ }
            continue
        }

        if ($c -eq '/' -and $next -eq '*') {
            Add-Finding $Path (Get-LineNumber $Text $i) 'block comment'
            $depth = 1
            $i += 2
            while ($i -lt $n -and $depth -gt 0) {
                $a = $Text[$i]
                $b = if ($i + 1 -lt $n) { $Text[$i + 1] } else { [char]0 }
                if ($Lang -eq 'rust' -and $a -eq '/' -and $b -eq '*') { $depth++; $i += 2; continue }
                if ($a -eq '*' -and $b -eq '/') { $depth--; $i += 2; continue }
                $i++
            }
            continue
        }

        if ($Lang -eq 'js' -and $c -eq '`') { $inTemplate = $true; $i++; continue }

        if ($Lang -eq 'js' -and $modes.Count -gt 0) {
            if ($c -eq '{') { $braceDepth++; $i++; continue }
            if ($c -eq '}') {
                if ($braceDepth -eq 0) {
                    $braceDepth = $modes.Pop()
                    $inTemplate = $true
                    $i++
                    continue
                }
                $braceDepth--
                $i++
                continue
            }
        }

        if ($Lang -eq 'rust' -and ($c -eq 'r')) {
            $prev = if ($i -gt 0) { $Text[$i - 1] } else { [char]' ' }
            $prev2 = if ($i -gt 1) { $Text[$i - 2] } else { [char]' ' }
            $startsRaw = (-not (Test-IdentChar $prev)) -or ($prev -eq 'b' -and -not (Test-IdentChar $prev2))
            if ($startsRaw) {
                $j = $i + 1
                $hashes = 0
                while ($j -lt $n -and $Text[$j] -eq '#') { $hashes++; $j++ }
                if ($j -lt $n -and $Text[$j] -eq '"') {
                    $closing = '"' + ('#' * $hashes)
                    $end = $Text.IndexOf($closing, $j + 1)
                    if ($end -lt 0) { $i = $n } else { $i = $end + $closing.Length }
                    continue
                }
            }
        }

        if ($c -eq '"' -or ($c -eq "'" -and $Lang -ne 'rust')) {
            $quote = $c
            $i++
            while ($i -lt $n -and $Text[$i] -ne $quote) {
                if ($Text[$i] -eq '\') { $i++ }
                $i++
            }
            $i++
            continue
        }

        if ($c -eq "'" -and $Lang -eq 'rust') {
            if ($next -eq '\') {
                $j = $i + 3
                while ($j -lt $n -and $j -lt $i + 12 -and $Text[$j] -ne "'") { $j++ }
                $i = $j + 1
                continue
            }
            if ($i + 2 -lt $n -and $Text[$i + 2] -eq "'") { $i += 3; continue }
            $i++
            continue
        }

        $i++
    }
}

function Find-HashComments([string]$Path, [string]$Text, [bool]$AllowShebang) {
    $lines = $Text -split "`n"
    for ($k = 0; $k -lt $lines.Length; $k++) {
        $line = $lines[$k]
        $trim = $line.Trim()
        if ($k -eq 0 -and $AllowShebang -and $trim.StartsWith('#!')) { continue }
        if ($trim.StartsWith('#')) {
            Add-Finding $Path ($k + 1) 'line comment'
            continue
        }
        $stripped = [regex]::Replace($line, '"(\\.|[^"\\])*"|''[^'']*''', '')
        if ($stripped -match '\s#(\s|$)') {
            Add-Finding $Path ($k + 1) 'inline comment'
        }
    }
}

function Find-PowerShellComments([string]$Path, [string]$Text) {
    $errors = $null
    $tokens = [System.Management.Automation.PSParser]::Tokenize($Text, [ref]$errors)
    foreach ($t in $tokens) {
        if ($t.Type -eq 'Comment') {
            Add-Finding $Path $t.StartLine 'comment'
        }
    }
}

function Find-HtmlComments([string]$Path, [string]$Text) {
    foreach ($m in [regex]::Matches($Text, '<!--')) {
        Add-Finding $Path (Get-LineNumber $Text $m.Index) 'html comment'
    }
}

$secretPatterns = @(
    @{ Name = 'windows user path'; Regex = '[A-Za-z]:(\\\\|\\|/)Users(\\\\|\\|/)[^\\/\s"'']+' },
    @{ Name = 'unix home path'; Regex = '/(home|Users)/[A-Za-z0-9._-]+/' },
    @{ Name = 'anthropic key'; Regex = 'sk-ant-[A-Za-z0-9_-]{10,}' },
    @{ Name = 'github token'; Regex = '(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})' },
    @{ Name = 'aws key'; Regex = 'AKIA[0-9A-Z]{16}' },
    @{ Name = 'slack token'; Regex = 'xox[baprs]-[A-Za-z0-9-]{10,}' },
    @{ Name = 'private key'; Regex = '-----BEGIN [A-Z ]*PRIVATE KEY-----' }
)

$privateWords = @()
$configured = git config --get-all agentcastle.private 2>$null
if ($configured) { $privateWords = @($configured) }

function Find-Secrets([string]$Path, [string]$Text) {
    foreach ($p in $secretPatterns) {
        foreach ($m in [regex]::Matches($Text, $p.Regex)) {
            Add-Finding $Path (Get-LineNumber $Text $m.Index) $p.Name
        }
    }
    foreach ($w in $privateWords) {
        if ([string]::IsNullOrWhiteSpace($w)) { continue }
        foreach ($m in [regex]::Matches($Text, [regex]::Escape($w), 'IgnoreCase')) {
            Add-Finding $Path (Get-LineNumber $Text $m.Index) 'private word'
        }
    }
}

$binaryExtensions = @('.png', '.jpg', '.jpeg', '.gif', '.ico', '.icns', '.webp', '.woff', '.woff2', '.ttf', '.otf', '.exe', '.dll', '.zip', '.pdf')

$null = git rev-parse --verify --quiet "$Ref^{commit}"
if ($LASTEXITCODE -ne 0) {
    Write-Error "check-release: unknown ref '$Ref'"
    exit 2
}

$files = @(git ls-tree -r --name-only $Ref)
foreach ($f in $files) {
    $ext = [System.IO.Path]::GetExtension($f).ToLowerInvariant()
    if ($binaryExtensions -contains $ext) { continue }

    $text = (git show "${Ref}:$f") -join "`n"
    if ($text.Contains([char]0)) { continue }

    Find-Secrets $f $text

    if ($f -like 'scripts/hooks/*') { Find-HashComments $f $text $true; continue }

    switch ($ext) {
        { $_ -in '.rs' } { Find-CStyleComments $f $text 'rust' }
        { $_ -in '.ts', '.tsx', '.js', '.jsx', '.mjs', '.cjs' } { Find-CStyleComments $f $text 'js' }
        { $_ -in '.css', '.scss' } { Find-CStyleComments $f $text 'css' }
        { $_ -in '.ps1', '.psm1', '.psd1' } { Find-PowerShellComments $f $text }
        { $_ -in '.sh', '.toml', '.yml', '.yaml' } { Find-HashComments $f $text ($_ -eq '.sh') }
        { $_ -in '.html', '.htm', '.svg', '.xml' } { Find-HtmlComments $f $text }
    }
}

if ($script:findings.Count -gt 0) {
    Write-Host "check-release: $($script:findings.Count) finding(s) in $Ref" -ForegroundColor Red
    $script:findings | ForEach-Object { Write-Host "  $_" }
    exit 1
}

Write-Host "check-release: $Ref is clean ($($files.Count) files)" -ForegroundColor Green
exit 0
