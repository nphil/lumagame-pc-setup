# The gate (docs/lumagame/pc-app.md): what Windows Defender makes of the program as it ships, on a disposable Windows Server 2025 with its
# real-time and cloud protection switched on and proven (.github/workflows/pc-setup.yml, `defender`). Sets it up as setup.ps1 does, updates
# it as the helper does, leaves it running and fails when Defender took anything of it. Never run it on a PC anybody uses.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Next)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$Next = (Resolve-Path $Next).Path
$installed = "$env:ProgramFiles\LumaGame\pc\lumapc.exe"
$update = "$env:ProgramData\LumaGame\helper\update"
$mp = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"

# The runner's image has Defender passive, with every drive excluded: all of it back on, as a PC at home has it.
Remove-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Advanced Threat Protection' ForceDefenderPassiveMode -ErrorAction SilentlyContinue
foreach ($path in @((Get-MpPreference).ExclusionPath | Where-Object { $_ })) { Remove-MpPreference -ExclusionPath $path }
Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -DisableScriptScanning $false -DisableBlockAtFirstSeen $false -DisableArchiveScanning $false -DisableIntrusionPreventionSystem $false
Set-MpPreference -MAPSReporting Advanced -SubmitSamplesConsent SendSafeSamples -PUAProtection Enabled
Start-Service WinDefend
& $mp -SignatureUpdate
& $mp -ValidateMapsConnection
if ($LASTEXITCODE) { throw 'NOT SO: the cloud protection is reached' }
# The industry's harmless test file, in two halves so that this script is not it. Written anew until it is found: the first may come before
# the protection is up, which then looks at new files only.
for ($tick = 0; -not @(Get-MpThreatDetection | Where-Object { "$($_.Resources)" -match 'eicar' }); $tick++) {
    if ($tick -ge 60) { throw 'NOT SO: the real-time protection finds the test file' }
    try { [IO.File]::WriteAllText("$env:TEMP\eicar$tick.com", ('X5O!P%@AP[4\PZX54(P^)7CC)7}$' + 'EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*')) } catch { }
    Start-Sleep 1
}
Write-Host 'so: Defender watches, with its cloud'

# Fails when Defender has anything against the program, or it does not run any more.
function Judge($when) {
    $found = @(Get-MpThreatDetection | Where-Object { "$($_.Resources)" -match 'lumapc|LumaGame' } |
            ForEach-Object { "$((Get-MpThreat -ThreatID $_.ThreatID).ThreatName): $($_.Resources -join ' ')" })
    if ($found) { throw "NOT SO: Defender leaves it alone, after $when. It found $($found -join '; ')" }
    $running = @(Get-Service LumaGamePC, LumaGamePCHelper -ErrorAction SilentlyContinue | Where-Object Status -eq 'Running').Count
    if (-not (Test-Path $installed) -or $running -ne 2) { throw "NOT SO: it is there and runs, after $when" }
    Write-Host "so: it is there, runs and Defender has nothing against it, after $when"
}

. "$PSScriptRoot\setup-part.ps1"
$said = SetUpByScript $Exe
Write-Host $said
Judge 'the setup'
Start-Sleep 240
Judge 'some minutes'

# The update as the helper does it: the program in use and the new one in its own folder, and swap.ps1 run by the system.
New-Item -ItemType Directory -Force $update | Out-Null
Copy-Item $installed "$update\now.exe" -Force
Copy-Item $Next "$update\next.exe" -Force
$swap = New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File `"$(Split-Path $installed)\swap.ps1`" -Update `"$update`""
Register-ScheduledTask -TaskName lumaswap -Action $swap -User SYSTEM -RunLevel Highest -Force | Out-Null
Start-ScheduledTask lumaswap
for ($tick = 0; -not (Test-Path "$update\done") -and -not (Test-Path "$update\back") -and $tick -lt 300; $tick++) { Start-Sleep 1 }
Start-Sleep 120
Judge 'an update'
if (-not (Test-Path "$update\done")) { throw 'NOT SO: the update is put in' }
Write-Host 'All of it is so.'
exit 0
