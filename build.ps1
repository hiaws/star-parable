# Tests and builds the program, and packs two downloads with the same program:
#
#   dist\StarParable.zip          English
#   dist\StarParable-German.zip   English and German
#
# and, if its recordings are here, the add-on "Arrivals" the same way:
#
#   dist\StarParable-Arrivals.zip          English
#   dist\StarParable-Arrivals-German.zip   English and German
#
#   powershell -ExecutionPolicy Bypass -File build.ps1
#
# Alerts and sounds in the my-alerts folder in dist stay there, and are never packed.
#
# It downloads nothing and changes nothing outside this folder, apart from short-lived
# test files in your temp folder.

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

cargo test --locked --quiet
if ($LASTEXITCODE -ne 0) { throw 'The tests failed.' }
cargo build --release --locked --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$exe = 'target\x86_64-pc-windows-msvc\release\StarParable.exe'

# A build must not tell others who built it. Rust's standard library brings paths from the machine
# it was built on, such as C:\Users\runneradmin\.cargo\registry\... On GitHub's build machines that
# is the same user folder. These are not ours: this project has no dependencies, so it puts nothing there.
$bytes = [IO.File]::ReadAllBytes("$PSScriptRoot\$exe")
$own = [regex]::Escape($env:USERPROFILE) + '(?!\\\.cargo\\registry\\)'
foreach ($encoding in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
    if ([regex]::IsMatch($encoding.GetString($bytes), $own, 'IgnoreCase')) {
        throw "Not packed: the path of your user folder is in $exe"
    }
}

# Pack a fresh copy, so that nobody's own sounds end up in a .zip.
$package = 'target\package\StarParable'
if (Test-Path $package) { Remove-Item $package -Recurse -Force }
New-Item -ItemType Directory "$package\my-alerts", 'dist' -Force | Out-Null
Copy-Item $exe $package
# Its first line gets the version: an older Star Parable looks for it there before it updates itself.
$version = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot\Cargo.toml"), '(?m)^version = "([\d.]+)"').Groups[1].Value
$readme = [IO.File]::ReadAllText("$PSScriptRoot\player-readme.txt")
$title = 'THE STAR PARABLE'
if (-not $version -or -not $readme.StartsWith($title)) { throw 'There is no version for README.txt.' }
$first = "$title $version"
$rest = [regex]::Replace($readme.Substring($title.Length), '^(\r?\n)=+', '$1' + '=' * $first.Length) # the line below it
[IO.File]::WriteAllText("$PSScriptRoot\$package\README.txt", $first + $rest)
Copy-Item my-alerts-readme.txt "$package\my-alerts\README.txt"
Copy-Item alerts, docs, licenses, tools $package -Recurse
Copy-Item LICENSE "$package\licenses\The Star Parable - LICENSE.txt"
Compress-Archive $package 'dist\StarParable-German.zip' -Force

# Update the copy to use here, with both languages, all but the player's own alerts.
$app = 'dist\StarParable'
$running = Get-Process StarParable -ErrorAction SilentlyContinue
if ($running.Path -contains "$PSScriptRoot\$app\StarParable.exe") {
    # Windows cannot replace a program while it runs.
    Write-Warning "$app is still the old version, because it is running. Close it and run this again."
} else {
    New-Item -ItemType Directory "$app\my-alerts" -Force | Out-Null
    Copy-Item "$package\my-alerts\README.txt" "$app\my-alerts"
    # Only touches what changed: a sound that is open in a player must not stop the rest.
    robocopy $package $app /MIR /XD my-alerts /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) {
        Write-Warning "$app is incomplete: a file in it is in use. Close what uses it and run this again."
    }
    $global:LASTEXITCODE = 0 # robocopy counts with it, so 1 is fine
}

# Most players don't need the German recordings, and they are half of the download.
Remove-Item "$package\alerts\*\narrator-german" -Recurse
Compress-Archive $package 'dist\StarParable.zip' -Force

# The add-on "Arrivals" is its own download: its recordings are big, and not for everybody.
# The player puts its folder into my-alerts. Without the recordings here, there is no add-on to pack.
# Like the program, it comes in English, and in English and German.
$zips = 'dist\StarParable.zip', 'dist\StarParable-German.zip'
if (Test-Path 'addons\arrivals\narrator\*.wav') {
    $addon = 'target\package-arrivals'
    if (Test-Path $addon) { Remove-Item $addon -Recurse -Force }
    New-Item -ItemType Directory $addon | Out-Null
    Copy-Item 'addons\arrivals' $addon -Recurse
    if (Test-Path "$addon\arrivals\narrator-german\*.wav") {
        Compress-Archive "$addon\arrivals" 'dist\StarParable-Arrivals-German.zip' -Force
        $zips += 'dist\StarParable-Arrivals-German.zip'
    }
    if (Test-Path "$addon\arrivals\narrator-german") { Remove-Item "$addon\arrivals\narrator-german" -Recurse }
    Compress-Archive "$addon\arrivals" 'dist\StarParable-Arrivals.zip' -Force
    $zips += 'dist\StarParable-Arrivals.zip'
}

foreach ($zip in Get-Item $zips) {
    "{0}  {1:N1} MB" -f $zip.FullName, ($zip.Length / 1e6)
}
"The program is {0:N0} KB" -f ($bytes.Length / 1e3)
"Built with $(rustc --version)"
"SHA-256 of StarParable.exe: $((Get-FileHash $exe).Hash)"
