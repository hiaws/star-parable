# Tests and builds the program, and packs dist\HelmetAlert.zip.
#
#   powershell -ExecutionPolicy Bypass -File build.ps1
#
# It downloads nothing and changes nothing outside this folder, apart from short-lived
# test files in your temp folder.

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Windows cannot replace a program while it runs.
$running = Get-Process HelmetAlert -ErrorAction SilentlyContinue
if ($running.Path -contains "$PSScriptRoot\dist\HelmetAlert\HelmetAlert.exe") {
    throw 'Close the Helmet Alert that runs from the dist folder first.'
}

cargo test --locked --quiet
if ($LASTEXITCODE -ne 0) { throw 'The tests failed.' }
cargo build --release --locked --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$exe = 'target\x86_64-pc-windows-msvc\release\HelmetAlert.exe'

# A build must not tell others who built it.
$bytes = [IO.File]::ReadAllBytes("$PSScriptRoot\$exe")
foreach ($encoding in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
    $found = $encoding.GetString($bytes).IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase)
    if ($found -ge 0) { throw "Not packed: the path of your user folder is in $exe" }
}

$app = 'dist\HelmetAlert'
if (Test-Path $app) { Remove-Item $app -Recurse -Force }
New-Item -ItemType Directory $app | Out-Null
Copy-Item $exe $app
Copy-Item player-readme.txt "$app\README.txt"
Copy-Item voice, licenses $app -Recurse
Compress-Archive $app dist\HelmetAlert.zip -Force

$zip = Get-Item dist\HelmetAlert.zip
"{0}  {1:N1} MB, the program is {2:N0} KB" -f $zip.FullName, ($zip.Length / 1e6), ($bytes.Length / 1e3)
"Built with $(rustc --version)"
"SHA-256 of HelmetAlert.exe: $((Get-FileHash $exe).Hash)"
