<#
.SYNOPSIS
Tests the Windows download the way a viewer would use it: unzip into an empty folder, then run
census.exe from there against a small folder, with and without --html.

Throws on the first failure, so a CI step running it fails too.

.EXAMPLE
./scripts/smoke-test.ps1 -Zip dist/census-windows-x64.zip
#>
param([Parameter(Mandatory)][string]$Zip)
$ErrorActionPreference = 'Stop'
# Census prints UTF-8 (box drawing, '·'); decode it as such whatever the console code page is.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
# Non-zero exits are checked by hand below (one check expects exit code 1).
$PSNativeCommandUseErrorActionPreference = $false

function Assert($condition, [string]$message) {
    if (-not $condition) { throw "SMOKE TEST FAILED: $message" }
    Write-Host "  ok  $message"
}

$zipPath = (Resolve-Path -LiteralPath $Zip).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('census-smoke-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$unzipped = Join-Path $work 'census'
$sample = Join-Path $work 'sample'
New-Item -ItemType Directory -Path $unzipped, $sample | Out-Null

try {
    Write-Host "Unzipping $zipPath into empty folder $unzipped"
    Expand-Archive -LiteralPath $zipPath -DestinationPath $unzipped
    $exe = Join-Path $unzipped 'census.exe'
    Assert (Test-Path -LiteralPath $exe) 'zip contains census.exe'
    Assert (Test-Path -LiteralPath (Join-Path $unzipped 'README.md')) 'zip contains README.md'

    # The exe must not need the Visual C++ Redistributable: CI runners have it, a viewer's PC may not.
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $dumpbin = if (Test-Path -LiteralPath $vswhere) {
        & $vswhere -latest -products * -find 'VC/Tools/MSVC/**/bin/Hostx64/x64/dumpbin.exe' | Select-Object -First 1
    }
    if ($dumpbin) {
        $dlls = & $dumpbin /nologo /dependents $exe | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim() }
        Write-Host "  DLLs: $($dlls -join ', ')"
        $runtime = $dlls | Where-Object { $_ -match '^(vcruntime|msvcp|ucrtbase|api-ms-win-crt-)' }
        Assert (-not $runtime) $(if ($runtime) { "census.exe needs C runtime DLLs: $($runtime -join ', ')" } else { 'no C runtime DLLs needed' })
    } else {
        # No Visual Studio tools: fall back to looking for the DLL names in the file itself.
        $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
        Assert ($text -notmatch '(?i)vcruntime\d+\.dll|msvcp\d+\.dll') 'no C runtime DLL names in census.exe'
    }

    # A small folder with known counts: Rust 4 code, 2 comment, 1 blank; Python 2 code, 1 comment.
    [IO.File]::WriteAllText((Join-Path $sample 'main.rs'),
        "// entry point`nfn main() {`n`n    /* say hi */`n    println!(`"hi`");`n    let _url = `"http://x`";`n}`n")
    [IO.File]::WriteAllText((Join-Path $sample 'gen.py'), "# generator`nimport os`nprint(os.name)`n")

    # Run it the way a viewer would: from the unzipped folder.
    Push-Location -LiteralPath $unzipped
    try {
        $version = (& .\census.exe --version) -join "`n"
        Assert ($LASTEXITCODE -eq 0) 'census.exe --version exits 0'
        Assert ($version -match 'Tiny Moosh Games Inc\.') "version shows the copyright ($($version -replace "`n", ' / '))"

        $report = Join-Path $work 'report.html'
        $out = (& .\census.exe $sample --color never --html $report) -join "`n"
        Assert ($LASTEXITCODE -eq 0) 'census.exe <folder> --html exits 0'
        Write-Host ($out -split "`n" | Select-Object -First 14 | ForEach-Object { "      $_" } | Out-String).TrimEnd()
        Assert ($out -match '2 files · 10 lines · 2 languages') 'banner counts 2 files, 10 lines, 2 languages'
        Assert ($out -match '│ ● Rust\s+┆\s+1 ┆\s+4 ┆\s+2 ┆\s+1 ┆\s+7 ┆') 'Rust row: 1 file, 4 code, 2 comments, 1 blank'
        Assert ($out -match '│ ● Python\s+┆\s+1 ┆\s+2 ┆\s+1 ┆\s+0 ┆\s+3 ┆') 'Python row: 1 file, 2 code, 1 comment'
        Assert ($out -match 'HTML report written to') 'says where the HTML report went'
        Assert ($out -notmatch [char]27) '--color never has no escape codes'

        Assert (Test-Path -LiteralPath $report) 'HTML report exists'
        $html = Get-Content -LiteralPath $report -Raw -Encoding utf8
        Assert ($html.StartsWith('<!doctype html>')) 'HTML report is an HTML page'
        Assert ($html -match 'id="languages"' -and $html -match '>Rust<') 'HTML report has the languages table'
        Assert ($html -match '© 2026 Tiny Moosh Games Inc\.') 'HTML report has the copyright line'

        $colored = (& .\census.exe $sample --color always) -join "`n"
        Assert ($LASTEXITCODE -eq 0 -and $colored -match "$([char]27)\[38;2;") '--color always colours piped output'

        $null = & .\census.exe (Join-Path $work 'no-such-folder') 2>&1
        Assert ($LASTEXITCODE -eq 1) 'a missing folder exits 1'
    } finally {
        Pop-Location
    }
    Write-Host 'Smoke test passed.'
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
exit 0
