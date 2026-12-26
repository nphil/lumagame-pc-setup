# Sets a Windows 11 PC up as LumaGame's gaming PC (docs/lumagame/pc-setup.md). In an administrator PowerShell on that PC:
#   irm https://forge.invalid/pc/setup.ps1 | iex
# Each part looks first and changes only what is not right yet, so it can be run again at any time. To look and change nothing:
#   & ([scriptblock]::Create((irm https://forge.invalid/pc/setup.ps1))) -Check
# Games without a store come from the folder in $env:GAMES_FOLDER; $env:GAMES_ONLY names the ones to list, when not all of them.
# -RemoveApp only takes the PC app (docs/lumagame/pc-app.md) away again.
# $env:FRAME_GENERATION = 'on' gives Nvidia's frame generation to games on an RTX 20 or 30, by a mod Nvidia has no part in (frames.cs); 'off' takes
# it away again. Longshot gets Nvidia's files for it from Nvidia, under the licences in that download, which 'on' accepts. All three are remembered.
# The account games run in gets a lighter Windows, without the desktop (docs/lumagame/light-game-mode.md); $env:LIGHT_GAMING = 'off' gives it the
# usual one back and 'on' takes it away again. That is remembered too.
param([switch]$Check, [switch]$RemoveApp, [string]$Name = 'Game', [securestring]$Password, [string]$Games = $env:GAMES_FOLDER,
    [string[]]$Only = @($env:GAMES_ONLY -split ';' | Where-Object { $_ }), [string]$Frames = $env:FRAME_GENERATION, [string]$Light = $env:LIGHT_GAMING,
    [string]$From = 'https://forge.invalid/pc')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # its bar makes a download many times slower

$setup = 'https://git.unom.io/unom/punktfunk/releases/download/v0.49.0/punktfunk-host-setup-0.49.0.exe'
$setupHash = 'c98f91b60a5479f98455f3c1d93fe748749ad754116ad3ec89083720614e5b62'
$unlocker = 'https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.8.1/MFGUnlocker-v1.8.1.zip'
$unlockerHash = '9e2173a119684b0352f3390cd762905239ffcc23ad52b1011949700c5d1e8fa7'
# The Streamline that Longshot 4.3 is made for: its runtimes.rs takes the same files, with these hashes and under these names.
$streamline = 'https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip'
$streamlineFiles = @{
    'sl.interposer.dll' = 'b1d7395aebd7b9722841d64dcf7433680020b6a8e421f851c16d5ba0c2182edf'
    'sl.common.dll' = '38eea3b4209afc455636ea372b5933d65fcc13becec6c84d101dcfc4d8648f75'
    'sl.dlss_g.dll' = '3ed9538df724993bea8a050195a6a78b9c8c8a566d5b05ade477aab3c390e90f'
    'sl.reflex.dll' = '443577e869352436ff7ec8f4d9c90418d3e95368436ce219261e0f4f07a38122'
    'sl.pcl.dll' = '5698c38e722318681f215c9fe68e45b9bedd51378acc699d8eee26e961e57770'
    'nvngx_dlssg.dll' = '8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7'
    'NvLowLatencyVk.dll' = '2a77dc3e1c724b7eea5755be0ae7423752e79a2459fae72181a9f00e3507e5d6'
    'LICENSE-NVIDIA-STREAMLINE.txt' = '7b6f23e7d6f3ad6292f9308d2b42cdc3d82ae4e9b2abb55f230279d83bedd43d'
    'LICENSE-NVIDIA-DLSS-FG.txt' = '3027f23ca5a46dd9cb8183fbd522983a86f64d7daac5982912bf9f214671f294'
    'LICENSE-NVIDIA-REFLEX.txt' = 'ebf83c07fb3b2939908c3795d887afde3161c89a28ba391724efc784ce1bdabe'
}
$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
$policies = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
$script:wrong = @()

function Say($mark, $text) { Write-Host ('  {0,-6} {1}' -f $mark, $text) }

# One thing that has to be so: looked at, put right, looked at again. What goes wrong in one part does not stop the others.
function Part($text, [scriptblock]$Right, [scriptblock]$Fix) {
    $script:why = ''
    $so = { try { [bool](& $Right) } catch { $script:why = " ($($_.Exception.Message))"; $false } }
    if (& $so) { Say 'ok' $text; return }
    if ($Check) { Say 'to do' $text; return }
    try { & $Fix } catch { $script:why = " ($($_.Exception.Message))" }
    if (& $so) { Say 'done' $text } else { Say 'NOT' "$text$($script:why)"; $script:wrong += $text }
}

function Value($key, $name) { (Get-ItemProperty -Path $key -Name $name -ErrorAction SilentlyContinue).$name }
function Number($text, $key, $name, $value) {
    Part $text { (Value $key $name) -eq $value } {
        if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
        Set-ItemProperty -Path $key -Name $name -Type DWord -Value $value
    }
}

# --- LumaGame on the PC: what puts it in and takes it away ----------------------------------------------------------------------

