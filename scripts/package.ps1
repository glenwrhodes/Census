<#
.SYNOPSIS
Packs the Windows download: census.exe plus README (and LICENSE, if the repo has one) in one zip.

.EXAMPLE
./scripts/package.ps1 -Exe target/release/census.exe -OutDir dist
#>
param(
    [string]$Exe = 'target/release/census.exe',
    [string]$OutDir = 'dist',
    [string]$Name = 'census-windows-x64.zip'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "No exe at $Exe; run cargo build --release first." }

$staging = Join-Path $OutDir 'staging'
if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
New-Item -ItemType Directory -Force -Path $staging | Out-Null

Copy-Item -LiteralPath $Exe -Destination (Join-Path $staging 'census.exe')
Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $staging
foreach ($extra in 'LICENSE', 'LICENSE.md', 'LICENSE.txt') {
    $path = Join-Path $root $extra
    if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination $staging }
}

$zip = Join-Path $OutDir $Name
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
# Files go at the top of the zip; Windows' "Extract All" already makes a folder named after it.
Compress-Archive -Path (Join-Path $staging '*') -DestinationPath $zip
Remove-Item -LiteralPath $staging -Recurse -Force

$size = (Get-Item -LiteralPath $zip).Length
Write-Host ("Packed {0} ({1:N0} KiB):" -f $zip, ($size / 1KB))
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $zip).Path)
try {
    $archive.Entries | ForEach-Object { Write-Host ("  {0,-12} {1,10:N0} bytes" -f $_.FullName, $_.Length) }
} finally {
    $archive.Dispose()
}
