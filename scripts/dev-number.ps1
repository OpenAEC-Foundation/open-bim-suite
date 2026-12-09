# The number of the next dev build: the year, the ISO week and how many dev builds that week has
# had, this one included (2026.50.1, 2026.50.2, ...), with "dev" after it. It is counted in
# target/dev/build-number.json, which no release reads. A dev build takes its number from the
# environment while it is built:
#
#   $env:O3V_DEV_BUILD = & scripts/dev-number.ps1; cargo viewer-lld
$projectRoot = Split-Path -Parent $PSScriptRoot
$folder = Join-Path $projectRoot 'target/dev'
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$file = Join-Path $folder 'build-number.json'
$today = Get-Date
$calendar = [System.Globalization.CultureInfo]::InvariantCulture.Calendar
# the ISO week: that of the Thursday of this week
$thursday = $today.AddDays(3 - (([int]$today.DayOfWeek + 6) % 7))
$week = $calendar.GetWeekOfYear($thursday, [System.Globalization.CalendarWeekRule]::FirstFourDayWeek, [DayOfWeek]::Monday)
$key = "$($thursday.Year).$week"
$count = 0
if (Test-Path -LiteralPath $file) {
    try {
        $kept = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
        if ($kept.week -eq $key) { $count = [int]$kept.count }
    } catch {}
}
$count += 1
@{ week = $key; count = $count } | ConvertTo-Json | Set-Content -LiteralPath $file -Encoding utf8
"$key.$count dev"