# This script does it and not the program itself: the program only ever runs as what it was registered for.
$app = "$env:ProgramFiles\LumaGame\pc\lumapc.exe"
$menu = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\LumaGame.lnk"
function Test-App { (Test-Path $app) -and @(Get-Service LumaGamePC, LumaGamePCHelper -ErrorAction SilentlyContinue | Where-Object Status -eq 'Running').Count -eq 2 }
# What a virus scanner distrusts it takes away seconds after that first ran, services and all. Its name for it, where Defender did.
function Get-Taken($since) {
    Get-MpThreatDetection -ErrorAction SilentlyContinue | Where-Object { $_.LastThreatStatusChangeTime -ge $since -and "$($_.Resources)" -match 'lumapc|LumaGamePC' } |
        ForEach-Object { (Get-MpThreat -ThreatID $_.ThreatID -ErrorAction SilentlyContinue).ThreatName } | Select-Object -First 1
}
function Remove-App {
    foreach ($service in 'LumaGamePC', 'LumaGamePCHelper') {
        if (Get-Service $service -ErrorAction SilentlyContinue) { Stop-Service $service -Force -ErrorAction SilentlyContinue; sc.exe delete $service | Out-Null }
    }
    Remove-NetFirewallRule -DisplayName 'LumaGame PC', 'LumaGame PC TV' -ErrorAction SilentlyContinue
    Remove-Item $menu -Force -ErrorAction SilentlyContinue
    for ($try = 0; (Test-Path (Split-Path $app)) -and $try -lt 50; $try++) { Remove-Item (Split-Path $app) -Recurse -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 200 }
}
function Do-Tool { param($tool) $said = & $tool @args; if ($LASTEXITCODE) { throw "$tool $args failed: $said" } }
# The two services with their accounts and rights, and the firewall's rules. swap.ps1 gets the same words, for when a scanner took them.
function Register-App {
    # The helper first: the other service runs as an account that exists once its service does.
    if (-not (Get-Service LumaGamePCHelper -ErrorAction SilentlyContinue)) {
        New-Service LumaGamePCHelper -BinaryPathName "`"$app`" helper" -DisplayName 'LumaGame PC (helper)' -StartupType Automatic | Out-Null
    }
    if (-not (Get-Service LumaGamePC -ErrorAction SilentlyContinue)) {
        New-Service LumaGamePC -BinaryPathName "`"$app`" service" -DisplayName 'LumaGame PC' -StartupType Automatic -DependsOn LumaGamePCHelper | Out-Null
    }
    Do-Tool sc.exe config LumaGamePC obj= 'NT SERVICE\LumaGamePC'
    Do-Tool sc.exe sidtype LumaGamePC unrestricted
    Do-Tool sc.exe privs LumaGamePC SeChangeNotifyPrivilege
    foreach ($service in 'LumaGamePC', 'LumaGamePCHelper') { Do-Tool sc.exe failure $service reset= 86400 actions= restart/5000/restart/30000/restart/60000 }
    foreach ($door in @(@('LumaGame PC', 47700), @('LumaGame PC TV', 47701))) {
        Remove-NetFirewallRule -DisplayName $door[0] -ErrorAction SilentlyContinue
        New-NetFirewallRule -DisplayName $door[0] -Direction Inbound -Action Allow -Protocol TCP -LocalPort $door[1] -Profile Private -RemoteAddress LocalSubnet -Program $app | Out-Null
    }
}
# The program in place, registered, its folders and who may touch them, and the step that puts an update in. Running it again puts all of it right.
function Install-App($file) {
    # A folder or file of the app, not a link somebody put in its place to have this write elsewhere.
    function Plain($path, $kind) {
        $found = Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        if ($found -and ($found.Attributes -band [IO.FileAttributes]::ReparsePoint -or $found.PSIsContainer -ne ($kind -eq 'folder'))) { throw "$path is not a plain $kind. Remove it first." }
        [bool]$found
    }
    foreach ($service in 'LumaGamePC', 'LumaGamePCHelper') {
        if (Get-Service $service -ErrorAction SilentlyContinue) { Stop-Service $service -Force }
    }
    $folder = Split-Path $app
    New-Item -ItemType Directory -Force $folder | Out-Null
    # A service says it has stopped a moment before its process has let go of the program.
    for ($try = 0; ; $try++) { try { Copy-Item $file $app -Force; break } catch { if ($try -ge 50) { throw }; Start-Sleep -Milliseconds 200 } }
    $swap = @'
# Run by the app's helper, as the system (docs/lumagame/pc-app.md): puts the new program, next.exe in -Update, in the place of the one
# beside this script, watches it for a minute and puts the one before, now.exe, back when the new one does not come up or does not
# stay. What it leaves in -Update, `done` or `back`, tells the helper that runs then how it went.
param([Parameter(Mandatory)][string]$Update)
$ErrorActionPreference = 'Stop'
$app = "$PSScriptRoot\lumapc.exe"
# --- registration ---
$services = 'LumaGamePC', 'LumaGamePCHelper'
function Put($from) {
    foreach ($service in $services) { Stop-Service $service -Force -ErrorAction SilentlyContinue }
    # A service says it has stopped a moment before its process has let go of the program.
    for ($try = 0; ; $try++) { try { Copy-Item "$Update\$from" $app -Force; return } catch { if ($try -ge 50) { throw }; Start-Sleep -Milliseconds 200 } }
}
function Start-App { Start-Service LumaGamePCHelper; Start-Service LumaGamePC }
function Test-Up {
    (Test-Path $app) -and @(Get-Service $services -ErrorAction SilentlyContinue | Where-Object Status -eq 'Running').Count -eq 2 -and
        [bool](Get-NetTCPConnection -LocalPort 47700 -State Listen -ErrorAction SilentlyContinue)
}
$good = $false
try {
    Put 'next.exe'
    Start-App
    for ($tick = 0; -not (Test-Up) -and $tick -lt 60; $tick++) { Start-Sleep -Milliseconds 500 }
    # What a scanner distrusts it takes away soon after it first ran, so a start alone is not enough.
    for ($tick = 0; (Test-Up) -and $tick -lt 30; $tick++) { Start-Sleep 2 }
    $good = $tick -ge 30
} catch { }
if ($good) { [IO.File]::WriteAllText("$Update\done", ''); return }
$why = ''
if (-not (Test-Path $app) -or -not (Test-Path "$Update\next.exe")) { $why = 'Windows took the new version away, so the one before is back. Protection history in Windows Security says why.' }
# Whatever takes it may still be at it.
Start-Sleep 5
Put 'now.exe'
Register-App
# Before the start: the helper that comes up reads it.
[IO.File]::WriteAllText("$Update\back", $why)
Start-App
'@
    $registration = "function Do-Tool {${function:Do-Tool}}`nfunction Register-App {${function:Register-App}}"
    [IO.File]::WriteAllText("$folder\swap.ps1", $swap.Replace('# --- registration ---', $registration))
    Register-App

    $system, $admins, $users = '*S-1-5-18', '*S-1-5-32-544', '*S-1-5-32-545'
    $account = '*' + (New-Object Security.Principal.NTAccount 'NT SERVICE\LumaGamePC').Translate([Security.Principal.SecurityIdentifier]).Value
    # Makes $path the administrators' and lets only those named at it.
    function Permit($path, [string[]]$may, [switch]$All) {
        if ($All) {
            Do-Tool icacls.exe $path /setowner $admins /t /l /q
            Do-Tool icacls.exe $path /reset /t /l /q
        } else { Do-Tool icacls.exe $path /setowner $admins /l /q }
        $grants = $may | ForEach-Object { $who, $what = $_ -split '='; "${who}:(OI)(CI)$what" }
        Do-Tool icacls.exe $path /inheritance:r /grant:r @grants /q
    }
    $data = "$env:ProgramData\LumaGame"
    $pc, $helper = "$data\pc", "$data\helper"
    if (-not (Plain $data 'folder')) { New-Item -ItemType Directory $data | Out-Null }
    # The games' programs are there too, which every account may read and not change.
    Permit $data "$system=F", "$admins=F", "$users=RX"
    foreach ($path in $pc, $helper) { if (-not (Plain $path 'folder')) { New-Item -ItemType Directory $path | Out-Null } }
    # The certificate's key is the service's alone. An administrator has to take it to be allowed to set its permissions, and set
    # those before its owner can be changed like that of everything else.
    $key = "$pc\key.pem"
    $kept = Plain $key 'file'
    if ($kept) {
        Do-Tool takeown.exe /f $key /a
        Do-Tool icacls.exe $key /reset /l /q
    }
    Permit $pc "$system=F", "$admins=F", "$account=F" -All
    Permit $helper "$system=F", "$admins=F", "$account=RX" -All
    if ($kept) { Do-Tool icacls.exe $key /inheritance:r /grant:r "${account}:F" /q }
    # Who may ask for the first window's code, besides the administrators.
    $me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    if ($me -ne 'S-1-5-18' -or -not (Test-Path "$helper\owner.txt")) { [IO.File]::WriteAllText("$helper\owner.txt", $me) }

    Start-Service LumaGamePCHelper
    Start-Service LumaGamePC
}
if ($RemoveApp) {
    Remove-App
    Say 'done' "LumaGame on the PC is removed; what it kept stays in $env:ProgramData\LumaGame\pc"
    return
}

# A setting of Nvidia's driver for all programs, as its control panel has it; nothing while the driver's own default holds.
function Get-DriverSetting($id) { Use-Driver; [LumaNvidia]::Global($id, $null) }
function Set-DriverSetting($id, $value) { Use-Driver; [LumaNvidia]::Global($id, $value) | Out-Null }
function Use-Driver {
    if ('LumaNvidia' -as [type]) { return }
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class LumaNvidia {
    [DllImport("nvapi64.dll", CallingConvention = CallingConvention.Cdecl)] static extern IntPtr nvapi_QueryInterface(uint id);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Plain();
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Open(out IntPtr session);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int With(IntPtr session);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Find(IntPtr session, out IntPtr profile);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Get(IntPtr session, IntPtr profile, uint id, byte[] setting);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Set(IntPtr session, IntPtr profile, byte[] setting);
    static T Function<T>(uint id) { return (T)(object)Marshal.GetDelegateForFunctionPointer(nvapi_QueryInterface(id), typeof(T)); }
    static void Must(int answer) { if (answer != 0) throw new Exception("Nvidia's driver answered " + answer); }
    // NVDRS_SETTING, version 1: the setting's number is at 4100, its value at 8220.
    static byte[] New() { var setting = new byte[12320]; BitConverter.GetBytes(1 << 16 | setting.Length).CopyTo(setting, 0); return setting; }
    public static uint? Global(uint id, uint? value) {
        IntPtr session, profile;
        Must(Function<Plain>(0x0150e828)());
        Must(Function<Open>(0x0694d52e)(out session));
        try {
            Must(Function<With>(0x375dbd6b)(session));
            Must(Function<Find>(0x617bff9f)(session, out profile));
            var setting = New();
            if (value != null) {
                BitConverter.GetBytes(id).CopyTo(setting, 4100);
                BitConverter.GetBytes(value.Value).CopyTo(setting, 8220);
                Must(Function<Set>(0x577dd202)(session, profile, setting));
                Must(Function<With>(0xfcbc7e14)(session));
                setting = New();
            }
            int answer = Function<Get>(0x73bf8338)(session, profile, id, setting);
            if (answer == -160) return null;   // not set
            Must(answer);
            return BitConverter.ToUInt32(setting, 8220);
        } finally { Function<With>(0xdad9cff8)(session); }
    }
}
'@
}

