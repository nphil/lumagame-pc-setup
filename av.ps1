# What Windows Defender makes of a build, on a disposable Windows: `enable` turns its real-time and cloud protection on and proves that they
# work, `try` writes, starts, sets up and updates the program and says what was taken.
param([string]$Step, [string]$Dir)
$ErrorActionPreference = 'Continue'
$mp = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
function Status { Get-MpComputerStatus | Format-List AMRunningMode, AntivirusEnabled, RealTimeProtectionEnabled, BehaviorMonitorEnabled, IoavProtectionEnabled, OnAccessProtectionEnabled, IsTamperProtected, AMProductVersion, AMEngineVersion, AntivirusSignatureVersion | Out-String | Write-Host }
function Prefs { Get-MpPreference | Format-List DisableRealtimeMonitoring, DisableBehaviorMonitoring, DisableIOAVProtection, DisableBlockAtFirstSeen, MAPSReporting, SubmitSamplesConsent, CloudBlockLevel, PUAProtection, ExclusionPath, ExclusionProcess | Out-String | Write-Host }
function Seen($when) {
    $found = @(Get-MpThreatDetection | ForEach-Object { "$((Get-MpThreat -ThreatID $_.ThreatID).ThreatName) | $($_.InitialDetectionTime.ToString('HH:mm:ss')) | $($_.Resources -join ' ')" })
    Write-Host "SEEN after $when`: $($found.Count)"
    $found | ForEach-Object { Write-Host "  $_" }
}
if ($Step -eq 'enable') {
    Status; Prefs
    foreach ($key in 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Advanced Threat Protection', 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender') {
        if (Test-Path $key) { Write-Host "policy: $key"; Get-ItemProperty $key | Out-String | Write-Host; Get-ChildItem -Recurse $key | Out-String | Write-Host }
    }
    Remove-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Advanced Threat Protection' ForceDefenderPassiveMode -ErrorAction SilentlyContinue
    foreach ($path in @((Get-MpPreference).ExclusionPath | Where-Object { $_ })) { Remove-MpPreference -ExclusionPath $path }
    foreach ($path in @((Get-MpPreference).ExclusionProcess | Where-Object { $_ })) { Remove-MpPreference -ExclusionProcess $path }
    Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -DisableScriptScanning $false -DisableBlockAtFirstSeen $false -DisableArchiveScanning $false -DisableIntrusionPreventionSystem $false
    Set-MpPreference -MAPSReporting Advanced -SubmitSamplesConsent SendSafeSamples -PUAProtection Enabled
    Start-Service WinDefend
    & $mp -SignatureUpdate | Write-Host
    & $mp -ValidateMapsConnection | Write-Host
    Start-Sleep 10
    Status; Prefs
    # The industry's harmless test file, in two halves so that this script is not it.
    try { [IO.File]::WriteAllText("$env:TEMP\eicar.com", ('X5O!P%@AP[4\PZX54(P^)7CC)7}$' + 'EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*')) } catch { Write-Host "EICAR could not be written: $($_.Exception.Message)" }
    Start-Sleep 20
    Write-Host "EICAR is still there: $(Test-Path "$env:TEMP\eicar.com")"
    Seen 'EICAR'
    exit 0
}

$installed = "$env:ProgramFiles\LumaGame\pc\lumapc.exe"
$update = "$env:ProgramData\LumaGame\helper\update"
function State($when, $file) {
    $services = (Get-Service LumaGamePC, LumaGamePCHelper -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name)=$($_.Status)" }) -join ' '
    Write-Host "STATE after $when`: file $(Test-Path $file), installed $(Test-Path $installed), services '$services'"
    Seen $when
}
$before = @(Get-MpThreatDetection).Count
Write-Host "detections before: $before"
$first = "$env:TEMP\lumapc.exe"
Copy-Item "$Dir\first.exe" $first
Start-Sleep 30
State 'written' $first
$p = Start-Process $first 'nothing' -PassThru -WindowStyle Hidden; $p.WaitForExit(30000) | Out-Null
Start-Sleep 30
State 'started' $first
$p = Start-Process $first 'setup' -PassThru -WindowStyle Hidden -RedirectStandardError "$env:TEMP\setup.txt" -RedirectStandardOutput "$env:TEMP\setup.out"
$p.WaitForExit(120000) | Out-Null
Write-Host "setup ended with $($p.ExitCode): $(Get-Content "$env:TEMP\setup.out", "$env:TEMP\setup.txt" -Raw)"
Start-Sleep 150
State 'setup and some minutes' $installed
# The update as the helper does it: the program in use and the new one in its own folder, run by the system.
New-Item -ItemType Directory -Force $update | Out-Null
Copy-Item $installed "$update\now.exe"
Copy-Item "$Dir\next.exe" "$update\next.exe"
Start-Sleep 5
$action = New-ScheduledTaskAction -Execute "$update\now.exe" -Argument 'put'
Register-ScheduledTask -TaskName lumaput -Action $action -User SYSTEM -RunLevel Highest -Force | Out-Null
Start-ScheduledTask lumaput
Start-Sleep 360
Write-Host "put ended with $((Get-ScheduledTaskInfo lumaput).LastTaskResult); left: $((Get-ChildItem $update -ErrorAction SilentlyContinue | ForEach-Object Name) -join ' ')"
State 'update and some minutes' $installed
Write-Host "the installed one is the new one: $((Get-FileHash $installed -ErrorAction SilentlyContinue).Hash -eq (Get-FileHash "$Dir\next.exe" -ErrorAction SilentlyContinue).Hash)"
Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Windows Defender/Operational'; Id = 1006, 1015, 1116, 1117, 1119 } -ErrorAction SilentlyContinue | Select-Object -First 20 |
    ForEach-Object { Write-Host "EVENT $($_.Id) $($_.TimeCreated.ToString('HH:mm:ss')): $(($_.Message -split "`n" | Where-Object { $_ -match 'Name:|Path:|Detection|Action|Type|Source|Origin' }) -join ' | ')" }
exit 0
