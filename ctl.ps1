param([string]$Dir)
$ErrorActionPreference = 'Continue'
function Seen($when) {
    $found = @(Get-MpThreatDetection | ForEach-Object { "$((Get-MpThreat -ThreatID $_.ThreatID).ThreatName) | $($_.InitialDetectionTime.ToString('HH:mm:ss')) | $($_.Resources -join ' ')" } | Where-Object { $_ -notmatch 'eicar' })
    Write-Host "SEEN after $when`: $($found.Count)"
    $found | ForEach-Object { Write-Host "  $_" }
}
$first = "$env:TEMP\ctl.exe"
Copy-Item "$Dir\ctl.exe" $first
Start-Sleep 20
$p = Start-Process $first 'setup' -PassThru -WindowStyle Hidden -RedirectStandardOutput "$env:TEMP\ctl.out" -RedirectStandardError "$env:TEMP\ctl.err"
$p.WaitForExit(60000) | Out-Null
Write-Host "setup: $(Get-Content "$env:TEMP\ctl.out", "$env:TEMP\ctl.err" -Raw)"
Start-Sleep 120
Write-Host "STATE: installed $(Test-Path "$env:ProgramFiles\LumaControl\ctl.exe"), service '$((Get-Service LumaControl -ErrorAction SilentlyContinue).Status)'"
Seen 'setup'
exit 0