# Windows keeps the password for its automatic sign-in as an LSA secret, readable by the system only; the registry value of the same
# name would show it to every account.
function Save-SignInPassword($plain) {
    if (-not ('LumaLsa' -as [type])) {
        Add-Type -TypeDefinition @'
using System; using System.ComponentModel; using System.Runtime.InteropServices;
public static class LumaLsa {
    [StructLayout(LayoutKind.Sequential)] struct Text { public ushort Length, Room; public IntPtr At; }
    [StructLayout(LayoutKind.Sequential)] struct Attributes { public int Length; public IntPtr Root, Name; public uint Flags; public IntPtr Security, Quality; }
    [DllImport("advapi32.dll")] static extern uint LsaOpenPolicy(IntPtr system, ref Attributes attributes, uint access, out IntPtr policy);
    [DllImport("advapi32.dll")] static extern uint LsaStorePrivateData(IntPtr policy, ref Text key, ref Text data);
    [DllImport("advapi32.dll")] static extern uint LsaClose(IntPtr policy);
    [DllImport("advapi32.dll")] static extern int LsaNtStatusToWinError(uint status);
    static Text Make(string s) { return new Text { At = Marshal.StringToHGlobalUni(s), Length = (ushort)(s.Length * 2), Room = (ushort)(s.Length * 2 + 2) }; }
    public static void Store(string name, string value) {
        var attributes = new Attributes { Length = Marshal.SizeOf(typeof(Attributes)) };
        IntPtr policy;
        uint status = LsaOpenPolicy(IntPtr.Zero, ref attributes, 0x20, out policy);
        if (status != 0) throw new Win32Exception(LsaNtStatusToWinError(status));
        Text key = Make(name), data = Make(value);
        status = LsaStorePrivateData(policy, ref key, ref data);
        Marshal.ZeroFreeGlobalAllocUnicode(data.At); Marshal.FreeHGlobal(key.At); LsaClose(policy);
        if (status != 0) throw new Win32Exception(LsaNtStatusToWinError(status));
    }
}
'@
    }
    [LumaLsa]::Store('DefaultPassword', $plain)
}

# One of this setup's own files, from where the setup itself came.
function Fetch($file, $to) {
    if ($From -like 'https:*') { Invoke-WebRequest "$From/$file" -OutFile $to -UseBasicParsing } else { Copy-Item "$From\$file" $to }
}

function Get-Punktfunk {
    $service = Get-CimInstance Win32_Service -Filter "Name='PunktfunkHost'"
    if ($service) { $service.PathName -replace '^"([^"]+)".*$', '$1' }
}

# One of the `NAME=value` files Punktfunk writes for the programs on this PC.
function Written($file) { (Get-Content "$env:ProgramData\punktfunk\$file" -Raw).Trim() -replace '^.*=', '' }

# Whether Punktfunk itself answers at the address it wrote down. The port is 47990, or 47991 beside Sunshine or Apollo, whose own page
# is on 47990 and answers there too.
function Answers {
    try { [bool]((& curl.exe -sk --max-time 3 "$(Written 'mgmt-endpoint')/api/v1/health") -join '' | ConvertFrom-Json).abi_version } catch { $false }
}

# Punktfunk's own settings interface; from this PC only, with the token only administrators can read. The token and the body go
# through files: a command line can be read by every account.
function Punktfunk($method, $path, $body) {
    if (-not (Answers)) { throw 'Punktfunk does not answer on this PC' }
    $files = 1..2 | ForEach-Object { (New-TemporaryFile).FullName }
    try {
        $token = Written 'mgmt-token'
        [IO.File]::WriteAllText($files[0], "Authorization: Bearer $token")
        $call = '-sSk', '--fail-with-body', '--max-time', '20', '-X', $method, '-H', "@$($files[0])"
        if ($body) {
            [IO.File]::WriteAllText($files[1], (ConvertTo-Json $body -Depth 8 -Compress))
            $call += '-H', 'Content-Type: application/json', '--data-binary', "@$($files[1])"
        }
        $answer = (& curl.exe @call "$(Written 'mgmt-endpoint')/api/v1$path") -join "`n"
        if ($LASTEXITCODE) { throw "Punktfunk refused $method $path. $answer" }
        if ($answer) { ConvertFrom-Json $answer }
    } finally { $files | Remove-Item -Force }
}

# --- What cannot be put right from here -------------------------------------------------------------------------------------------

$me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Open the Start menu, type "Terminal", choose "Run as administrator" and paste the line again.'
}
$windows = Get-CimInstance Win32_OperatingSystem
$board = Get-CimInstance Win32_BaseBoard
Write-Host "`n$($windows.Caption), build $($windows.BuildNumber), on $($board.Manufacturer) $($board.Product)`n"
if ([int]$windows.BuildNumber -lt 22621) { throw 'Punktfunk needs Windows 11 22H2 or newer. Install the Windows updates first.' }
foreach ($tool in 'tscon.exe', 'tsdiscon.exe') {
    if (-not (Test-Path "$env:SystemRoot\System32\$tool")) { throw "This edition of Windows has no $tool, so a second account cannot take turns on the screen." }
}
if ((Get-MpComputerStatus -ErrorAction SilentlyContinue).SmartAppControlState -eq 'On') {
    Say 'note' 'Smart App Control is on and may block the display and controller drivers. Turning it off is final, so it is left alone.'
}

# --- Waking up --------------------------------------------------------------------------------------------------------------------

$nic = Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' -and $_.MediaType -eq '802.3' } | Select-Object -First 1
if ($nic) {
    Say 'note' "$($nic.InterfaceDescription), $($nic.LinkSpeed), wake address $($nic.MacAddress)"
    # Device Manager's "Allow this device to wake the computer".
    function MayWake { Get-CimInstance -Namespace root/wmi -ClassName MSPower_DeviceWakeEnable -ErrorAction SilentlyContinue | Where-Object InstanceName -like "$($nic.PnPDeviceID)*" }
    Part 'the network cable may wake the PC' {
        (MayWake).Enable -and (Get-NetAdapterPowerManagement -Name $nic.Name).WakeOnMagicPacket -eq 'Enabled'
    } {
        Set-NetAdapterPowerManagement -Name $nic.Name -WakeOnMagicPacket Enabled
        # From fully off the adapter needs one more switch, under the maker's own name: Intel's and Realtek's.
        Get-NetAdapterAdvancedProperty -Name $nic.Name -AllProperties |
            Where-Object { $_.RegistryKeyword -in 'EnablePME', 'S5WakeOnLan' } |
            ForEach-Object { Set-NetAdapterAdvancedProperty -Name $nic.Name -RegistryKeyword $_.RegistryKeyword -RegistryValue 1 }
        # The adapter restarts for its new settings.
        for ($i = 0; $i -lt 20 -and (Get-NetAdapter -Name $nic.Name).Status -ne 'Up'; $i++) { Start-Sleep 1 }
        Start-Sleep 5
        $switch = MayWake
        if (-not $switch) { throw 'this adapter has no such setting' }
        $switch | Set-CimInstance -Property @{ Enable = $true }
    }
    Part 'the home network is marked Private, so the TV gets in' {
        @(Get-NetConnectionProfile -InterfaceIndex $nic.ifIndex -ErrorAction SilentlyContinue | Where-Object NetworkCategory -eq 'Public').Count -eq 0
    } { Set-NetConnectionProfile -InterfaceIndex $nic.ifIndex -NetworkCategory Private }
} else {
    Say 'NOT' 'no network cable is connected; the TV cannot wake this PC over Wi-Fi'
    $script:wrong += 'network cable'
}
Number 'Fast Startup is off, so the PC can be woken after a shutdown' 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' 'HiberbootEnabled' 0

# --- The account games run in -----------------------------------------------------------------------------------------------------

