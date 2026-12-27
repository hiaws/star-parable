# Brings the release "packages" on GitHub up to date with dist\packages, which build.ps1 made.
# The program reads its list from there: see src\store.rs.
#
#   powershell -ExecutionPolicy Bypass -File publish-packages.ps1
#
# A package goes up only if what is in it changed. Otherwise the list keeps what it said about
# it, also the oldest program that it works with. The list goes up last, so that it never names
# a .zip that is not there yet. A package that is no longer built leaves the list.
#
# Needs gh, signed in, in a checkout of the repository. The release "packages" is a pre-release,
# so that it never counts as the latest version of the program.

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$tag = 'packages'

# The sections of a packages.txt, by name, each with its lines.
function Read-Sections([string]$text) {
    $sections = [ordered]@{}
    $name = $null
    foreach ($line in $text -split "`r?`n") {
        if ($line -match '^\[(.+)\]$') { $name = $Matches[1]; $sections[$name] = @() }
        elseif ($name -and $line.Trim()) { $sections[$name] += $line }
    }
    $sections
}

function Get-Field($lines, [string]$key) {
    foreach ($line in $lines) { if ($line -match "^$key\s*=\s*(.*)$") { return $Matches[1].Trim() } }
}

$built = Read-Sections ([IO.File]::ReadAllText("$PSScriptRoot\dist\packages\packages.txt"))
if ($built.Count -eq 0) { throw 'dist\packages\packages.txt has no packages. Run build.ps1 first.' }

# gh says on stderr that there is none, which Windows PowerShell takes for an error of the script.
$ErrorActionPreference = 'Continue'
gh release view $tag --json tagName 2>$null | Out-Null
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE -ne 0) {
    $notes = 'Packages for The Star Parable, which it installs from here: click Packages in its window. ' +
        'Not a version of the program: that is in the latest release.'
    gh release create $tag --prerelease --title 'Packages' --notes $notes
    if ($LASTEXITCODE -ne 0) { throw "The release $tag cannot be made." }
}
$live = [ordered]@{}
$here = 'target\packages-live'
if (Test-Path $here) { Remove-Item $here -Recurse -Force }
$ErrorActionPreference = 'Continue' # as above, while there is no list yet
gh release download $tag --pattern packages.txt --dir $here 2>$null
if ($LASTEXITCODE -eq 0) { $live = Read-Sections ([IO.File]::ReadAllText("$PSScriptRoot\$here\packages.txt")) }
$ErrorActionPreference = 'Stop'
$global:LASTEXITCODE = 0

$list = @('# The packages that The Star Parable offers. publish-packages.ps1 puts them on GitHub.')
foreach ($name in $built.Keys) {
    $lines = $built[$name]
    if ($live.Contains($name) -and (Get-Field $live[$name] 'version') -eq (Get-Field $lines 'version')) {
        "$name is the same as on GitHub."
        $lines = $live[$name]
    } else {
        "$name goes up."
        gh release upload $tag "dist\packages\$name.zip" --clobber
        if ($LASTEXITCODE -ne 0) { throw "$name.zip cannot be uploaded." }
    }
    $list += '', "[$name]"
    $list += $lines
}
$file = "$here\packages.txt"
New-Item -ItemType Directory $here -Force | Out-Null
[IO.File]::WriteAllText("$PSScriptRoot\$file", ($list -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
gh release upload $tag $file --clobber
if ($LASTEXITCODE -ne 0) { throw 'packages.txt cannot be uploaded.' }
foreach ($name in $live.Keys | Where-Object { -not $built.Contains($_) }) {
    "$name is no longer offered."
    gh release delete-asset $tag "$name.zip" --yes
}
