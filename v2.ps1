# One measured install and update the new way: setup.ps1 puts the app in, the helper starts swap.ps1 for the update.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Next)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path; $Next = (Resolve-Path $Next).Path
function Seen($when) {
    $found = @(Get-MpThreatDetection | ForEach-Object { "$((Get-MpThreat -ThreatID $_.ThreatID).ThreatName) | $($_.InitialDetectionTime.ToString('HH:mm:ss')) | $($_.Resources -join ' ')" } | Where-Object { $_ -notmatch 'eicar' })
    $running = @(Get-Service LumaGamePC, LumaGamePCHelper -ErrorAction SilentlyContinue | Where-Object Status -eq 'Running').Count
    Write-Host "RESULT after $when`: detections $($found.Count), running $running, installed $(Test-Path "$env:ProgramFiles\LumaGame\pc\lumapc.exe")"
    $found | ForEach-Object { Write-Host "  $_" }
}
. "$PSScriptRoot\game\pc\app\setup-part.ps1"
Write-Host (SetUpByScript $Exe)
Seen 'setup'
Start-Sleep 240
Seen 'minutes'
$update = "$env:ProgramData\LumaGame\helper\update"
New-Item -ItemType Directory -Force $update | Out-Null
Copy-Item "$env:ProgramFiles\LumaGame\pc\lumapc.exe" "$update\now.exe" -Force
Copy-Item $Next "$update\next.exe" -Force
[IO.File]::WriteAllText("$update\measure", '')
Restart-Service LumaGamePCHelper -Force
Start-Service LumaGamePC
for ($t = 0; -not (Test-Path "$update\done") -and -not (Test-Path "$update\back") -and $t -lt 240; $t++) { Start-Sleep 1 }
Write-Host "update word: done $(Test-Path "$update\done"), back $(Test-Path "$update\back") $(Get-Content "$update\back" -Raw -ErrorAction SilentlyContinue)"
$now = (Get-FileHash "$env:ProgramFiles\LumaGame\pc\lumapc.exe" -ErrorAction SilentlyContinue).Hash
Write-Host "installed is the new one: $($now -eq (Get-FileHash $Next).Hash)"
Start-Sleep 120
Seen 'update'
exit 0