$there = [bool](Get-LocalUser -Name $Name -ErrorAction SilentlyContinue)
$signsIn = (Value $winlogon 'AutoAdminLogon') -eq '1' -and (Value $winlogon 'DefaultUserName') -eq $Name
if (-not $Check -and -not $Password -and -not ($there -and $signsIn)) {
    Write-Host "`n  A password for the Windows account '$Name', yours to choose. It is needed only to sign in to that account by hand."
    do {
        $Password = Read-Host '  Password' -AsSecureString
        $again = Read-Host '  The same again' -AsSecureString
        $same = $Password.Length -and [Net.NetworkCredential]::new('', $Password).Password -ceq [Net.NetworkCredential]::new('', $again).Password
        if (-not $same) { Write-Host '  Those two were not the same, or empty.' }
    } until ($same)
    Write-Host ''
}
Part "the Windows account '$Name' exists, without administrator rights" { [bool](Get-LocalUser -Name $Name -ErrorAction SilentlyContinue) } {
    New-LocalUser -Name $Name -Password $Password -FullName $Name -Description 'Games played from the TV' -PasswordNeverExpires -AccountNeverExpires | Out-Null
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $Name
}
Part "'$Name' signs in by itself when the PC starts" {
    (Value $winlogon 'AutoAdminLogon') -eq '1' -and (Value $winlogon 'DefaultUserName') -eq $Name
} {
    $sign = [Net.NetworkCredential]::new($Name, $Password)
    Add-Type -AssemblyName System.DirectoryServices.AccountManagement
    $local = New-Object DirectoryServices.AccountManagement.PrincipalContext 'Machine'
    if (-not $local.ValidateCredentials($Name, $sign.Password)) { throw 'that is not its password; run this again' }
    Save-SignInPassword $sign.Password
    Remove-ItemProperty -Path $winlogon -Name 'DefaultPassword', 'AutoLogonCount' -ErrorAction SilentlyContinue
    Set-ItemProperty -Path $winlogon -Name 'DefaultDomainName' -Value $env:COMPUTERNAME
    Set-ItemProperty -Path $winlogon -Name 'DefaultUserName' -Value $Name
    Set-ItemProperty -Path $winlogon -Name 'AutoAdminLogon' -Value '1'
}
# Windows would otherwise finish an update by signing the last person back in, and the account for games would stay signed out.
Number 'an update does not sign anyone else in' $policies 'DisableAutomaticRestartSignOn' 1
Number "'$Name' is not stopped by the privacy questions of a first sign-in" 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' 'DisablePrivacyExperience' 1
# A controller cannot type a password. Steam wants an administrator before the first start of many a game, and starts it without one too. This
# counts for every account without such rights; one that has them is asked as before.
Number "'$Name' is refused what takes an administrator, and not asked for a password" $policies 'ConsentPromptBehaviorUser' 0
Part "'$Name' has a picture, a joystick" {
    # One chosen by hand stays.
    $script:shown = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\$((Get-LocalUser $Name).SID)"
    Test-Path (Value $shown 'Image448')
} {
    Fetch 'account.png' "$env:TEMP\account.png"
    $at = "$env:PUBLIC\AccountPictures\$((Get-LocalUser $Name).SID)"
    New-Item -ItemType Directory -Force $at | Out-Null
    New-Item -Force $shown | Out-Null
    Add-Type -AssemblyName System.Drawing
    $whole = [Drawing.Image]::FromFile("$env:TEMP\account.png")
    foreach ($size in 32, 40, 48, 64, 96, 192, 208, 240, 424, 448, 1080) {
        $small = New-Object Drawing.Bitmap $size, $size
        $on = [Drawing.Graphics]::FromImage($small)
        $on.InterpolationMode = 'HighQualityBicubic'
        $on.PixelOffsetMode = 'HighQuality'
        $on.DrawImage($whole, 0, 0, $size, $size)
        $on.Dispose()
        $small.Save("$at\joystick-Image$size.png", [Drawing.Imaging.ImageFormat]::Png)
        $small.Dispose()
        Set-ItemProperty $shown "Image$size" "$at\joystick-Image$size.png"
    }
    $whole.Dispose()
}

# --- LumaGame's folder ------------------------------------------------------------------------------------------------------------

$resting = "$env:ProgramData\LumaGame"
# The system runs a program from here, so only administrators may change what is in it. The list of games watches `frames` from its first start.
Part 'LumaGame has a folder that only administrators change' { Test-Path "$resting\frames" } {
    New-Item -ItemType Directory -Force $resting | Out-Null
    & icacls.exe $resting /inheritance:r /grant '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-32-545:(OI)(CI)RX' /Q | Out-Null
    if ($LASTEXITCODE) { throw "Windows answered $LASTEXITCODE" }
    New-Item -ItemType Directory "$resting\frames" | Out-Null
}

# --- What games are built on ------------------------------------------------------------------------------------------------------

