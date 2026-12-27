# Tests and builds the program, and packs:
#
#   dist\StarParable.zip          the program, in English
#   dist\packages\*.zip           packages, which the program installs from GitHub: see src\store.rs
#   dist\packages\packages.txt    the list of them
#
# publish-packages.ps1 puts the packages on GitHub.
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

# Packages: more languages and add-ons, which not everybody wants. Each is a folder with alerts
# in it, which the program reads along with its own. Its version changes with what is in it, and
# its .zip has the folder at the top.
# The language of each is the one that the window calls the voice in it: narrator-german-legacy is German Legacy.
$staged = 'target\packages'
if (Test-Path $staged) { Remove-Item $staged -Recurse -Force }
New-Item -ItemType Directory $staged, 'dist\packages' -Force | Out-Null
Remove-Item 'dist\packages\*' -Recurse -Force
$offers = @(
    @{ name = 'arrivals'; needs = ''; language = 'English'; title = 'Arrivals'
       about = 'When you arrive at one of 52 places in Stanton, Pyro and Nyx, the narrator tells a little of its lore.' }
    @{ name = 'german'; needs = ''; language = 'German'; title = 'German'
       about = 'The narrator in German (Deutsch), for all alerts that come with the program. Choose German as the language.' }
    @{ name = 'arrivals-german'; needs = 'arrivals'; language = 'German'; title = 'Arrivals in German'
       about = 'The lines of Arrivals in German too. Choose German as the language.' }
    @{ name = 'german-legacy'; needs = ''; language = 'German Legacy'; title = 'German Legacy'
       about = 'The first German voice of the narrator, with the lines it had, for those who like it better. Choose German Legacy as the language.' }
    @{ name = 'arrivals-german-legacy'; needs = 'arrivals'; language = 'German Legacy'; title = 'Arrivals in German Legacy'
       about = 'The lines of Arrivals with the first German voice of the narrator. Choose German Legacy as the language.' }
)
foreach ($alert in Get-ChildItem "$package\alerts" -Directory) {
    foreach ($voice in 'german', 'german-legacy') {
        if (Test-Path "$($alert.FullName)\narrator-$voice") {
            New-Item -ItemType Directory "$staged\$voice\$($alert.Name)" -Force | Out-Null
            Move-Item "$($alert.FullName)\narrator-$voice" "$staged\$voice\$($alert.Name)"
        }
    }
}
if (Test-Path 'addons\arrivals\narrator\*.wav') {
    New-Item -ItemType Directory "$staged\arrivals" | Out-Null
    Copy-Item 'addons\arrivals' "$staged\arrivals" -Recurse
    foreach ($voice in 'german', 'german-legacy') {
        New-Item -ItemType Directory "$staged\arrivals-$voice\arrivals" | Out-Null
        Move-Item "$staged\arrivals\arrivals\narrator-$voice" "$staged\arrivals-$voice\arrivals"
    }
}
# The SHA-256 of the list of files at the end of a .zip. With it, the program can tell which files
# are new, and download only those: see src\patch.rs.
function Get-ListHash([string]$zip) {
    $data = [IO.File]::ReadAllBytes("$PSScriptRoot\$zip")
    $end = $data.Length - 22
    if ([BitConverter]::ToUInt32($data, $end) -ne 0x06054b50) { throw "$zip has no list of files at its end." }
    $size, $start = [BitConverter]::ToUInt32($data, $end + 12), [BitConverter]::ToUInt32($data, $end + 16)
    $sha = [Security.Cryptography.SHA256]::Create()
    (($sha.ComputeHash($data, [int]$start, [int]$size) | ForEach-Object { $_.ToString('x2') }) -join '')
}
$list = @('# The packages that The Star Parable offers. publish-packages.ps1 puts them on GitHub.')
foreach ($offer in $offers) {
    $folder = "$staged\$($offer.name)"
    if (-not (Test-Path $folder)) { Write-Warning "No package $($offer.name): its files are not here."; continue }
    $inside = Get-ChildItem $folder -Recurse -File | Sort-Object FullName | ForEach-Object {
        $_.FullName.Substring((Resolve-Path $folder).Path.Length + 1) + ' ' + (Get-FileHash $_.FullName).Hash
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    $sum = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($inside -join "`n"))
    $offer.version = (($sum | ForEach-Object { $_.ToString('x2') }) -join '').Substring(0, 16)
    $zip = "dist\packages\$($offer.name).zip"
    New-Item -ItemType Directory "$staged\zip-$($offer.name)" | Out-Null
    Move-Item $folder "$staged\zip-$($offer.name)\$($offer.name)"
    Compress-Archive "$staged\zip-$($offer.name)\$($offer.name)" $zip -Force
    Move-Item "$staged\zip-$($offer.name)\$($offer.name)" $folder
    [IO.File]::WriteAllText("$PSScriptRoot\$folder\version.txt", "$($offer.version)`n$($offer.title)`n$($offer.language)`n") # as the program writes it
    $list += '', "[$($offer.name)]", "title = $($offer.title)", "about = $($offer.about)", "language = $($offer.language)",
        "version = $($offer.version)", "size = $((Get-Item $zip).Length)",
        "sha256 = $((Get-FileHash $zip).Hash.ToLower())", "list = $(Get-ListHash $zip)", "program = $version"
    if ($offer.needs) { $list += "needs = $($offer.needs)" }
}
[IO.File]::WriteAllText("$PSScriptRoot\dist\packages\packages.txt", ($list -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))

# Update the copy to use here, with all packages, all but the player's own alerts.
$app = 'dist\StarParable'
$running = Get-Process StarParable -ErrorAction SilentlyContinue
if ($running.Path -contains "$PSScriptRoot\$app\StarParable.exe") {
    # Windows cannot replace a program while it runs.
    Write-Warning "$app is still the old version, because it is running. Close it and run this again."
} else {
    New-Item -ItemType Directory "$app\my-alerts" -Force | Out-Null
    Copy-Item "$package\my-alerts\README.txt" "$app\my-alerts"
    # Only touches what changed: a sound that is open in a player must not stop the rest.
    robocopy $package $app /MIR /XD my-alerts packages /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
    $leftovers = $LASTEXITCODE
    robocopy $staged "$app\packages" /MIR /XD 'zip-*' /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
    if ([Math]::Max($leftovers, $LASTEXITCODE) -ge 8) {
        Write-Warning "$app is incomplete: a file in it is in use. Close what uses it and run this again."
    }
    $global:LASTEXITCODE = 0 # robocopy counts with it, so 1 is fine
}
Compress-Archive $package 'dist\StarParable.zip' -Force

foreach ($zip in Get-Item 'dist\StarParable.zip', 'dist\packages\*.zip') {
    "{0}  {1:N1} MB" -f $zip.FullName, ($zip.Length / 1e6)
}
"The program is {0:N0} KB" -f ($bytes.Length / 1e3)
"Built with $(rustc --version)"
"SHA-256 of StarParable.exe: $((Get-FileHash $exe).Hash)"
