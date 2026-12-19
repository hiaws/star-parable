# Makes recordings fit ours: cuts off silence at both ends, makes them as loud as the
# narrator's lines (-18 LUFS), and saves them as .wav files. Needs ffmpeg.
#
#   powershell -ExecutionPolicy Bypass -File tools\prepare-recordings.ps1 -From "C:\my recordings" -To my-alerts\suffocation\butler
#
# Files in -From stay as they are. Files with the same name in -To are replaced.

param(
    [Parameter(Mandatory)] [string] $From,
    [Parameter(Mandatory)] [string] $To
)

if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    throw 'ffmpeg was not found. Install it with "winget install Gyan.FFmpeg" and open a new terminal.'
}
$types = '.mp3', '.wav', '.flac', '.ogg', '.opus', '.m4a'
$files = Get-ChildItem -LiteralPath $From -File -ErrorAction Stop | Where-Object { $types -contains $_.Extension }
if (-not $files) { throw "There are no recordings in $From" }
$target = (New-Item -ItemType Directory -Force $To -ErrorAction Stop).FullName
if ($target -eq (Get-Item -LiteralPath $From).FullName.TrimEnd('\')) { throw '-From and -To must be different folders.' }

# What ffmpeg says about a file: its loudness in LUFS, and its length in seconds.
function Measure-Sound($file) {
    $text = (& ffmpeg -hide_banner -nostdin -i $file -af ebur128 -f null - 2>&1 | ForEach-Object { "$_" }) -join "`n"
    $loudness = [regex]::Matches($text, 'I:\s+(-?[\d.]+) LUFS')
    $time = [regex]::Matches($text, 'time=(\d+):(\d+):([\d.]+)')
    if (-not $loudness.Count -or -not $time.Count) { return $null }
    $last = $time[$time.Count - 1].Groups
    [pscustomobject]@{
        Loudness = [double] $loudness[$loudness.Count - 1].Groups[1].Value
        Seconds  = 60 * [double] $last[2].Value + [double] $last[3].Value
    }
}

$start = 'silenceremove=start_periods=1:start_threshold=-50dB:start_silence='
$trim = "${start}0.03,areverse,${start}0.1,areverse"
$failed = 0
foreach ($file in $files) {
    $before = Measure-Sound $file.FullName
    $wav = Join-Path $target ($file.BaseName + '.wav')
    if ($before -and $before.Loudness -gt -70) {
        # Written this way, the number has a point and not a comma in every language.
        $gain = (-18 - $before.Loudness).ToString([Globalization.CultureInfo]::InvariantCulture)
        & ffmpeg -v error -nostdin -y -i $file.FullName -af "$trim,volume=${gain}dB,alimiter=limit=0.84:level=false" `
            -ar 24000 -ac 1 -c:a pcm_s16le -map_metadata -1 $wav
        $after = if ($LASTEXITCODE -eq 0) { Measure-Sound $wav }
    } else {
        $after = $null
    }
    if ($after) {
        '{0,-24} {1,5:N1} seconds  {2,6:N1} LUFS' -f $file.BaseName, $after.Seconds, $after.Loudness
    } else {
        Write-Warning "$($file.Name) could not be converted, or is silent."
        $failed++
    }
}
"$($files.Count - $failed) of $($files.Count) recordings are in $target"
if ($failed) { exit 1 }