# Steam has an administrator put these in when a game wants one, and nobody in front of the TV is one: the start then stands still for good (Road
# Redemption, 2026-12-23). They are Microsoft's last of each, so once is enough. play.exe tells Steam that they are there.
function Both($file) { (Test-Path "$env:windir\System32\$file") -and (Test-Path "$env:windir\SysWOW64\$file") }
function Entered($x86, $x64) { (Test-Path "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\$x86") -and (Test-Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$x64") }
$microsoft = 'https://download.microsoft.com/download'
$studio = 'https://download.visualstudio.microsoft.com/download/pr'
foreach ($built in @(
    @{ On = 'Visual C++ 2005'; There = { Entered '{710f4c1c-cc18-4c49-8cbf-51240c89a1a2}' '{ad8a2fa1-06e7-4b0d-927d-6e54b3d31028}' }; Quietly = '/q'; Files = @{
        "$microsoft/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x86.EXE" = '8648c5fc29c44b9112fe52f9a33f80e7fc42d10f3b5b42b2121542a13e44adfd'
        "$microsoft/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x64.EXE" = '4487570bd86e2e1aac29db2a1d0a91eb63361fcaac570808eb327cd4e0e2240d' } }
    @{ On = 'Visual C++ 2008'; There = { Entered '{9BE518E6-ECC6-35A9-88E4-87755C07200F}' '{5FCE6D76-F5DC-37AB-B2B8-22AB8CEDB1D4}' }; Quietly = '/q'; Files = @{
        "$microsoft/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x86.exe" = '8742bcbf24ef328a72d2a27b693cc7071e38d3bb4b9b44dec42aa3d2c8d61d92'
        "$microsoft/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe" = 'c5e273a4a16ab4d5471e91c7477719a2f45ddadb76c7f98a38fa5074a6838654' } }
    @{ On = 'Visual C++ 2010'; There = { Both 'msvcr100.dll' }; Quietly = '/q', '/norestart'; Files = @{
        "$microsoft/1/6/5/165255E7-1014-4D0A-B094-B6A430A6BFFC/vcredist_x86.exe" = '99dce3c841cc6028560830f7866c9ce2928c98cf3256892ef8e6cf755147b0d8'
        "$microsoft/1/6/5/165255E7-1014-4D0A-B094-B6A430A6BFFC/vcredist_x64.exe" = 'f3b7a76d84d23f91957aa18456a14b4e90609e4ce8194c5653384ed38dada6f3' } }
    @{ On = 'Visual C++ 2012'; There = { Both 'msvcr110.dll' }; Quietly = '/quiet', '/norestart'; Files = @{
        "$microsoft/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x86.exe" = 'b924ad8062eaf4e70437c8be50fa612162795ff0839479546ce907ffa8d6e386'
        "$microsoft/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe" = '681be3e5ba9fd3da02c09d7e565adfa078640ed66a0d58583efad2c1e3cc4064' } }
    @{ On = 'Visual C++ 2013'; There = { Both 'msvcr120.dll' }; Quietly = '/quiet', '/norestart'; Files = @{
        "$studio/10912113/5da66ddebb0ad32ebd4b922fd82e8e25/vcredist_x86.exe" = '53b605d1100ab0a88b867447bbf9274b5938125024ba01f5105a9e178a3dcdbd'
        "$studio/10912041/cee5d6bca2ddbcd039da727bf4acb48a/vcredist_x64.exe" = 'a4bba7701e355ae29c403431f871a537897c363e215cafe706615e270984f17c' } }
    # It unpacks itself, and its setup is inside.
    @{ On = 'DirectX 9'; There = { (Both 'd3dx9_43.dll') -and (Both 'xinput1_3.dll') -and (Both 'XAudio2_7.dll') }; Quietly = '/Q', "/T:$env:TEMP\directx"; Files = @{
        "$microsoft/8/4/A/84A35BF1-DAFE-4AE8-82AF-AD2AE20B6B14/directx_Jun2010_redist.exe" = '053f76dcbb28802e23341b6a787e3b0791c0fa5c8d4d011b1044172dbf89c73b' } }
)) {
    Part "$($built.On) is there for the games built on it" $built.There {
        foreach ($address in $built.Files.Keys) {
            $file = "$env:TEMP\built-on.exe"
            Invoke-WebRequest $address -OutFile $file -UseBasicParsing
            if ((Get-FileHash $file).Hash -ne $built.Files[$address]) { Remove-Item $file; throw 'the download is damaged; run this again' }
            Start-Process $file -ArgumentList $built.Quietly -Wait
            Remove-Item $file
        }
        if (Test-Path "$env:TEMP\directx") {
            Start-Process "$env:TEMP\directx\DXSETUP.exe" -ArgumentList '/silent' -Wait
            Remove-Item "$env:TEMP\directx" -Recurse
        }
    }
}

# --- Punktfunk --------------------------------------------------------------------------------------------------------------------

if (-not (Test-Path "${env:ProgramFiles(x86)}\Steam\steam.exe")) {
    Say 'note' 'Steam is not in its usual folder. Without it a stream has no sound: install it and open it once.'
}
Part 'Punktfunk is installed and running' { (Get-Service PunktfunkHost -ErrorAction SilentlyContinue).Status -eq 'Running' } {
    $file = "$env:TEMP\punktfunk-host-setup.exe"
    Say '...' 'downloading Punktfunk, 92 MB'
    Invoke-WebRequest $setup -OutFile $file -UseBasicParsing
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $setupHash) { Remove-Item $file; throw 'the download is damaged; run this again' }
    $run = Start-Process $file -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    Remove-Item $file
    if ($run.ExitCode) { throw "its setup ended with code $($run.ExitCode)" }
    if ((Get-Service PunktfunkHost).Status -ne 'Running') { Start-Service PunktfunkHost }
}
$exe = Get-Punktfunk
if ($exe) {
    # A service that was just started takes a few seconds to answer.
    for ($i = 0; $i -lt 60 -and -not (Answers); $i++) { Start-Sleep 1 }
    Part "the TV plays as '$Name'" { @(Punktfunk GET /profiles | ForEach-Object { $_ } | Where-Object display_name -eq $Name).Count -gt 0 } {
        Punktfunk POST /profiles @{ display_name = $Name; windows_account = $Name } | Out-Null
    }
    # Unless told otherwise Punktfunk switches the PC's own monitors off for a stream and back on after it. On a PC with an RTX 3080 and
    # three monitors that left Windows' graphics standing still for good at the end of a stream (live dump 0x193, only a reset helped).
    # The TV's screen becomes the main one beside them instead, which is where games open. It also saves a second at each start.
    Part "the PC's own monitors are left alone while the TV plays" {
        $is = (Punktfunk GET /display/settings).settings
        $is.topology -eq 'primary' -and -not $is.pnp_disable_monitors
    } {
        $set = (Punktfunk GET /display/settings).settings
        $set.preset = 'custom'; $set.topology = 'primary'; $set.pnp_disable_monitors = $false
        $set.PSObject.Properties.Remove('capture_monitor')   # the older name of `screen`, which it takes from there
        Punktfunk PUT /display/settings $set | Out-Null
    }
    # In these play.exe takes the game off the TV's screen: one whose screen goes while it draws on it can stand still for good. No longer than
    # that, as a TV that comes back gets a new screen all the same, and only after this one is gone.
    Part "the TV's screen stays three seconds longer than the TV looks" {
        $is = (Punktfunk GET /display/settings).settings.keep_alive
        $is.mode -eq 'duration' -and $is.seconds -eq 3
    } {
        Punktfunk PUT /display/settings @{ keep_alive = @{ mode = 'duration'; seconds = 3 } } | Out-Null
    }
    # For up to two minutes after a start Windows has not recognized the home network and treats it as a public one, where Punktfunk's own
    # rules do not count. These let the same ports in from the home network only.
    function Doors { Get-NetFirewallRule -DisplayName 'Punktfunk TCP', 'Punktfunk UDP' -ErrorAction SilentlyContinue }
    function Ports($rule) { $filter = $rule | Get-NetFirewallPortFilter; "$($filter.Protocol) $($filter.LocalPort -join ',')" }
    Part 'the TV gets in as soon as the PC is on the network' {
        $doors = @(Doors)
        $doors -and -not ($doors | Where-Object {
            $mine = Get-NetFirewallRule -DisplayName "$($_.DisplayName) for the TV" -ErrorAction SilentlyContinue
            -not $mine -or (Ports $mine) -ne (Ports $_)
        })
    } {
        foreach ($door in Doors) {
            Remove-NetFirewallRule -DisplayName "$($door.DisplayName) for the TV" -ErrorAction SilentlyContinue
            $ports = $door | Get-NetFirewallPortFilter
            New-NetFirewallRule -DisplayName "$($door.DisplayName) for the TV" -Direction Inbound -Action Allow -Profile Public -RemoteAddress LocalSubnet `
                -Protocol $ports.Protocol -LocalPort $ports.LocalPort | Out-Null
        }
    }
    # An add-on of our own: what is in the folder punktfunk, and the lists of games it hands on, which know nothing of Punktfunk (games).
    # Punktfunk may start what its package.json names, and it may read $folders.
    function Add-Own($text, $id, $folders, $settings) {
        $new = "$env:TEMP\$id"
        Remove-Item $new -Recurse -Force -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force "$new\package\games" | Out-Null
        Fetch "punktfunk/$id/package.json" "$new\package\package.json"
        $files = @((Get-Content "$new\package\package.json" -Raw | ConvertFrom-Json).files)
        foreach ($file in $files) {
            $source = if ($file -like 'games/*') { $file } elseif ($file -eq 'entry.ts') { "punktfunk/$file" } else { "punktfunk/$id/$file" }
            Fetch $source "$new\package\$file"
        }
        $files += 'package.json'
        $there = "$env:ProgramData\punktfunk\plugins\node_modules\@nphil\plugin-$id"
        $state = "$env:ProgramData\punktfunk\plugin-state\$id\config.json"
        Part $text {
            $granted = @((Punktfunk GET /plugin-access | ForEach-Object { $_ } | Where-Object plugin -eq $id).grants.path) -replace '^\\\\\?\\', ''
            (Get-Content $state -Raw -ErrorAction SilentlyContinue) -eq $settings -and
                -not ($folders | Where-Object { $granted -notcontains $_ }) -and
                -not ($files | Where-Object { (Get-FileHash "$there\$_" -ErrorAction SilentlyContinue).Hash -ne (Get-FileHash "$new\package\$_").Hash })
        } {
            New-Item -ItemType Directory -Force (Split-Path $state), "$env:ProgramData\LumaGame" | Out-Null
            [IO.File]::WriteAllText($state, $settings)
            # Punktfunk's package tool goes back to this file whenever another add-on is installed, so it stays. It takes a new version only
            # under a new name.
            $all = ($files | ForEach-Object { (Get-FileHash "$new\package\$_").Hash }) -join ''
            $mark = (Get-FileHash -InputStream ([IO.MemoryStream]::new([Text.Encoding]::ASCII.GetBytes($all)))).Hash.Substring(0, 8)
            $file = "$env:ProgramData\LumaGame\$id-$mark.tgz"
            & tar.exe -czf $file -C $new package
            # Only a name with a slash in it is a file to Punktfunk.
            $said = cmd /c "`"$exe`" plugins add `"$($file -replace '\\', '/')`" --allow-public-registry 2>&1"
            if ($LASTEXITCODE) { throw "$($said | Select-Object -Last 2)" }
            Get-ChildItem "$env:ProgramData\LumaGame\$id-*.tgz" | Where-Object FullName -ne $file | Remove-Item
            foreach ($folder in $folders) {
                $said = cmd /c "`"$exe`" plugins grant $id `"$folder`" 2>&1"
                if ($LASTEXITCODE) { throw "$($said | Select-Object -Last 2)" }
            }
        }
    }
    # Punktfunk lists no games by itself. Every launcher has an add-on for that, and Punktfunk knows which launchers are on the PC.
    $addons = @((Punktfunk GET /store/catalog).plugins | Where-Object { $_.detected -and $_.compatible -and $_.categories -contains 'library' })
    # Steam's games have one of our own instead, under the same ids. Punktfunk's own has Steam open them over its shop and its offers.
    if ($addons.id -contains 'steam') {
        Part "Punktfunk's own add-on for Steam makes room for ours" { -not ((Punktfunk GET /store/catalog).plugins | Where-Object id -eq 'steam').installed_version } {
            $said = cmd /c "`"$exe`" plugins remove steam 2>&1"
            if ($LASTEXITCODE) { throw "$($said | Select-Object -Last 2)" }
        }
        Add-Own 'the games of Steam are on the list' 'steam-games' @() (@{ steam = Value 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam' 'InstallPath' } | ConvertTo-Json -Compress)
    }
    foreach ($addon in $addons | Where-Object id -ne 'steam') {
        Part "the games of $($addon.title) are on the list" {
            ((Punktfunk GET /store/catalog).plugins | Where-Object id -eq $addon.id).installed_version
        } {
            $job = (Punktfunk POST /store/install @{ source = $addon.source; id = $addon.id }).job
            do { Start-Sleep 1; $state = Punktfunk GET "/store/jobs/$job" } while ($state.state -eq 'running')
            if ($state.error) { throw $state.error }
        }
    }
    # Games without a store are read from a folder of the owner's.
    $state = "$env:ProgramData\punktfunk\plugin-state\own-games\config.json"
    if (-not $Games -and (Test-Path $state)) {
        $kept = Get-Content $state -Raw | ConvertFrom-Json
        $Games = $kept.folder; $Only = @($kept.only)
    }
    if ($Games) {
        $folders = @(if ($Only) { $Only | ForEach-Object { Join-Path $Games $_ } } else { $Games })
        foreach ($folder in $folders) {
            Part "'$Name' may play and save in $folder" {
                (Get-Acl $folder).Access | Where-Object { $_.IdentityReference -like "*\$Name" -and $_.FileSystemRights -match 'Modify|FullControl' -and $_.InheritanceFlags -match 'ContainerInherit' }
            } {
                if (-not (Test-Path $folder)) { throw 'there is no such folder' }
                & icacls.exe $folder /grant "${Name}:(OI)(CI)M" /Q | Out-Null
                if ($LASTEXITCODE) { throw "Windows answered $LASTEXITCODE" }
            }
        }
        # Punktfunk shows no picture from a folder it was not told of, and telling it one puts its own list aside: accounts and Steam.
        $hostEnv = "$env:ProgramData\punktfunk\host.env"
        $roots = @("$env:SystemDrive\Users", (Value 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam' 'InstallPath')) + $folders | Where-Object { $_ }
        $line = "PUNKTFUNK_LIBRARY_ART_ROOTS=$($roots -join ';')"
        Part "Punktfunk may show the pictures in $($folders -join ' and ')" { @(Get-Content $hostEnv -ErrorAction SilentlyContinue) -contains $line } {
            $lines = @(Get-Content $hostEnv -ErrorAction SilentlyContinue | Where-Object { $_ -notlike 'PUNKTFUNK_LIBRARY_ART_ROOTS=*' }) + $line
            [IO.File]::WriteAllLines($hostEnv, [string[]]$lines)
            Restart-Service PunktfunkHost
            for ($i = 0; $i -lt 60 -and -not (Answers); $i++) { Start-Sleep 1 }
        }
        # Lossless Scaling makes any game smooth (smooth.cs). Steam says where its libraries are, and this add-on may not look into them.
        $steam = Value 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam' 'InstallPath'
        $libraries = [regex]::Matches((Get-Content "$steam\steamapps\libraryfolders.vdf" -Raw -ErrorAction SilentlyContinue), '"path"\s+"([^"]+)"') | ForEach-Object { $_.Groups[1].Value -replace '\\\\', '\' }
        $smooth = $libraries | ForEach-Object { "$_\steamapps\common\Lossless Scaling\LosslessScaling.exe" } | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        Add-Own "the games in $($folders -join ' and ') are on the list" 'own-games' $folders (@{ folder = $Games; only = @($Only); smooth = "$smooth" } | ConvertTo-Json -Compress)
    }
    # An add-on asks for the folders it finds games in within seconds of its start. Reading them is what it is for; whatever else one asks
    # is left for Punktfunk's own page. Punktfunk writes such a folder as \\?\D:\Games. This ends when the list has stood still a while;
    # one that was just installed can take a minute to list anything.
    $list = @(); $still = 0
    for ($i = 0; ($addons -or $Games) -and -not $Check -and $i -lt 120 -and ($still -lt 12 -or -not $list); $i++) {
        $still++
        foreach ($asks in Punktfunk GET /plugin-access | ForEach-Object { $_ }) {
            foreach ($row in $asks.pending | Where-Object { $_.path -match '^(\\\\\?\\)?[A-Za-z]:\\' -and -not ($_.write -or $_.emulator -or $_.core) }) {
                Punktfunk POST "/plugin-access/$($asks.plugin)/decide" @{ path = $row.path; decision = 'allow' } | Out-Null
                $still = 0
            }
        }
        $before = $list.Count
        $list = @(Punktfunk GET /library | ForEach-Object { $_ })
        if ($list.Count -ne $before) { $still = 0 }
        Start-Sleep 1
    }
    if (($addons -or $Games) -and -not $Check) {
        Say 'note' "$($list.Count) entries on the TV's list: $(($list.title | Select-Object -First 6) -join ', ')$(if ($list.Count -gt 6) { ', ...' })"
        foreach ($game in $list | Where-Object id -like 'own-games:*') {
            $given = @($game.launch.args.value | Where-Object { $_ -notmatch '^[A-Z][A-Z0-9_]*=' })
            Say 'note' "$($game.title) starts $($given[0])"
            # Longshot plays from the player's own copy of the game wherever that is, often a folder no other account may open. Its profile
            # says where.
            $with = [array]::IndexOf($given, '--profile')
            if ($with -lt 0) { continue }
            $copy = (Get-Content "$($given[$with + 1])\profile.json" -Raw | ConvertFrom-Json).game
            if (-not $copy) { continue }
            # It writes paths in Windows's long form, `\\?\F:\...`, which is no share.
            $copy = $copy -replace '^\\\\\?\\UNC\\', '\\' -replace '^\\\\\?\\', ''
            if (-not [IO.Path]::IsPathRooted($copy)) { $copy = [IO.Path]::GetFullPath((Join-Path $given[$with + 1] $copy)) }
            Part "'$Name' may read your copy of the game, $copy" {
                if ($copy -like '\\*' -or ([IO.DriveInfo]$copy.Substring(0, 2)).DriveType -eq 'Network') { throw 'it is on the network, which that account does not reach; move it to this PC and choose it again in the Longshot Launcher' }
                (Get-Acl -LiteralPath $copy).Access | Where-Object { $_.IdentityReference -like "*\$Name" -and $_.FileSystemRights -match 'Read|Modify|FullControl' }
            } {
                & icacls.exe $copy /grant "${Name}:$(if (Test-Path -LiteralPath $copy -PathType Container) { '(OI)(CI)RX' } else { 'R' })" /Q | Out-Null
                if ($LASTEXITCODE) { throw "Windows answered $LASTEXITCODE" }
            }
        }
    }
    # Windows 11 lets every account choose the plan, Windows Server only administrators.
    $may = 'O:BAG:SYD:P(A;CI;KRKW;;;BU)(A;CI;KA;;;BA)(A;CI;KA;;;SY)(A;CI;KA;;;CO)'
    Part "'$Name' may choose the power plan" { "$(powercfg /getsecuritydescriptor ActionSetActive)" -match '\(A;\w*;(KRKW|KA);;;BU\)' } {
        $said = powercfg /setsecuritydescriptor ActionSetActive $may
        if ($LASTEXITCODE) { throw "$said" }
    }
    # By itself that plan never puts a PC to sleep.
    $fast = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'
    $usual = (powercfg /getactivescheme) -replace '^.*: *([0-9a-f-]{36}).*$', '$1'
    if ($usual -eq $fast) { $usual = '381b4222-f694-41f0-9685-ff5bb260df2e' }   # "Balanced"
    function SleepsAfter($plan) {
        # The last two numbers are the times on mains power and on battery.
        [Convert]::ToUInt32((powercfg /query $plan SUB_SLEEP STANDBYIDLE | Select-String '0x[0-9a-f]{8}')[-2].Matches[0].Value, 16)
    }
    Part 'at full speed the PC falls asleep as it always does' { (SleepsAfter $fast) -eq (SleepsAfter $usual) } {
        powercfg /setacvalueindex $fast SUB_SLEEP STANDBYIDLE (SleepsAfter $usual)
    }

    # While nobody uses the PC it rests, and sleeps, with the account in front and its screens black (rest.cs). Punktfunk needs 12 s or
    # more to bring an account to the screen, once or twice in every start after a sleep; a start that finds it there needs none.
    $program = "$resting\rest.exe"
    $beside = "$resting\play.exe"   # a copy, which stands beside a game
    $sources = 'rest.cs', 'play.cs', 'frames.cs', 'fit.cs', 'smooth.cs', 'pad.cs', 'light.cs', 'aside.cs', 'dark.cs', 'darkdevices.cs', 'native.cs'
    $tvScreen = 'Punktfunk', '2'   # how the display adapter is called that it makes for the TV, and how many times as fast as the stream it runs that screen
    $sources | ForEach-Object { Fetch $_ "$env:TEMP\$_" }
    $its = "$env:COMPUTERNAME\$Name"
    $system = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -RunLevel Highest
    # 1 an account comes to the screen, 2 it leaves it, 7 it is locked.
    function When($change, $who, $later) {
        $class = Get-CimClass -Namespace ROOT/Microsoft/Windows/TaskScheduler -ClassName MSFT_TaskSessionStateChangeTrigger
        $set = @{ StateChange = [uint32]$change; Enabled = $true }
        if ($who) { $set.UserId = $who }
        if ($later) { $set.Delay = $later }
        New-CimInstance -CimClass $class -ClientOnly -Property $set
    }
    # A task whose program breaks or is ended stays ended, whatever it says about starting again. This one is due every minute, which does
    # nothing while the program runs.
    $always = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 1)
    $itself = New-ScheduledTaskPrincipal -UserId $its -LogonType Interactive
    # Should the companion not start where the desktop is left out, the account would stand on an empty screen. This does not depend on it.
    $rescue = @'
$me = (Get-Process -Id $PID).SessionId
$without = Test-Path "$PSScriptRoot\shell.txt"   # not the policy: turned off while nobody was signed in, that goes only at the next sign-in
Start-Sleep $(if ($without) { 60 } else { 20 })
$mine = @(Get-Process rest, explorer -ErrorAction SilentlyContinue | Where-Object SessionId -eq $me)
if ($mine.Name -contains 'explorer') { exit }
if ($without -and ($mine | Where-Object { $_.Name -eq 'rest' -and $_.StartTime -lt (Get-Date).AddSeconds(-10) })) { exit }
Start-Process "$env:SystemRoot\explorer.exe"
'@
    $tasks = @(
        @{ name = 'LumaGame rest'; says = "Keeps the PC's screens black while nobody uses it, and shows the sign-in screen at the first key."
            arguments = ''; stays = $true; as = $itself; at = @((New-ScheduledTaskTrigger -AtLogOn -User $its), $always) }
        @{ name = 'LumaGame desktop if need be'; says = "Gives '$Name' Windows' desktop when it was signed in without one and the companion did not start."
            run = "$env:SystemRoot\System32\conhost.exe"; as = $itself; at = @(New-ScheduledTaskTrigger -AtLogOn -User $its)
            arguments = "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$resting\desktop.ps1`"" }
        @{ name = 'LumaGame stand back'; says = "Has every account but '$Name' stand back while the TV plays."
            arguments = "aside `"$Name`""; stays = $true; as = $system; at = @((New-ScheduledTaskTrigger -AtStartup), $always) }
        @{ name = 'LumaGame bring back'; says = "Brings '$Name' back to the screen two minutes after somebody left or locked the PC."
            arguments = "bring `"$Name`""; as = $system; at = @((When 2 '' 'PT2M'), (When 7 '' 'PT2M')) }
        @{ name = 'LumaGame lock on wake'; says = "Has Windows lock every account when the PC wakes, except '$Name'."
            arguments = "lock `"$Name`""; as = $system; at = @((When 1 $its), (When 2 $its), (New-ScheduledTaskTrigger -AtLogOn -User $its)) }
    )
    function Registered($task) {
        $is = Get-ScheduledTask $task.name -ErrorAction SilentlyContinue
        $text = { param($triggers) @($triggers | ForEach-Object { "$($_.StateChange)$($_.Delay)$($_.Repetition.Interval)" }) -join ',' }
        $is -and "$($is.Actions[0].Arguments)" -eq $task.arguments -and (& $text $is.Triggers) -eq (& $text $task.at)
    }
    Part "while nobody uses the PC it rests with '$Name' in front and black screens" {
        (Test-Path $program) -and (Test-Path $beside) -and
            -not ($sources | Where-Object { (Get-FileHash "$resting\$_" -ErrorAction SilentlyContinue).Hash -ne (Get-FileHash "$env:TEMP\$_").Hash }) -and
            "$(Get-Content "$resting\tv-screen.txt" -ErrorAction SilentlyContinue)" -eq "$tvScreen" -and
            "$(Get-Content "$resting\desktop.ps1" -Raw -ErrorAction SilentlyContinue)".Trim() -eq $rescue.Trim() -and
            -not ($tasks | Where-Object { -not (Registered $_) })
    } {
        foreach ($one in 'LumaGame rest', 'LumaGame stand back') { Disable-ScheduledTask $one -ErrorAction SilentlyContinue | Out-Null }
        Get-Process rest, play -ErrorAction SilentlyContinue | Where-Object Path -in $program, $beside | Stop-Process -Force
        Start-Sleep 1
        $said = & "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$program" ($sources | ForEach-Object { "$env:TEMP\$_" })
        if ($LASTEXITCODE) { throw "$($said | Select-Object -Last 2)" }
        Copy-Item $program $beside
        foreach ($task in $tasks) {
            $action = @{ Execute = if ($task.run) { $task.run } else { $program } }
            if ($task.arguments) { $action.Argument = $task.arguments }
            # What stays has no time limit; of the others, the last of several has the say.
            $how = if (-not $task.stays) { New-ScheduledTaskSettingsSet -MultipleInstances Queue -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 5) }
            else { New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) }
            Register-ScheduledTask -TaskName $task.name -Force -Description $task.says -Action (New-ScheduledTaskAction @action) -Trigger $task.at -Principal $task.as -Settings $how | Out-Null
        }
        $sources | ForEach-Object { Copy-Item "$env:TEMP\$_" $resting }
        Set-Content "$resting\tv-screen.txt" $tvScreen
        Set-Content "$resting\desktop.ps1" $rescue
        Set-Content "$resting\brought" ''   # no hand signed the account in, as after a start: it rests from the first moment
        if (Get-Process -IncludeUserName | Where-Object UserName -eq $its) { Start-ScheduledTask 'LumaGame rest' }
        Start-ScheduledTask 'LumaGame stand back'
        Start-ScheduledTask 'LumaGame lock on wake'
    }

    # Punktfunk's owner profile shows a device of the owner's whatever is on the PC's screen. After a start of the PC that is this account, resting
    # and black, and the owner's own profile opens only once he has signed in. This has Windows' sign-in screen there instead.
    $owner = @(Punktfunk GET /profiles | ForEach-Object { $_ } | Where-Object owner)[0].id
    if ($owner) {
        $way = @{ on = 'stream.started'; filter = @{ profile = $owner }; run = "`"$program`" away" }
        Part "a device that asks for the PC's screen while '$Name' rests gets Windows' sign-in screen" {
            @((Punktfunk GET /hooks).hooks | Where-Object { $_.run -eq $way.run -and $_.filter.profile -eq $owner }).Count -eq 1
        } {
            $kept = @((Punktfunk GET /hooks).hooks | Where-Object { $_ -and $_.run -ne $way.run })
            Punktfunk PUT /hooks @{ hooks = $kept + $way } | Out-Null
        }
    }

    # A lighter Windows for that account (light.cs): the companion in the desktop's place from its next sign-in, and the settings. A game of
    # another store is started by that store, which may need the desktop, so with one on the list the account keeps it.
    $off = $Light -eq 'off' -or ($Light -ne 'on' -and (Test-Path "$resting\light.txt"))
    $listed = if ($Check) { @(Punktfunk GET /library | ForEach-Object { $_ }) } else { $list }
    $others = @($listed | Where-Object { $_.id -notmatch '^(steam|own-games):' })
    $shell = -not $off -and -not $others
    $says = if ($off) { "'$Name' has Windows as it comes, and the other accounts run as ever" }
    elseif ($others) { "'$Name' keeps Windows' desktop, which $(($others.title | Select-Object -First 3) -join ', ') may need" }
    else { "'$Name' signs in without Windows' desktop" }
    Part $says { (Test-Path "$resting\light.txt") -eq $off -and (Test-Path "$resting\shell.txt") -eq $shell } {
        if ($off) { Set-Content "$resting\light.txt" 'off' } else { Remove-Item "$resting\light.txt" -ErrorAction SilentlyContinue }
        if ($shell) { Set-Content "$resting\shell.txt" '' } else { Remove-Item "$resting\shell.txt" -ErrorAction SilentlyContinue }
        Start-ScheduledTask 'LumaGame lock on wake'
        do { Start-Sleep 1 } while ((Get-ScheduledTask 'LumaGame lock on wake').State -eq 'Running')
        # An account that is signed in without the desktop gets it now.
        if (-not $shell -and (Get-Process -IncludeUserName | Where-Object UserName -eq $its)) { Start-ScheduledTask 'LumaGame desktop if need be' }
    }

    # What a game's graphics programs become on the card, Nvidia's driver keeps. By itself it had less room than Longshot's 1.3 GB and one more
    # game's: Zelda then made all of its own again, 5 minutes at every start that followed another game.
    if ((Get-CimInstance Win32_VideoController).Name -match 'NVIDIA') {
        Part "Nvidia's driver keeps up to 16 GB of the graphics games make ready" { (Get-DriverSetting 0x00ac8497) -ge 16384 } { Set-DriverSetting 0x00ac8497 16384 }
    }

    $library = "$resting\frames\MFGUnlocker.dll"
    $card = (Get-CimInstance Win32_VideoController).Name -match 'RTX [23]0\d\d' | Select-Object -First 1
    if ($Frames -eq 'off') {
        Part "games are left with the frame generation Nvidia allows them" { -not (Test-Path $library) } { Remove-Item "$resting\frames\*" -Recurse }
    } elseif ($card -and ($Frames -eq 'on' -or (Test-Path $library))) {
        # A newer one that the app on the PC put in stays.
        $isAtLeastPinned = {
            $at = (Get-Item $library -ErrorAction SilentlyContinue).VersionInfo
            $at -and [version]::new($at.FileMajorPart, $at.FileMinorPart, $at.FileBuildPart) -ge ([version]([regex]::Match($unlocker, '/v([\d.]+)/').Groups[1].Value))
        }
        Part "games that are played alone may use Nvidia's frame generation on this $card" $isAtLeastPinned {
            $zip = "$env:TEMP\frames.zip"
            Invoke-WebRequest $unlocker -OutFile $zip -UseBasicParsing
            Expand-Archive $zip "$env:TEMP\frames" -Force
            $new = Get-ChildItem "$env:TEMP\frames" -Recurse -Filter MFGUnlocker.dll | Select-Object -First 1
            if ((Get-FileHash $new.FullName).Hash -ne $unlockerHash) { throw 'the download is not the file it should be' }
            Copy-Item $new.FullName $library
            Remove-Item $zip, "$env:TEMP\frames" -Recurse
        }
        $itsFolder = "$(Split-Path $library)\streamline"
        if ($folders | Where-Object { Get-ChildItem $_ -Recurse -Depth 8 -Filter longshot-game.exe -ErrorAction SilentlyContinue | Select-Object -First 1 }) {
            Part "Longshot has Nvidia's files for it" {
                -not ($streamlineFiles.Keys | Where-Object { (Get-FileHash "$itsFolder\$_" -ErrorAction SilentlyContinue).Hash -ne $streamlineFiles[$_] })
            } {
                $zip = "$env:TEMP\streamline.zip"
                Invoke-WebRequest $streamline -OutFile $zip -UseBasicParsing
                New-Item -ItemType Directory -Force $itsFolder | Out-Null
                Add-Type -AssemblyName System.IO.Compression.FileSystem
                $all = [IO.Compression.ZipFile]::OpenRead($zip)
                foreach ($file in $streamlineFiles.Keys) {
                    $there = switch ($file) {
                        'LICENSE-NVIDIA-STREAMLINE.txt' { 'license.txt' }
                        'LICENSE-NVIDIA-DLSS-FG.txt' { 'bin/x64/nvngx_dlss.license.txt' }
                        'LICENSE-NVIDIA-REFLEX.txt' { 'bin/x64/reflex.license.txt' }
                        default { "bin/x64/$file" }
                    }
                    [IO.Compression.ZipFileExtensions]::ExtractToFile($all.GetEntry($there), "$itsFolder\$file", $true)
                }
                $all.Dispose()
                Remove-Item $zip
            }
        }
    }
}

# --- LumaGame on the PC -----------------------------------------------------------------------------------------------------------

# The program that always runs and the page it serves, at home only (docs/lumagame/pc-app.md). It keeps who was let in; the names the page
# is reached by are its, too: `lumapc setup --name NAME`, then `Restart-Service LumaGamePC`.
$built = $From -replace '[\\/]pc$', '/pc-app'
$newest = try { if ($built -like 'https:*') { Invoke-RestMethod "$built/lumapc.json" } else { Get-Content "$built/lumapc.json" -Raw -ErrorAction Stop | ConvertFrom-Json } } catch { }
if ($newest) {
    Part "LumaGame on the PC runs ($($newest.version), $($newest.commit))" {
        (Get-FileHash $app -ErrorAction SilentlyContinue).Hash -eq $newest.sha256 -and (Test-App)
    } {
        $since = Get-Date
        $file = "$env:TEMP\lumapc.exe"
        try {
            if ($built -like 'https:*') { Invoke-WebRequest "$built/lumapc.exe" -OutFile $file -UseBasicParsing } else { Copy-Item "$built/lumapc.exe" $file }
            if ((Get-FileHash $file).Hash -ne $newest.sha256) { Remove-Item $file; throw 'the download is damaged; run this again' }
            Install-App $file
            Start-Sleep 20
            if (-not (Test-App)) { throw 'it was set up but did not stay; run this again' }
            Remove-Item $file
        } catch {
            $name = Get-Taken $since
            if (-not $name) { throw }
            # Nothing half set up stays behind. What the program keeps about the PC stays for the next try.
            Remove-App
            Remove-Item $file -Force -ErrorAction SilentlyContinue
            $script:taken = $true
            throw "Windows Defender took it away as $name; nothing of it is left, and game streaming is not touched"
        }
    }
    if (-not $script:taken) {
        Part "it is in the Start menu" { Test-Path $menu } {
            $link = (New-Object -ComObject WScript.Shell).CreateShortcut($menu)
            $link.TargetPath = $app; $link.Arguments = 'open'; $link.IconLocation = "$app,0"; $link.Description = 'LumaGame on the PC'
            $link.Save()
        }
    }
}

# --- What is left -----------------------------------------------------------------------------------------------------------------

Write-Host ''
if ($Check) { Write-Host 'Looked only; nothing was changed.'; return }
if ($script:wrong) { Write-Host "Not done: $($script:wrong -join '; '). Copy this window to the chat.`n" }
if (-not $exe) { return }
if ((Punktfunk GET /native/pair).paired_clients) { Write-Host "All set, and the TV is paired.`n"; return }
$pin = (& $exe ctl pair arm --ttl 1800 --json | ConvertFrom-Json).data.pin
Write-Host "On the TV: LumaGame, Settings, Accounts, Punktfunk, this PC, then the PIN  $pin  (good for 30 minutes)."
Write-Host "Leave the PC on until that is done. Then sign in to '$Name' once, and open Steam there.`n"
