<#
.SYNOPSIS
Publishes the Windows zip as a GitHub release tagged build-<number>, marked as the latest,
so https://github.com/<repo>/releases/latest/download/census-windows-x64.zip always serves it.

Needs the GitHub CLI (gh) with GH_TOKEN set; CI passes the workflow's own token.
Re-running the same build replaces the zip on its existing release instead of failing.
#>
param(
    [Parameter(Mandatory)][string]$Zip,
    [Parameter(Mandatory)][string]$Build,
    [Parameter(Mandatory)][string]$Commit,
    [Parameter(Mandatory)][string]$Repo
)
$ErrorActionPreference = 'Stop'
# gh exit codes are checked by hand ("release view" fails when the release doesn't exist yet).
$PSNativeCommandUseErrorActionPreference = $false

if (-not (Test-Path -LiteralPath $Zip -PathType Leaf)) { throw "No zip at $Zip" }
$version = (cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json).packages[0].version
if (-not $version) { throw 'Could not read the version from Cargo.toml' }

$tag = "build-$Build"
$title = "Census $version (build $Build)"
$zipName = Split-Path -Leaf $Zip
$notes = @"
Windows x64 build of Census $version from commit $Commit.

**Download:** ``$zipName`` below. Unzip it, open a terminal in that folder and run:

``````
.\census.exe C:\path\to\a\repo
.\census.exe C:\path\to\a\repo --html report.html
``````

See the [README](https://github.com/$Repo#readme) for all options.
"@

gh release view $tag --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) {
    Write-Host "Release $tag already exists (this is a re-run); replacing its zip."
    gh release upload $tag $Zip --repo $Repo --clobber
} else {
    gh release create $tag $Zip --repo $Repo --target $Commit --title $title --notes $notes --latest
}
if ($LASTEXITCODE -ne 0) { throw "gh failed with exit code $LASTEXITCODE" }
Write-Host "Published https://github.com/$Repo/releases/tag/$tag"
exit 0
