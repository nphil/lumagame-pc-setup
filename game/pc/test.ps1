# Runs setup.ps1 on a disposable Windows Server 2025 (.github/workflows/pc-setup.yml) and lets the account for games sign in, leave the
# screen and come back, as it does when somebody uses the PC. It also says what the account uses with the light Windows and with the
# usual one, and has a second account signed in to see it stand back. Never run it on a PC anybody uses.
param([switch]$BesideSunshine)
$ErrorActionPreference = 'Stop'
$setup = [scriptblock]::Create((Get-Content -Raw "$PSScriptRoot/setup.ps1"))   # the way `irm … | iex` runs it
$password = ConvertTo-SecureString 'Aa1 "quoted" %PATH% &x' -AsPlainText -Force
$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'

function Must($what, $so) {
    if ($so) { Write-Host "so: $what"; return }
    # What the companion wrote of this game and of the one before, and who runs in the account.
    foreach ($log in Get-ChildItem C:\Users\Game\AppData\Local\LumaGame\*.txt -ErrorAction SilentlyContinue) { Write-Host "-- $($log.Name)"; Get-Content $log | Write-Host }
    Get-Process -IncludeUserName -ErrorAction SilentlyContinue | Where-Object UserName -like '*\Game' | ForEach-Object { Write-Host "-- runs: $($_.Id) $($_.Name) $($_.MainWindowTitle)" }
    foreach ($key in 'Run', 'RunOnce') { foreach ($view in 'SOFTWARE', 'SOFTWARE\WOW6432Node') { $its = Get-Item "HKLM:\$view\Microsoft\Windows\CurrentVersion\$key" -ErrorAction SilentlyContinue; if ($its) { Write-Host "-- $view $key`: $($its.GetValueNames() -join ', ')" } } }
    Write-Host "-- busy: $((Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $_.PercentProcessorTime -gt 3 -and $_.Name -notmatch '^(Idle|_Total)$' } | ForEach-Object { "$($_.Name) $($_.PercentProcessorTime)" }) -join ', ')"
    if ($at) { Write-Host "-- Punktfunk: $((Seen).seat | ConvertTo-Json -Compress) $((& curl.exe -sSk -H "Authorization: Bearer $token" $at/status | ConvertFrom-Json).games | ConvertTo-Json -Compress)" }
    throw "NOT SO: $what"
}
function Until($seconds, [scriptblock]$so) {
    for ($i = 0; $i -lt $seconds; $i++) { if (& $so) { return $true }; Start-Sleep 1 }
    $false
}
# Which screen counts as the TV's. The companion reads the file every so often, and Windows lets nobody write it in that moment.
function Tv-Is($screen) { if (-not (Until 10 { try { Set-Content $tv $screen -ErrorAction Stop; $true } catch { $false } })) { throw "$tv cannot be written" } }
function Session($of = 'Game') { (Get-Process explorer, rest -IncludeUserName -ErrorAction SilentlyContinue | Where-Object UserName -like "*\$of" | Select-Object -First 1).SessionId }
# Of the account for games. Another program of the same name stands by for the other accounts, outside any of them.
function Resting { @(Get-Process rest -ErrorAction SilentlyContinue | Where-Object SessionId -eq $game) }
function Desktop { @(Get-Process explorer -ErrorAction SilentlyContinue | Where-Object SessionId -eq $game) }
function Console-Anew {
    $console = [Screen]::WTSGetActiveConsoleSessionId()
    Write-Host "console session $console, this job runs in session $((Get-Process -Id $PID).SessionId)"
    if ((Get-Process -Id $PID).SessionId -eq $console) { tsdiscon $console } else { rwinsta $console }
}

Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Screen {
    [DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();
    [DllImport("wtsapi32.dll", SetLastError = true)] static extern bool WTSQuerySessionInformationW(IntPtr server, uint session, int what, out IntPtr at, out int bytes);
    // 25 is WTSSessionInfoEx: Level, then SessionId, SessionState and SessionFlags; flags 0 is locked, 1 unlocked.
    public static int Flags(uint session) {
        IntPtr at; int bytes;
        if (!WTSQuerySessionInformationW(IntPtr.Zero, session, 25, out at, out bytes)) return -2;
        return Marshal.ReadInt32(at, 16);
    }
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int access, bool inherit, int id);
    [DllImport("kernel32.dll")] static extern bool GetProcessInformation(IntPtr process, int what, [In, Out] int[] how, int size);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr what);
    // Efficiency mode: ProcessPowerThrottling of PROCESS_POWER_THROTTLING_STATE, the bit for execution speed set and controlled.
    public static bool Efficiency(int id) {
        IntPtr process = OpenProcess(0x1000, false, id);
        int[] how = { 1, 0, 0 };
        bool so = GetProcessInformation(process, 4, how, 12) && (how[1] & how[2] & 1) == 1;
        CloseHandle(process);
        return so;
    }
}
'@

# A program's own page on this PC, which gives what is in the file then as the answer to everything asked there.
function Page($port, $status, $file) {
    $page = "$env:TEMP\page"
    cmd /c "`"C:\Program Files\Git\usr\bin\openssl.exe`" req -x509 -newkey rsa:2048 -nodes -keyout $page$port.key -out $page$port.crt -days 2 -subj /CN=page >nul 2>nul"
    Set-Content "$page.py" @'
import http.server, pathlib, ssl, sys
name, port, status, file = sys.argv[1:]
class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = pathlib.Path(file).read_bytes()
        self.send_response(int(status)); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    do_POST = do_PUT = do_GET
server = http.server.ThreadingHTTPServer(("0.0.0.0", int(port)), Page)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); context.load_cert_chain(name + ".crt", name + ".key")
server.socket = context.wrap_socket(server.socket, server_side=True); server.serve_forever()
'@
    Start-Process python -ArgumentList "$page.py", "$page$port", $port, $status, $file -WindowStyle Hidden
}

if ($BesideSunshine) {
    # What the setup meets on a PC with Sunshine or Apollo: a service of that name, and its page on 47990.
    New-Service SunshineService -BinaryPathName "$env:SystemRoot\System32\svchost.exe -k none" -StartupType Automatic | Out-Null
    Set-Content C:\Users\Public\sunshine.json '{"error":"Not Found","status_code":404}' -Encoding ascii
    Page 47990 404 C:\Users\Public\sunshine.json
    Must 'the stand-in for Sunshine answers on 47990' (Until 20 { (& curl.exe -sk --max-time 2 https://127.0.0.1:47990/x) -match 'Not Found' })
}

# A Steam with one game, on a second drive, as its add-on has to ask for that. The game has the number of Portal, which Steam's shop calls a
# game for one player. The stand-in for Steam notes how it was called, asks something first if it is told to, wants an administrator, starts the
# game a while later as its own child, and stays.
$steam = "${env:ProgramFiles(x86)}\Steam"
New-Item -ItemType Directory -Force "$steam\steamapps", 'D:\SteamLibrary\steamapps\common\Rehearsal' | Out-Null
Set-Content "$env:TEMP\steam.cs" @'
using System; using System.Diagnostics; using System.IO; using System.Threading;
static class Steam {
    static void Main(string[] args) {
        File.WriteAllText(@"C:\Users\Public\steam.txt", string.Join(" ", args));
        if (File.Exists(@"C:\Users\Public\ask.txt")) System.Windows.Forms.MessageBox.Show(new string('-', 80) + "\n\n\nAgree?\n\n\n", "Steam Dialog");
        try { Process.Start(new ProcessStartInfo("cmd.exe", "/c exit") { Verb = "runas", ErrorDialog = true }); } catch (System.ComponentModel.Win32Exception) { }
        Thread.Sleep(3000);
        Process.Start(new ProcessStartInfo(@"D:\SteamLibrary\steamapps\common\Rehearsal\rehearsal.exe") { UseShellExecute = false });
        Thread.Sleep(-1);
    }
}
'@
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /r:System.Windows.Forms.dll "/out:$steam\steam.exe" "$env:TEMP\steam.cs"
$valve = 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam'
New-Item -Force $valve | Set-ItemProperty -Name InstallPath -Value $steam
$may = Get-Acl $valve   # every account may write there, as Steam has it
$may.AddAccessRule([Security.AccessControl.RegistryAccessRule]::new([Security.Principal.SecurityIdentifier]'S-1-5-32-545', 'FullControl', 'ContainerInherit', 'None', 'Allow'))
Set-Acl $valve $may
# What games are built on, as Steam brings it. Of the newest kind one that is older than what Windows has, and one that is newer than any.
foreach ($one in @('vcredist', '2022', 'x64 14.0.1.0', 'vc_redist.x64.exe'), @('vcredist', '2022', 'x64 14.999.0.0', 'vc_redist.x64.exe'), @('vcredist', '2010', 'x86', 'vcredist_x86.exe'),
    @('vcredist', '2005', 'x64', 'vcredist_x64.exe'), @('DirectX', 'Jun2010', 'dxsetup', 'DXSETUP.exe'), @('DotNet', '4.0', '4.0', 'Microsoft .NET Framework 4.0.cmd'), @('OpenAL', '2.0.7.0', 'oalinst', 'oalinst.exe')) {
    $brought = "$steam\steamapps\common\Steamworks Shared\_CommonRedist\$($one[0])\$($one[1])"
    New-Item -ItemType Directory -Force $brought | Out-Null
    $list = "HKEY_LOCAL_MACHINE\Software\Valve\Steam\Apps\CommonRedist\$($one[0])\$($one[1])", "%INSTALLDIR%\_CommonRedist\$($one[0])\$($one[1])\$($one[3])" -replace '\\', '\\'
    Add-Content "$brought\installscript.vdf" "`"InstallScript`"`n{`n`t`"Run Process`"`n`t{`n`t`t`"$($one[2])`"`n`t`t{`n`t`t`t`"HasRunKey`"`t`t`"$($list[0])`"`n`t`t`t`"process 1`"`t`t`"$($list[1])`"`n`t`t}`n`t}`n}"
}
Set-Content "$steam\steamapps\libraryfolders.vdf" ("`"libraryfolders`"`n{`n`"0`"`n{`n`"path`" `"$steam`"`n`"apps`" { }`n}`n`"1`"`n{`n`"path`" `"D:\SteamLibrary`"`n`"apps`" { `"400`" `"1`" }`n}`n}" -replace '\\', '\\')
Set-Content 'D:\SteamLibrary\steamapps\appmanifest_400.acf' "`"AppState`"`n{`n`"appid`" `"400`"`n`"name`" `"Rehearsal`"`n`"StateFlags`" `"4`"`n`"installdir`" `"Rehearsal`"`n}"

# A games folder: Longshot as its launcher lays it out, with programs that say who started them and how, and a game that is not wanted.
$oot = 'D:\Games\Switch 2\OOT Recompiled'
$version = "$oot\Longshot\data\versions\v4.3.0"
$profileFolder = "$oot\Longshot\data\profiles\default"
$tools = "$oot\Longshot\cache\longshot-builder"   # with the graphics programs its launcher made ready
New-Item -ItemType Directory -Force "$version\builds\default", $profileFolder, "$tools\shaders", 'D:\Games\Switch 2\TOTK' | Out-Null
# The player's copy of the game is in a folder of an administrator's own, which 'Game' may not open.
$copy = "$env:USERPROFILE\Downloads\The Game [0400486024dec000][v131072].nup"
New-Item -ItemType Directory -Force (Split-Path $copy) | Out-Null
Set-Content -LiteralPath $copy 'the game'
Set-Content "$profileFolder\profile.json" (@{ v = 1; game = "\\?\$copy" } | ConvertTo-Json)   # the form Longshot writes
Set-Content "$oot\LongshotLauncher-v2.3.0-windows-x64.exe" 'the launcher, which is not the game'
Set-Content 'D:\Games\Switch 2\TOTK\totk.exe' 'not wanted'
Add-Type -AssemblyName System.Drawing
$picture = New-Object Drawing.Bitmap 256, 256
[Drawing.Graphics]::FromImage($picture).Clear([Drawing.Color]::ForestGreen)
$png = New-Object IO.MemoryStream
$picture.Save($png, [Drawing.Imaging.ImageFormat]::Png)
$png = $png.ToArray()
[IO.File]::WriteAllBytes("$env:TEMP\game.ico", [byte[]](0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0) + [BitConverter]::GetBytes($png.Length) + [byte[]](22, 0, 0, 0) + $png)
(New-Object Drawing.Bitmap 300, 450).Save("$oot\cover mine.png", [Drawing.Imaging.ImageFormat]::Png)
Set-Content "$env:TEMP\game.cs" @'
using System; using System.Diagnostics; using System.Drawing; using System.IO; using System.Runtime.InteropServices; using System.Text.RegularExpressions; using System.Windows.Forms;
static class Game {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadLibrary(string name);
    static void Main(string[] args) {
        string me = Process.GetCurrentProcess().MainModule.FileName, at = Path.GetDirectoryName(me);
        if (Path.GetFileName(me).ToLower() != "longshot.exe") {
            // Uses the processor as one that draws does: one that does not is taken for dead 15 s after it went on.
            var draws = new Timer { Interval = 15, Enabled = true };
            draws.Tick += delegate { for (var one = Stopwatch.StartNew(); one.ElapsedMilliseconds < 1; ) { } };
            var window = new Form { Text = "Ocarina of Time", WindowState = FormWindowState.Maximized };
            if (File.Exists(@"C:\Users\Public\window.txt")) {   // one for a controller that opens in a window
                LoadLibrary("dinput8.dll");
                window.WindowState = FormWindowState.Normal;
                window.ClientSize = new Size(640, 360);
            }
            Application.Run(window);
            return;
        }
        string copy = Regex.Match(File.ReadAllText(Path.Combine(args[1], "profile.json")), "\"game\": *\"([^\"]+)\"").Groups[1].Value.Replace(@"\\", @"\").Replace(@"\\?\", ""), read;
        try { read = File.ReadAllText(copy).Trim(); } catch (Exception e) { read = e.Message; }
        File.WriteAllText(Path.Combine(at, "started.txt"), Environment.UserName + "|" + Environment.CurrentDirectory + "|" + args[0] + "|" + args[1] + "|" + read + "|" + string.Join(" ", args, 2, args.Length - 2) + "|" + Environment.GetEnvironmentVariable("LONGSHOT_CACHE"));
        Process.Start(Path.Combine(at, @"builds\default\longshot-game.exe")).WaitForExit();
    }
}
'@
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/win32icon:$env:TEMP\game.ico" /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$version\Longshot.exe" "$env:TEMP\game.cs"
Copy-Item "$version\Longshot.exe" "$version\builds\default\longshot-game.exe"
$rehearsal = 'D:\SteamLibrary\steamapps\common\Rehearsal'
Copy-Item "$version\Longshot.exe" "$rehearsal\rehearsal.exe"
New-Item -ItemType Directory "$rehearsal\Engine\Plugins", "$rehearsal\Engine\Binaries" | Out-Null   # one of Unreal's
Set-Content "$rehearsal\Engine\Plugins\sl.dlss_g.dll" 'the name says that it brings frame generation'
& icacls.exe $rehearsal /grant '*S-1-5-11:(OI)(CI)M' /T /Q | Out-Null   # as Steam's libraries are
$own = @{ Games = 'D:\Games'; Only = 'Switch 2\OOT Recompiled'; From = $PSScriptRoot }

Write-Host '== looking only'
& $setup -Check
Must 'looking changes nothing' (-not (Get-LocalUser Game -ErrorAction SilentlyContinue) -and -not (Get-Service PunktfunkHost -ErrorAction SilentlyContinue))

Write-Host '== setting up'
& $setup -Password $password @own
Must 'the account is there and no administrator' ((Get-LocalUser Game).Enabled -and -not (Get-LocalGroupMember -SID 'S-1-5-32-544' | Where-Object Name -like '*\Game'))
Must 'its password is not in the registry' ($null -eq (Get-ItemProperty $winlogon).DefaultPassword)
$picture = [Drawing.Image]::FromFile((Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\$((Get-LocalUser Game).SID)").Image96)
Must 'it has a picture' ($picture.Width -eq 96)
$picture.Dispose()
Must 'Punktfunk runs' ((Get-Service PunktfunkHost).Status -eq 'Running')
$exe = ((Get-CimInstance Win32_Service -Filter "Name='PunktfunkHost'").PathName -replace '^"([^"]+)".*', '$1')
$token = (Get-Content "$env:ProgramData\punktfunk\mgmt-token" -Raw).Trim() -replace '^.*=', ''
$at = ((Get-Content "$env:ProgramData\punktfunk\mgmt-endpoint" -Raw).Trim() -replace '^.*=', '') + '/api/v1'
Must "Punktfunk is at $at" ($at -eq "https://127.0.0.1:$(if ($BesideSunshine) { 47991 } else { 47990 })/api/v1")

Write-Host '== the version of Longshot in use'
$rules = [Reflection.Assembly]::LoadFile('C:\ProgramData\LumaGame\play.exe').GetType('Game')
function Of-Game($name, $value) { $rules.GetMethod($name, [Reflection.BindingFlags]'NonPublic,Static').Invoke($null, [object[]]@([string]$value)) }
$all = "$env:TEMP\made up\versions"
$days = @{ v1 = -9; v3 = -8; v2 = -7; '.v4' = -6 }   # v2 was built last; .v4 is what Undo set aside
foreach ($one in $days.Keys) {
    New-Item -ItemType Directory -Force "$all\$one\builds\default" | Out-Null
    Set-Content "$all\$one\Longshot.exe" 'x'
    Set-Content "$all\$one\builds\default\longshot-game.exe" 'x'
    (Get-Item "$all\$one\builds\default\longshot-game.exe").LastWriteTimeUtc = [DateTime]::UtcNow.AddDays($days[$one])
}
Must 'the version built last starts, whichever one the list still names' (('v1', 'v2', 'v4' | Where-Object { (Of-Game InUse "$all\$_\Longshot.exe") -eq "$all\v2\Longshot.exe" }).Count -eq 3)
Must 'any other program is the one named' (('D:\Games\PC\versions\1\Game.exe', "$env:TEMP\none\versions\v1\Longshot.exe", 'steam' | Where-Object { (Of-Game InUse $_) -eq $_ }).Count -eq 3)
$named = 'v1', 'v2' | ForEach-Object { Of-Game NameOf "`"LUMAGAME_ID=own-games:z`" `"D:\Zelda\versions\$_\Longshot.exe`" --profile `"D:\Zelda\profiles\a`"" } | Select-Object -Unique
Must 'an update makes no other game of one that waits' (@($named).Count -eq 1 -and $named -like '*profiles\a*')

Write-Host '== a game at the size of the TV'
$fit = [Reflection.Assembly]::LoadFile('C:\ProgramData\LumaGame\play.exe').GetType('Fit')
function Of-Fit($name, $values) { $fit.GetMethod($name, [Reflection.BindingFlags]'NonPublic,Static').Invoke($null, [object[]]$values) }
$big = New-Object Drawing.Size 3840, 2160
foreach ($one in @(
    @('Unreal', "ResolutionSizeX=1280`r`nResolutionSizeY=720`r`nWindowPosX=-1`r`nDesiredScreenWidth=1280`r`nDesiredScreenHeight=720`r`nsg.ShadowQuality=3", "ResolutionSizeX=3840`r`nResolutionSizeY=2160`r`nWindowPosX=-1`r`nDesiredScreenWidth=3840`r`nDesiredScreenHeight=2160`r`nsg.ShadowQuality=3"),
    @('Creation', "iShadowMapResolution=2048`niSize H=1440`niSize W=2560", "iShadowMapResolution=2048`niSize H=2160`niSize W=3840"),
    @('CryEngine', '<Attr name="r_Width" value="2560"/><Attr name="r_Height" value="1440"/>', '<Attr name="r_Width" value="3840"/><Attr name="r_Height" value="2160"/>'),
    @('RAGE', '<screenWidth value="1920" /> <screenHeight value="1080" /> <refreshRateNumerator value="60" />', '<screenWidth value="3840" /> <screenHeight value="2160" /> <refreshRateNumerator value="60" />'),
    @('JSON', '{ "minWidth": 640, "minHeight": 480, "width": 1920, "height": 1080, "fov": 90 }', '{ "minWidth": 640, "minHeight": 480, "width": 3840, "height": 2160, "fov": 90 }'),
    @('one word', "resolution = 1920x1080`nvolume=100", "resolution = 3840x2160`nvolume=100"))) {
    Must "the size is found and changed in settings as $($one[0]) writes them" ((Of-Fit InSize @($one[1], $big)) -ceq $one[2])
}
Must 'settings that name no size stay as they are' ((Of-Fit InSize @("TextureWidth=1024`nTextureHeight=1024`nvolume=7", $big)) -ceq "TextureWidth=1024`nTextureHeight=1024`nvolume=7")
$bought = "$env:TEMP\a game"
$layers = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers'
New-Item -ItemType Directory -Force "$bought\Binaries" | Out-Null
'game.exe', 'launcher.exe', 'Binaries\game-Shipping.exe' | ForEach-Object { Set-Content "$bought\$_" '' }
New-Item $layers -Force | Out-Null
New-ItemProperty $layers -Name "$bought\game.exe" -Value '~ WIN8RTM' -Force | Out-Null
$its = [Activator]::CreateInstance($fit, [Reflection.BindingFlags]'Public,Instance', $null, [object[]]@('test:truth', $bought), $null)
$its.Prepare((New-Object Drawing.Size 3840, 2160)); $its.Prepare((New-Object Drawing.Size 3840, 2160))
$told = Get-ItemProperty $layers
Must 'Windows tells a game the true size of the screen, and a launcher what it told it before' ($told."$bought\game.exe" -eq '~ WIN8RTM HIGHDPIAWARE' -and $told."$bought\Binaries\game-Shipping.exe" -eq '~ HIGHDPIAWARE' -and $null -eq $told."$bought\launcher.exe")
Remove-Item $layers, $bought -Recurse
$grey32 = [Drawing.Imaging.PixelFormat]::Format32bppRgb
$chance = New-Object Random 7
$fine = New-Object Drawing.Bitmap 1026, 24, $grey32
for ($y = 0; $y -lt 24; $y++) { for ($x = 0; $x -lt 1026; $x++) { $grey = $chance.Next(256); $fine.SetPixel($x, $y, [Drawing.Color]::FromArgb($grey, $grey, $grey)) } }
function Steps($picture) { $to = [object[]]@($picture.PSObject.BaseObject, 3840, 0, 0.0); $fit.GetMethod('Steps', [Reflection.BindingFlags]'NonPublic,Static').Invoke($null, $to); $to[3] }
$is, $detail = Steps $fine
Must "a picture drawn at the size of the screen is known as that ($is)" ($is -lt 12 -and $detail -ge 1)
Must 'and black says nothing' ((Steps (New-Object Drawing.Bitmap 1026, 24, $grey32))[1] -lt 1)
$blocks = New-Object Drawing.Bitmap 1026, 24, $grey32
for ($x = 0; $x -lt 1026; $x += 5) { $grey = $chance.Next(256); $draw = [Drawing.Graphics]::FromImage($blocks); $draw.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($grey, $grey, $grey))), $x, 0, 5, 24); $draw.Dispose() }
Must 'nor does a picture that is meant to be of large blocks' ((Steps $blocks)[0] -lt 12)
foreach ($wide in 1280, 1920, 2560, 3200) {
    $by = 3840 / $wide
    $spread = New-Object Drawing.Bitmap 1026, 24, $grey32; $draw = [Drawing.Graphics]::FromImage($spread); $draw.InterpolationMode = 'Bilinear'; $draw.PixelOffsetMode = 'Half'
    $draw.DrawImage($fine, (New-Object Drawing.RectangleF 0, 0, (1026 * $by), (24 * $by)), (New-Object Drawing.RectangleF 0, 0, 1026, 24), 'Pixel'); $draw.Dispose()
    $is = (Steps $spread)[0]
    Must "one of $wide points that is spread over 3840 is known as that ($is)" ($is -ge 16)
}
Write-Host '== dark desk: what goes to the desk, and when'
# The parts that need no device (dark.cs, darkdevices.cs).
$desk = [Reflection.Assembly]::LoadFile('C:\ProgramData\LumaGame\play.exe')
function Of-Desk($type, $name, $values) { , $desk.GetType($type).GetMethod($name, [Reflection.BindingFlags]'Public,NonPublic,Static').Invoke($null, [object[]]$values) }
$report = Of-Desk Razer Packet @([byte]0x3F, [byte]0x0F, [byte]0x04, [byte[]](0, 0x1A, 255))
Must 'a report to a Razer device has openrazer''s layout and checksum' ($report.Length -eq 91 -and "$($report[0..9])" -eq '0 0 63 0 0 0 3 15 4 0' -and $report[10] -eq 0x1A -and $report[11] -eq 255 -and $report[89] -eq 0xED -and $report[90] -eq 0)
$board = [byte[]](, 0xFF * 185); $board[0] = 0x52
$out = Of-Desk Board Dark @(, $board)
Must 'the board gets no effect and no brightness in any zone, saves nothing, and keeps the rest' ($out[1] -eq 0 -and $out[5] -eq 0x83 -and $out[53] -eq 0 -and $out[57] -eq 0xFF -and $out[174] -eq 0 -and $out[178] -eq 0x83 -and $out[184] -eq 0 -and
    @(0..184 | Where-Object { $out[$_] -ne $board[$_] }).Count -eq 36)
$light = [byte[]](, 0x64 * 6476); [BitConverter]::GetBytes(2).CopyTo($light, 8)
foreach ($zone in @(76, 1, 0), @(276, 4, 1)) { [BitConverter]::GetBytes($zone[1]).CopyTo($light, $zone[0]); [BitConverter]::GetBytes($zone[2]).CopyTo($light, $zone[0] + 4) }
$out = Of-Desk Card Dark @(, $light)
Must 'the card''s zones lose their brightness, both of one that swings, and nothing else' ("$(0..6475 | Where-Object { $out[$_] -ne $light[$_] })" -eq '87 284 285')
$report = Of-Desk Keyboard Packet @(33, [byte[]](7, 3, 1, 0))
Must 'a VIA command stands behind the report''s number' ($report.Length -eq 33 -and "$($report[0..4])" -eq '0 7 3 1 0')
Must 'a monitor stands by where it may, and is else only turned down' ((Of-Desk DeskMonitor Plan @($true, 70)) -eq 'power 70' -and (Of-Desk DeskMonitor Plan @($true, -1)) -eq 'power' -and
    (Of-Desk DeskMonitor Plan @($false, 70)) -eq 'brightness 70' -and $null -eq (Of-Desk DeskMonitor Plan @($false, 0)))
function Due($on, $playing, $seconds, $streams) { Of-Desk Darkness Due @($on, $playing, [TimeSpan]::FromSeconds($seconds), $streams) }
Must 'dark only while the TV plays, streamed to, after a minute without a hand at the desk' ((Due $true $true 60 $true) -and -not (Due $false $true 60 $true) -and -not (Due $true $false 60 $true) -and -not (Due $true $true 59 $true) -and -not (Due $true $true 60 $false))
$notes = [Collections.Generic.Dictionary[string, string]]::new()
$notes['monitor \\?\DISPLAY#GSM5BD3#5&1&0#{e6f07b5f}'] = 'power 70'; $notes['mouse'] = '255 300'
$read = Of-Desk Notes Parse @((Of-Desk Notes Said @($notes)) + 'board')   # the last line cut off
Must 'what was changed is read back as it was noted' ($read.Count -eq 2 -and "$($notes.Keys | Where-Object { $read[$_] -ne $notes[$_] })" -eq '')
Must 'a resting stick is no hand, one moved is; the hat only jumps' (-not (Of-Desk DeskPads Moved @([uint16]0x30, [uint32]128, [uint32]150, [uint32]255)) -and (Of-Desk DeskPads Moved @([uint16]0x30, [uint32]128, [uint32]200, [uint32]255)) -and
    (Of-Desk DeskPads Moved @([uint16]0x39, [uint32]8, [uint32]2, [uint32]15)) -and -not (Of-Desk DeskPads Moved @([uint16]0x39, [uint32]8, [uint32]8, [uint32]15)))

function Seen { (& curl.exe -sSk -H "Authorization: Bearer $token" $at/profiles | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object display_name -eq 'Game' }
# The states LumaGame reads (`account` in game/engines/punktfunk/src/library.rs).
Must 'Punktfunk waits for the account to sign in' ((Seen).seat.state -eq 'unavailable' -and (Seen).seat.detail_id -eq 'seatline_sign_in_once')
$list = (& curl.exe -sSk -H "Authorization: Bearer $token" $at/library | ConvertFrom-Json) | ForEach-Object { $_ }
$list | ForEach-Object { Write-Host "  on the list: $($_.id) $($_.title)" }
if (-not ($list.id -contains 'steam:400')) {
    (& curl.exe -sSk -H "Authorization: Bearer $token" $at/store/catalog | ConvertFrom-Json).plugins |
        ForEach-Object { Write-Host "  add-on: $($_.id), found here $($_.detected), installed $($_.installed_version), $($_.categories)" }
    & curl.exe -sSk -H "Authorization: Bearer $token" $at/store/installed
    & curl.exe -sSk -H "Authorization: Bearer $token" $at/plugin-access
}
$portal = $list | Where-Object id -eq 'steam:400'
Must 'the Steam game on the second drive is on the list, to be started by what stands beside every game' (@($portal).Count -eq 1 -and $portal.launch.kind -eq 'exec')
$kind = ($portal.launch.args.value)[2]
if ($portal.description) { Must 'as one for one player, as its shop says' ($kind -eq 'single') } else { Write-Host "Steam's shop did not answer this time: $kind" }

$zelda = $list | Where-Object id -like 'own-games:*'
$zelda | ConvertTo-Json -Depth 6 | ForEach-Object { $_ -replace '"data:[^"]{60}[^"]*"', '"data: ..."' } | Write-Host
if (@($zelda).Count -ne 2) {
    & curl.exe -sSk -H "Authorization: Bearer $token" $at/plugin-access
    Get-Content "$env:ProgramData\punktfunk\plugin-state\own-games\*" -ErrorAction SilentlyContinue
    & $exe plugins list
}
Must 'of the games folder only the wanted game is on the list, with the way that needs no tool' (@($zelda).Count -eq 2 -and @($zelda.id -like '*-quick').Count -eq 1 -and -not ($list.title -match 'TOTK'))
$zelda = $zelda | Where-Object id -notlike '*-quick'
Must 'under its own name and console' ($zelda.title -eq 'The Legend of Zelda: Ocarina of Time' -and $zelda.platform -eq 'Switch 2')
if ($zelda.description) { Must 'with the text of the remake, not of the game it remakes' ($zelda.release_year -eq 2026 -and $zelda.description -match 'remake') }
else { Write-Host 'Wikipedia did not answer this time: no text to look at' }
# The cover from the folder, the background and the logo from the internet, and the program's own icon.
foreach ($kind in @{ portrait = '300x450'; hero = '3840x1240'; logo = '1005x399'; header = '256x256' }.GetEnumerator()) {
    $file = "$env:TEMP\$($kind.Key).png"
    & curl.exe -sSk -o $file -H "Authorization: Bearer $token" "$at/library/art/$($zelda.id)/$($kind.Key)"
    $size = try { $seen = [Drawing.Image]::FromFile($file); "$($seen.Width)x$($seen.Height)"; $seen.Dispose() } catch { 'no picture' }
    Must "Punktfunk serves its $($kind.Key), $size" ($size -eq $kind.Value)
}
& $exe ctl sessions --json
& $exe ctl pair arm --ttl 60 --json

Write-Host '== again: everything is right already'
$again = & $setup -Password $password -From $PSScriptRoot 6>&1 | Out-String   # the games folder is remembered
Write-Host $again
Must 'a second run changes nothing' ($again -notmatch '(?m)^\s+done ')
Must 'and gives a PIN' ($again -match 'PIN  \d{4} ')

# Windows is busy for minutes with what the setup put in, and a sign-in or a start meanwhile says nothing about a PC at home.
for ($waited = 0; $waited -lt 420; $waited += 10) {
    if ((Get-Counter '\Processor(_Total)\% Processor Time' -SampleInterval 10).CounterSamples[0].CookedValue -lt 12) { break }
}
Write-Host "after $waited s the machine has nothing left to do"

Write-Host '== the account signs in by itself'
quser 2>&1 | Out-String | Write-Host
Set-ItemProperty $winlogon ForceAutoLogon 1 -Type DWord   # Windows signs in once per start; this lets it happen again without one
# Runs a command in the own session of an account that is signed in.
function As-User($user, $execute, $argument, $task = "as $user") {
    $action = @{ Execute = $execute }
    if ($argument) { $action.Argument = $argument }
    Register-ScheduledTask $task -Action (New-ScheduledTaskAction @action) -Principal (New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$user" -LogonType Interactive) -Force | Out-Null
    Start-ScheduledTask $task
}
function As-Game($execute, $argument, $task = 'as Game') { As-User Game $execute $argument $task }
function As-Game-PowerShell($text) {
    As-Game 'powershell.exe' "-NoProfile -WindowStyle Hidden -EncodedCommand $([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($text)))"
}

Write-Host '== somebody else uses the PC: a second account signs in, and stays signed in'
$word = 'Bb2 another account'
New-LocalUser Owner -Password (ConvertTo-SecureString $word -AsPlainText -Force) | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member Owner
$its = (Get-ItemProperty $winlogon).DefaultUserName, (Get-ItemProperty $winlogon).DefaultDomainName
Set-ItemProperty $winlogon DefaultUserName Owner
Set-ItemProperty $winlogon DefaultDomainName $env:COMPUTERNAME
Set-ItemProperty $winlogon DefaultPassword $word
Console-Anew
Must 'the second account signs in' (Until 180 { Session Owner })
$other = Session Owner
Set-ItemProperty $winlogon ForceAutoLogon 0 -Type DWord
Set-ItemProperty $winlogon DefaultUserName $its[0]
Set-ItemProperty $winlogon DefaultDomainName $its[1]
Remove-ItemProperty $winlogon DefaultPassword
As-User Owner ping.exe '-t 127.0.0.1'
function Others { Get-Process ping -ErrorAction SilentlyContinue | Where-Object SessionId -eq $other | Select-Object -First 1 }
Must 'and has a program running' (Until 30 { Others })
$before = (Others).PriorityClass
tsdiscon $other
Start-Sleep 5
Set-ItemProperty $winlogon ForceAutoLogon 1 -Type DWord

# What installers leave behind for every account. Each notes that it was started, and for whom.
$noted = 'C:\Users\Public\starts'
New-Item -ItemType Directory $noted | Out-Null
& icacls.exe $noted /grant '*S-1-5-32-545:(OI)(CI)M' /Q | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' Rehearsal "cmd /c echo x> $noted\everybody-%USERNAME%.txt"
Set-Content "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Startup\rehearsal.cmd" "echo x> $noted\folder-%USERNAME%.txt" -Encoding ascii
Disable-ScheduledTask 'LumaGame lock on wake' | Out-Null   # it stops them, and the first time they are to start
Console-Anew
Must 'Game signs in without a hand' (Until 120 { Session })
$game = Session
Must 'it is on the screen' (Until 30 { [Screen]::WTSGetActiveConsoleSessionId() -eq $game })
Must "what starts in every account starts in this one too" (Until 180 { Test-Path "$noted\everybody-Game.txt" })
Must "and what lies in everybody's Startup folder" (Until 60 { Test-Path "$noted\folder-Game.txt" })
# Events of Windows that have a sound in this account.
function Sounding { @(Get-Item "Registry::HKEY_USERS\$((Get-LocalUser Game).SID)\AppEvents\Schemes\Apps\*\*\.Current" | Where-Object { $_.GetValue('') }).Count }
$loud = Sounding
Must "Windows has sounds for $loud of its events" ($loud -gt 0)
$hive = "Registry::HKEY_USERS\$((Get-LocalUser Game).SID)\Software\Microsoft\Windows\CurrentVersion"
Enable-ScheduledTask 'LumaGame lock on wake' | Out-Null
Start-ScheduledTask 'LumaGame lock on wake'
Must 'the companion puts an end to that' (Until 30 { (Get-ItemProperty "$hive\Policies\Explorer" -ErrorAction SilentlyContinue).DisableCurrentUserRun -eq 1 })
if (-not (Test-Path "$hive\Run")) { New-Item "$hive\Run" | Out-Null }
Set-ItemProperty "$hive\Run" Rehearsal "cmd /c echo x> $noted\own-%USERNAME%.txt"
Remove-Item "$noted\*"
function Sign-Anew {
    logoff $script:game
    Must 'it signs out' (Until 60 { (Session) -ne $script:game })
    Must 'and in again' (Until 120 { Session })
    $script:game = Session
    Must 'it is on the screen' (Until 30 { [Screen]::WTSGetActiveConsoleSessionId() -eq $script:game })
    Must 'with the program that keeps the screens black' (Until 90 { Resting })
}
# What the account for games runs a while after a sign-in: everything in its session, and what runs in its name outside.
function Uses($with) {
    Start-Sleep 90
    $mine = @(Get-Process -IncludeUserName -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $game -or $_.UserName -like '*\Game' })
    $private = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $private[[int]$_.IDProcess] = $_.WorkingSetPrivate }
    $row = [pscustomobject]@{
        with = $with; programs = $mine.Count
        committedMB = [int](($mine | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)
        privateMB = [int](($mine | ForEach-Object { $private[$_.Id] } | Measure-Object -Sum).Sum / 1MB)
        workingMB = [int](($mine | Measure-Object WorkingSet64 -Sum).Sum / 1MB)
        machineMB = [int]((Get-CimInstance Win32_PerfRawData_PerfOS_Memory).CommittedBytes / 1MB)
    }
    Write-Host "uses, $($with): $(($mine | Group-Object Name | Sort-Object Name | ForEach-Object { "$($_.Name)$(if ($_.Count -gt 1) { " x$($_.Count)" }) $([int](($_.Group | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB))" }) -join ', ')"
    $row
}
function Shell { (Get-ItemProperty "$hive\Policies\System" -ErrorAction SilentlyContinue).Shell }
Must 'the account has the companion instead of a desktop' ((Shell) -eq "$env:ProgramData\LumaGame\rest.exe")
Sign-Anew
Must 'and no desktop comes with a sign-in' (-not (Desktop))
Must 'no event of Windows has a sound in it, after a sign-out as before' (Until 30 { (Sounding) -eq 0 })
$measured = @(Uses 'the light Windows')
$starts = @(Get-ChildItem $noted -Filter *-Game.txt)   # the second account's desktop gets to that folder a minute after its own sign-in
Must "and nothing else starts by itself$($starts.Name | ForEach-Object { ", but $_" })" (-not $starts)
# The controller's Y: Windows' shortcut for the keyboard on the screen is the desktop's.
$keyboard = "[Reflection.Assembly]::LoadFile('C:\ProgramData\LumaGame\play.exe').GetType('Pad').GetMethod('Keyboard').Invoke(`$null, `$null)"
As-Game-PowerShell $keyboard
Must 'the controller opens the keyboard on the screen' (Until 20 { Get-Process osk -ErrorAction SilentlyContinue })
Start-Sleep 3
# The keyboard's window comes well after its program on a machine this slow, and until then the button cannot close it.
Must 'and closes it' (Until 3 {
    if (Get-Process osk -ErrorAction SilentlyContinue) { As-Game-PowerShell $keyboard; Start-Sleep 8 }
    -not (Get-Process osk -ErrorAction SilentlyContinue)
})

Write-Host '== the one switch gives the desktop back'
& $setup -Password $password -From $PSScriptRoot -Light off
Must 'the account has no shell of its own' (-not (Shell))
Must 'and a desktop at once' (Until 90 { Desktop })
Sign-Anew
Must 'as after every sign-in from then on' (Until 90 { Desktop })
Must "and Windows' sounds are back ($(Sounding) of $loud)" ((Sounding) -eq $loud)
$measured += Uses 'the usual desktop'
& $setup -Password $password -From $PSScriptRoot -Light on
Sign-Anew
Must 'and the switch takes it away again' (-not (Desktop))
$measured | Format-Table -AutoSize | Out-String | Write-Host
Set-ItemProperty $winlogon ForceAutoLogon 0 -Type DWord
Must 'Punktfunk calls it ready' (Until 60 { (Seen).seat.state -eq 'ready' })

Write-Host '== Punktfunk starts the game in that account'
Set-Content "$env:TEMP\start.json" (@{ app_id = $zelda.id } | ConvertTo-Json -Compress) -Encoding ascii
& curl.exe -sSk -X POST -H "Authorization: Bearer $token" -H 'Content-Type: application/json' --data-binary "@$env:TEMP\start.json" "$at/game/launch"
Must 'Longshot.exe was started' (Until 60 { Test-Path "$version\started.txt" })
$started = Get-Content "$version\started.txt" -Raw
Write-Host $started
Must "as Game, in its own folder, with the profile, and it can read the player's copy" ($started.StartsWith("Game|$version|--profile|$profileFolder|the game|"))
Must 'and the graphics programs its launcher made ready' ($started.TrimEnd().EndsWith("|$tools"))
Must 'with the settings for the TV' ($started -match '--set=\S*system/graphics:output_res=3840x2160' -and $started -match 'system/hdr:hdr=2')
Must 'the game itself runs on the screen' (Until 30 { (Get-Process longshot-game -ErrorAction SilentlyContinue).SessionId -eq $game })
$parent = (Get-CimInstance Win32_Process -Filter "Name='Longshot.exe'").ParentProcessId
Must 'started by the companion, there being no desktop, and as any program is' ((Resting).Id -contains $parent -and (Get-Process longshot-game).PriorityClass -eq 'Normal')
& curl.exe -sSk -X POST -H "Authorization: Bearer $token" -H 'Content-Type: application/json' --data-binary "@$env:TEMP\start.json" "$at/game/end"
Must 'and ends when Punktfunk is asked to end it' (Until 40 { -not (Get-Process longshot-game -ErrorAction SilentlyContinue) })

$balanced = '381b4222-f694-41f0-9685-ff5bb260df2e'
powercfg /setactive $balanced
Write-Host '== the PC rests while nobody uses it'
$rest = "$env:ProgramData\LumaGame\rest.exe"
function Front { [Screen]::WTSGetActiveConsoleSessionId() }
# Whether Windows would lock what is on the screen when the PC wakes.
function LocksOnWake { (powercfg /qh $balanced SUB_NONE CONSOLELOCK | Select-String '0x[0-9a-f]{8}')[-2].Matches[0].Value -eq '0x00000001' }
# How many of the screen's points are lit, looked at by the account itself.
function Lit {
    Remove-Item C:\Users\Public\lit.txt -ErrorAction SilentlyContinue
    As-Game-PowerShell @'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$at = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object Drawing.Bitmap $at.Width, $at.Height
[Drawing.Graphics]::FromImage($picture).CopyFromScreen($at.Location, [Drawing.Point]::Empty, $at.Size)
$picture.Save('C:\Users\Public\screen.png')   # the workflow keeps it when something is not so
$lit = 0
for ($x = 4; $x -lt $at.Width; $x += 16) { for ($y = 4; $y -lt $at.Height; $y += 16) { if ($picture.GetPixel($x, $y).GetBrightness() -gt 0.03) { $lit++ } } }
Set-Content C:\Users\Public\lit.new $lit; Move-Item C:\Users\Public\lit.new C:\Users\Public\lit.txt
'@
    if (Until 30 { Test-Path C:\Users\Public\lit.txt }) { [int](Get-Content C:\Users\Public\lit.txt) } else { -1 }
}
function Dark($what) {
    if (Until 20 { (Lit) -eq 0 }) { Write-Host "so: $what"; return }
    Write-Host "$(Lit) points of the screen are lit"
    As-Game-PowerShell 'Get-Process | Where-Object MainWindowHandle -ne 0 | ForEach-Object { "$($_.Name) $($_.Id) $($_.MainWindowTitle)" } | Set-Content C:\Users\Public\said.txt'
    Start-Sleep 6
    Get-Content C:\Users\Public\said.txt | Write-Host
    Get-CimInstance Win32_Process -Filter "Name='rest.exe'" | ForEach-Object { Write-Host "$($_.ProcessId) $($_.CommandLine)" }
    throw "NOT SO: $what"
}
# The same with a window in the middle: most of the screen is black, and not all of it.
function Dark-Around($what) {
    if (Until 20 { $lit = Lit; $lit -gt 0 -and $lit -lt 1200 }) { Write-Host "so: $what"; return }
    throw "NOT SO: $what, $(Lit) points of the screen are lit"
}
function Move-Mouse {
    As-Game-PowerShell "Add-Type -Namespace L -Name M -MemberDefinition '[DllImport(`"user32.dll`")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);'; [L.M]::mouse_event(1, 150, 0, 0, [UIntPtr]::Zero)"
}
if (-not (Until 60 { Resting })) {
    Get-ScheduledTaskInfo 'LumaGame rest' | Format-List LastRunTime, LastTaskResult | Out-String | Write-Host
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = '.NET Runtime' } -MaxEvents 3 -ErrorAction SilentlyContinue | ForEach-Object { Write-Host $_.Message }
    throw 'NOT SO: its program runs in the account'
}
Write-Host 'so: its program runs in the account'
# This machine has been on for a while, and so late a sign-in counts as one by hand. It goes on as if it had just started.
function Rest-Anew($argument) {
    if ($argument) { Disable-ScheduledTask 'LumaGame rest' | Out-Null }   # it is due every minute
    Set-Content "$env:ProgramData\LumaGame\brought" ''
    Resting | Stop-Process -Force -PassThru | Wait-Process
    if ($argument) { As-Game $rest $argument 'rests'; return }   # a task of its own, as it keeps running
    [void](Until 20 { (Get-ScheduledTask 'LumaGame rest').State -ne 'Running' })   # until Windows knows, it starts no second one
    Enable-ScheduledTask 'LumaGame rest' | Out-Null
    Start-ScheduledTask 'LumaGame rest'
}
Rest-Anew
Dark 'the screen is black'
Must 'Windows does not lock it when the PC wakes' (Until 20 { -not (LocksOnWake) })
Move-Mouse
Start-Sleep 5
Must 'what a program does with the mouse changes nothing' ((Front) -eq $game)
# This machine has no hands: from here a program's move counts as one of the desk's.
Rest-Anew 'rehearsal'
Dark 'the screen is black again'
Start-Sleep 4   # it does not listen for the first three seconds
Move-Mouse
Must 'a move at the desk brings the sign-in screen' (Until 20 { (Front) -ne $game })
Must 'the account is still signed in' ((Session) -eq $game)
Must 'Windows locks on waking now' (Until 30 { LocksOnWake })
quser 2>&1 | Out-String | Write-Host
Must 'Punktfunk calls it off the screen' (Until 60 { (Seen).seat.state -eq 'stopped' })

Write-Host '== Punktfunk brings it back, asked the way LumaGame asks'
(Get-Item "$env:ProgramData\LumaGame\brought").LastWriteTime = (Get-Date).AddMinutes(-1)   # the mark set above, which counts for 20 s
$id = (Seen).id
$asked = Get-Date
& curl.exe -sSk -X POST -H "Authorization: Bearer $token" "$at/profiles/$id/wake"
Must 'Game is on the screen again' (Until 60 { (Front) -eq $game })
Write-Host "after $([int]((Get-Date) - $asked).TotalSeconds) s"
Start-Sleep 3
Must 'and not locked' ([Screen]::Flags($game) -eq 1)
Must 'no Windows lock screen is up in it' (-not (Get-Process LogonUI -ErrorAction SilentlyContinue | Where-Object SessionId -eq $game))
Must 'Punktfunk calls it ready again' (Until 60 { (Seen).seat.state -eq 'ready' })
Write-Host "after $([int]((Get-Date) - $asked).TotalSeconds) s"
Must 'its desktop shows, as after a sign-in by hand' ((Lit) -gt 0)
Move-Mouse
Start-Sleep 5
Must 'and whoever uses it is left alone' ((Front) -eq $game)

Write-Host '== a device of the owner asks for the screen while the account rests'
Must 'Punktfunk is told what to run then' (@((& curl.exe -sSk -H "Authorization: Bearer $token" $at/hooks | ConvertFrom-Json).hooks | Where-Object run -like '*rest.exe" away').Count -eq 1)
Rest-Anew
Dark 'it rests'
As-Game $rest 'away C:\Users\Public\what-happened.json' 'away'   # as Punktfunk runs it
Must 'the sign-in screen takes its place' (Until 20 { (Front) -ne $game })
$gone = Get-Date
Must 'and it is back two minutes later, as nobody signed in' (Until 200 { (Front) -eq $game })
while (((Get-Date) - $gone).TotalSeconds -lt 130) { Start-Sleep 1 }
Rest-Anew

Write-Host '== somebody leaves the PC'
As-Game 'tsdiscon.exe'
Must 'the sign-in screen is there' (Until 20 { (Front) -ne $game })
$gone = Get-Date
Must 'two minutes later the PC rests again' (Until 200 { (Front) -eq $game })
Write-Host "after $([int]((Get-Date) - $gone).TotalSeconds) s"
Dark 'with a black screen'
Must 'not locked, now or when it wakes' ([Screen]::Flags($game) -eq 1 -and (Until 30 { -not (LocksOnWake) }))
Must 'and Play finds it ready' (Until 60 { (Seen).seat.state -eq 'ready' })
# An earlier leaving may have brought it back. This one's turn comes two minutes after it all the same, and not amid what follows.
while (((Get-Date) - $gone).TotalSeconds -lt 130) { Start-Sleep 1 }

Write-Host '== a game the TV left open, and somebody at the PC meanwhile'
function Ask($what) { & curl.exe -sSk -X POST -H "Authorization: Bearer $token" -H 'Content-Type: application/json' --data-binary "@$env:TEMP\start.json" "$at/game/$what" }
# Windows PowerShell counts one of these as none unless it is put into a list, hence @(Beside).Count.
function Beside { @(Get-CimInstance Win32_Process -Filter "Name='play.exe'" | Where-Object CommandLine -like '*Longshot.exe*') }
function Threads($program) { (Get-Process $program).Threads | ForEach-Object { if ($_.ThreadState -eq 'Wait') { "$($_.WaitReason)" } else { "$($_.ThreadState)" } } }
function Still($program) { (Open $program) -and -not (Threads $program | Where-Object { $_ -ne 'Suspended' }) }
function Noted($text) { [bool]((Get-Content C:\Users\Game\AppData\Local\LumaGame\play.txt -ErrorAction SilentlyContinue) -match $text) }
function To-Start($id) { Set-Content "$env:TEMP\start.json" (@{ app_id = $id } | ConvertTo-Json -Compress) -Encoding ascii }
function Open($program) { @(Get-Process $program -ErrorAction SilentlyContinue) }
# Two minutes after a leaving the PC rests again, whatever came between, so the one before has its turn first.
function Leave {
    while (((Get-Date) - $script:gone).TotalSeconds -lt 130) { Start-Sleep 1 }
    $script:gone = Get-Date
    As-Game 'tsdiscon.exe'
}
Rest-Anew   # as on a PC: the key Punktfunk presses for a game that starts is not one of the desk's
Dark 'the PC rests'
Ask launch
Must 'the game runs' (Until 60 { (Open longshot-game).Count -eq 1 })
$open = (Open longshot-game)[0].Id
$first = (Beside).ProcessId
Start-Sleep 5
Write-Host "its threads: $((Threads longshot-game | Group-Object | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ', ')"
Must 'and moves, with the account on the screen' ((Front) -eq $game -and -not (Still longshot-game))
Leave
Must 'it stands still once the account is off the screen' (Until 30 { Still longshot-game })
Must 'Punktfunk has started anew' (Until 60 { (Seen).seat.state -eq 'stopped' })
& curl.exe -sSk -X POST -H "Authorization: Bearer $token" "$at/profiles/$id/wake"
Must 'it goes on when the account is back' (Until 60 { (Front) -eq $game -and -not (Still longshot-game) })
Must 'and Punktfunk is ready' (Until 60 { (Seen).seat.state -eq 'ready' })
Ask launch
Must 'the next Play takes over the open game' (Until 90 { @(Beside).Count -eq 1 -and (Beside).ProcessId -ne $first })
Start-Sleep 8
Must 'which goes on, and starts no second one' ((Open longshot-game).Count -eq 1 -and (Open longshot-game)[0].Id -eq $open -and -not (Still longshot-game))
Stop-Process -Id (Beside).ProcessId -Force
Must 'when what stands beside the game is ended, something does again, and nobody plays: it stands still' (Until 60 { @(Beside).Count -eq 1 -and (Open longshot-game).Count -eq 1 -and (Still longshot-game) })
Ask launch   # for Punktfunk the game was over with that
Must 'Play goes on with it all the same' (Until 90 { @(Beside).Count -eq 1 -and (Open longshot-game).Count -eq 1 -and (Open longshot-game)[0].Id -eq $open -and -not (Still longshot-game) })
Rest-Anew   # when Play is what starts the PC, the program that lets it rest is younger than the game's start too
Start-Sleep 14   # what stands beside the game shows itself to Punktfunk after ten seconds without a TV
$resident = (Resting)[0].Id
Ask end
Must 'and it ends when Punktfunk is asked to end it' (Until 40 { (Open longshot-game).Count -eq 0 -and @(Beside).Count -eq 0 })
Start-Sleep 12   # Punktfunk ends by force what is still there after ten seconds
Must 'but what lets the PC rest does not' ((Resting).Id -eq $resident)
Stop-Process -Id $resident -Force   # Windows lists it a moment longer
Must 'which is back by itself when something does end it' (Until 90 { Resting | Where-Object Id -ne $resident })

Write-Host '== a game of Steam, with this screen for the TV'
$tv = "$env:ProgramData\LumaGame\tv-screen.txt"
$usual = Get-Content $tv
$card = (Get-CimInstance Win32_VideoController | Select-Object -First 1).Name
Write-Host "the screen is of $card"
Tv-Is $card
# Windows' own library of that name stands in for the one the setup fetches for an RTX 20 or 30.
$frames = "$env:ProgramData\LumaGame\frames"
Copy-Item "$env:SystemRoot\System32\version.dll" "$frames\MFGUnlocker.dll"
Rest-Anew
Must 'the PC runs at full speed while the TV plays' (Until 30 { (powercfg /getactivescheme) -match '8c5e7fda' })
Must 'Windows does not count it as idle meanwhile' (Until 10 { (powercfg /requests | Out-String) -match '(?s)DISPLAY:.*rest\.exe.*SYSTEM:' })
# The other account's programs give way while the TV plays, and only then.
function Stands-Back { (Others).PriorityClass -eq 'Idle' -and [Screen]::Efficiency((Others).Id) }
function As-Before { (Others).PriorityClass -eq $before -and -not [Screen]::Efficiency((Others).Id) -and -not (Test-Path "$env:ProgramData\LumaGame\aside.txt") }
Must 'the other account stands back' (Until 40 { Stands-Back })
Must "this one's programs do not" ((Resting)[0].PriorityClass -eq 'Normal')
# A TV that was given the desktop has this account with no game.
function Offered {
    Remove-Item C:\Users\Public\offer.txt -ErrorAction SilentlyContinue
    As-Game-PowerShell "Add-Type -Namespace L -Name W -MemberDefinition '[DllImport(`"user32.dll`", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);'; Set-Content C:\Users\Public\offer.txt ([L.W]::FindWindow([NullString]::Value, 'LumaGame desktop'))"
    (Until 20 { Test-Path C:\Users\Public\offer.txt }) -and "$(Get-Content C:\Users\Public\offer.txt)" -notin '', '0'
}
Must 'with no game, the TV is offered the desktop' (Until 6 { Offered })
To-Start 'steam:400'
Ask launch
Must 'Steam is asked for it, without its own window' (Until 30 { (Get-Content C:\Users\Public\steam.txt -ErrorAction SilentlyContinue) -eq '-silent -applaunch 400' })
Must 'the game runs' (Until 30 { (Open rehearsal).Count -eq 1 })
$kind = if (Noted '"400" "single"') { 'single' } else { 'online' }   # the shop may have answered since the list was looked at
Must 'it is on the TV and in front' (Until 30 { Noted 'the game is on the TV, in front' })
Must 'the administrator Steam wanted was refused, and the word about it sent away' (Noted 'Windows says: ')
Must 'Steam finds on its list what Windows has, and nothing else' ((@(Get-ChildItem "$valve\Apps\CommonRedist" -Recurse | ForEach-Object { $_.GetValueNames() } | Sort-Object) -join ', ') -eq '4.0, dxsetup, x64, x64 14.0.1.0, x86')
# What Punktfunk says of it: 'window' once it is on the screen, nothing or 'exited' when it is over. A start before that would be of one that runs.
function State($id = 'steam:400') { "$(((& curl.exe -sSk -H "Authorization: Bearer $token" $at/status | ConvertFrom-Json).games | Where-Object app_id -eq $id).state)" }
Must 'and only then on the screen for Punktfunk, which did not start it' (Until 20 { (State) -eq 'window' })
# Nothing is streamed here: a stand-in says what Punktfunk does while something is, and in the seconds the TV's screen is there after it.
function Streams($so) { [IO.File]::WriteAllText('C:\Users\Public\stream.json', "{`"video_streaming`":$so}") }
$endpoint = "$env:ProgramData\punktfunk\mgmt-endpoint"
$own = Get-Content $endpoint -Raw
Streams 'true'
Page 47995 200 C:\Users\Public\stream.json
Must 'the stand-in for the stream answers' (Until 20 { (& curl.exe -sk --max-time 2 https://127.0.0.1:47995/x) -match 'true' })
function Listen-There { [IO.File]::WriteAllText($endpoint, 'PUNKTFUNK_MGMT_URL=https://127.0.0.1:47995') }
Listen-There
Start-Sleep 5
Must 'the game goes on while the TV looks' (-not (Still rehearsal) -and -not (Noted 'the TV leaves'))
Streams 'false'
Must 'the TV has left before its screen goes' (Until 10 { Noted 'the TV leaves' })
if ($kind -eq 'single') { Must 'and the game stands still by then' (Until 10 { Still rehearsal }) }
Streams 'true'
Must 'it goes on when the TV looks again' (Until 10 { (Noted 'the TV looks again') -and -not (Still rehearsal) })
Tv-Is $usual
Leave
if ($kind -eq 'single') { Must 'it stands still once the account is off the screen' (Until 40 { Still rehearsal }) }
else { Must 'it goes on without a sound, as one that is played with others' (Until 40 { Noted 'goes on without a sound' }) }
Must 'Punktfunk has started anew here too' (Until 60 { (Seen).seat.state -eq 'stopped' })
& curl.exe -sSk -X POST -H "Authorization: Bearer $token" "$at/profiles/$id/wake"
# Punktfunk writes its own address there whenever it starts.
Must 'and moves when the account is back' (Until 60 { Listen-There; (Front) -eq $game -and -not (Still rehearsal) })
Must 'with Punktfunk ready' (Until 60 { (Seen).seat.state -eq 'ready' })
Rest-Anew
Must 'the PC runs as before without the TV' (Until 30 { (powercfg /getactivescheme) -match $balanced })
Must 'and so does the other account' (Until 40 { As-Before })
Must 'the PC may be idle again' ((powercfg /requests | Out-String) -notmatch 'rest\.exe')
$was = (Open rehearsal)[0].Id
Ask launch   # Punktfunk started anew with the change of accounts, and forgot the game
Start-Sleep 14
Must 'the next Play goes on with the open one' ((Open rehearsal).Count -eq 1 -and (Open rehearsal)[0].Id -eq $was)
Ask end
Must 'it ends when Punktfunk is asked to end it, and Steam stays' (Until 40 { (Open rehearsal).Count -eq 0 -and (Open play).Count -eq 0 -and (Open steam).Count -eq 1 })
Must 'which Punktfunk notices' (Until 20 { (State) -in '', 'exited' })
[IO.File]::WriteAllText($endpoint, $own)
Set-Content C:\Users\Public\ask.txt ''
Stop-Process -Name steam -Force
Tv-Is $card
Rest-Anew
Ask launch
Must 'what Steam asks first is on the TV' (Until 40 { Noted 'waits for an answer: steam, Steam Dialog' })
Dark-Around 'on black'
As-Game-PowerShell "(New-Object -ComObject WScript.Shell).AppActivate('Steam Dialog'); Start-Sleep 1; (New-Object -ComObject WScript.Shell).SendKeys('{ENTER}')"
Must 'and the game comes after the answer' (Until 40 { Noted 'the game is on the TV, in front' })
Ask end
Must 'which ends' (Until 40 { (Open rehearsal).Count -eq 0 -and (Open play).Count -eq 0 -and (State) -in '', 'exited' })
Must 'with frame generation beside it for the next time, if it is played alone' ((Test-Path "$rehearsal\version.dll") -eq ($kind -eq 'single'))
if ($kind -eq 'single') { Must 'and without a menu of its own' ((Get-Content "$rehearsal\MFG-Unlocker\RTX40MFG-UI.ini") -contains 'ToggleKey=135') }
# Longshot leaves Nvidia's files out: a way with frame generation gets them before its start. A file of that name stands in for them.
New-Item -ItemType Directory "$frames\streamline" | Out-Null
Set-Content "$frames\streamline\sl.interposer.dll" "Nvidia's"
$build = "$version\builds\default"
Must 'Longshot is on the list once for each way to play it' (Until 120 {
    @(& curl.exe -sSk -H "Authorization: Bearer $token" $at/library | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object id -like 'own-games:*').Count -eq 4
})
foreach ($way in '-120', '') {
    $its = "$($zelda.id)$way"
    To-Start $its
    Ask launch
    Must "Longshot runs $(if ($way) { 'with frame generation beside it' } else { 'as its makers give it, in the way that needs none' })" (Until 40 {
        (Open longshot-game).Count -eq 1 -and (Test-Path "$build\winmm.dll") -eq [bool]$way -and (Test-Path "$build\sl.interposer.dll") -eq [bool]$way -and (State $its) -eq 'window'
    })
    Ask end
    Must 'and ends' (Until 40 { (Open longshot-game).Count -eq 0 -and (Open play).Count -eq 0 -and (State $its) -in '', 'exited' })
}
Remove-Item C:\Users\Public\ask.txt
Set-Content C:\Users\Public\window.txt ''
To-Start 'steam:400'
Ask launch
Must 'a game that opens in a window is given all of the TV that its shape has room for' (Until 60 {
    if ("$(Get-Content C:\Users\Game\AppData\Local\LumaGame\play.txt -Raw)" -notmatch 'TV {X=(-?\d+),Y=(-?\d+),Width=(\d+),Height=(\d+)}') { return $false }
    $x, $y, $wide, $high = 1..4 | ForEach-Object { [int]$Matches[$_] }
    $by = [Math]::Min($wide / 640, $high / 360)
    $its = [int](640 * $by), [int](360 * $by)
    Noted "the game is on the TV, in front, {X=$($x + [Math]::Floor(($wide - $its[0]) / 2)),Y=$($y + [Math]::Floor(($high - $its[1]) / 2)),Width=$($its[0]),Height=$($its[1])}"
})
Ask end
Must 'and ends as any other' (Until 40 { (Open rehearsal).Count -eq 0 -and (Open play).Count -eq 0 -and (State) -in '', 'exited' })
Remove-Item C:\Users\Public\window.txt, C:\Users\Public\steam.txt
Remove-Item "$frames\*" -Recurse
Open steam | Stop-Process -Force
To-Start 'steam:400'
Ask launch
Must 'Steam is asked for it once more' (Until 30 { Test-Path C:\Users\Public\steam.txt })
Must 'and what the owner took back is gone before that' (-not (Get-ChildItem $rehearsal -Filter *.dll))
Ask end
Must 'one that is not there yet ends too, and Steam with it' (Until 20 { (Open play).Count -eq 0 -and (Open steam).Count -eq 0 })
Start-Sleep 5
Must 'and does not come later' ((Open rehearsal).Count -eq 0)

Write-Host '== the same game as smooth as the TV'
$scaling = 'D:\SteamLibrary\steamapps\common\Lossless Scaling'
New-Item -ItemType Directory $scaling | Out-Null
# Lossless Scaling's stand-in: its switch lays a window over the screen, and takes it away again.
Set-Content "$env:TEMP\scaling.cs" @'
using System; using System.Runtime.InteropServices; using System.Windows.Forms;
class Scaling : Form {
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr window, int id, int with, int key);
    bool on;
    Scaling() { FormBorderStyle = FormBorderStyle.None; StartPosition = FormStartPosition.Manual; Bounds = Screen.PrimaryScreen.Bounds; RegisterHotKey(Handle, 1, 0, (int)Keys.F23); }
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams { get { var made = base.CreateParams; made.ExStyle |= 0x08000088; return made; } }   // over everything, never in front
    protected override void SetVisibleCore(bool visible) { base.SetVisibleCore(visible && on); }
    protected override void WndProc(ref Message m) { if (m.Msg == 0x312) { on = !on; Visible = on; } base.WndProc(ref m); }
    static void Main() { Application.Run(new Scaling()); }
}
'@
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$scaling\LosslessScaling.exe" "$env:TEMP\scaling.cs"
Set-Content 'D:\SteamLibrary\steamapps\appmanifest_993090.acf' "`"AppState`"`n{`n`"appid`" `"993090`"`n`"name`" `"Lossless Scaling`"`n`"StateFlags`" `"4`"`n`"installdir`" `"Lossless Scaling`"`n}"
Must 'with Lossless Scaling there the game is on the list a second time' (Until 120 { @(& curl.exe -sSk -H "Authorization: Bearer $token" $at/library | ConvertFrom-Json | ForEach-Object { $_ }).id -contains 'steam:400-120' })
To-Start 'steam:400-120'
Ask launch
Must 'which begins once the game fills the TV' (Until 60 { Noted 'Lossless Scaling has begun' })
$made = ([xml](Get-Content 'C:\Users\Game\AppData\Local\Lossless Scaling\Settings.xml' -Raw)).Settings.GameProfiles.Profile
Must "and makes what the screen takes, $($made.LSFG3Target) a second" ($made.FrameGeneration -eq 'LSFG4' -and [int]$made.LSFG3Target -gt 1)
Start-Sleep 12
Must 'it is left alone from then on' ((Open LosslessScaling).Count -eq 1 -and -not (Noted 'Lossless Scaling has ended'))
$over = (Open LosslessScaling).Id
Listen-There
Start-Sleep 5
Streams 'false'
Must 'when nobody looks the one over the game is gone, and another is ready' (Until 20 { $ready = (Open LosslessScaling).Id; $ready -and $ready -ne $over })
$ready = (Open LosslessScaling).Id
Streams 'true'
Must 'which begins with the return' (Until 10 { (Open LosslessScaling).Id -eq $ready -and "$(Get-Content C:\Users\Game\AppData\Local\LumaGame\play.txt -Raw)" -match '(?s)the TV looks again.*Lossless Scaling has begun' })
Leave
Must 'nor does that one stay over the game when the account is off the screen' (Until 60 { (Open LosslessScaling).Id -ne $ready })
Must 'Punktfunk has started anew here too' (Until 60 { (Seen).seat.state -eq 'stopped' })
& curl.exe -sSk -X POST -H "Authorization: Bearer $token" "$at/profiles/$id/wake"
Must 'the account is back' (Until 60 { (Front) -eq $game -and (Seen).seat.state -eq 'ready' })
# Seen before the next Play, whose program takes the game over and writes a log of its own.
Must 'and it begins again as the game goes on' (Until 60 { Listen-There; (Open LosslessScaling).Count -eq 1 -and "$(Get-Content C:\Users\Game\AppData\Local\LumaGame\play.txt -Raw)" -match '(?s)stands still.*stands still.*the game goes on.*Lossless Scaling has begun' })
Ask launch
Start-Sleep 14
Ask end
Must 'and is gone with the game' (Until 40 { (Open rehearsal).Count -eq 0 -and (Open play).Count -eq 0 -and (Open LosslessScaling).Count -eq 0 })
[IO.File]::WriteAllText($endpoint, $own)
Tv-Is $usual

Write-Host '== what had the other account stand back ends while the TV plays'
Tv-Is $card
Rest-Anew
Must 'the other account stands back' (Until 40 { Stands-Back })
$aside = Get-CimInstance Win32_Process -Filter "Name='rest.exe'" | Where-Object CommandLine -like '* aside *'
Stop-Process -Id $aside.ProcessId -Force
Tv-Is $usual
Rest-Anew
Must 'it is back within a minute or so, and puts back what it had changed' (Until 100 { As-Before })

Write-Host '== somebody signs in by hand, and asks for the desktop'
(Get-Item "$env:ProgramData\LumaGame\brought").LastWriteTime = (Get-Date).AddMinutes(-1)
Resting | Stop-Process -Force -PassThru | Wait-Process
[void](Until 20 { (Get-ScheduledTask 'LumaGame rest').State -ne 'Running' })
Start-ScheduledTask 'LumaGame rest'
Must 'no desktop comes unasked' (-not (Desktop))
Start-Sleep 5
As-Game-PowerShell "(New-Object -ComObject WScript.Shell).AppActivate('LumaGame desktop'); Start-Sleep 1; (New-Object -ComObject WScript.Shell).SendKeys('{ENTER}')"
Start-Sleep 8
As-Game-PowerShell " Add-Type -Namespace L -Name W -MemberDefinition '[DllImport(`"user32.dll`")] public static extern IntPtr FindWindow(string c, string n);'; Set-Content C:\Users\Public\taskbar.txt ([L.W]::FindWindow('Shell_TrayWnd', `$null))"
Must 'its button brings the whole desktop, taskbar and all' (Until 60 { (Desktop) -and "$(Get-Content C:\Users\Public\taskbar.txt -ErrorAction SilentlyContinue)" -notin '', '0' })

Write-Host '== the companion cannot start'
Set-ItemProperty $winlogon ForceAutoLogon 1 -Type DWord
Disable-ScheduledTask 'LumaGame rest' | Out-Null
Resting | Stop-Process -Force -PassThru | Wait-Process
Rename-Item $rest rest.gone
logoff $game
Must 'it signs out' (Until 60 { -not (Get-Process -IncludeUserName -ErrorAction SilentlyContinue | Where-Object UserName -like '*\Game') })
Must 'and in again, to a desktop' (Until 180 { Session })
$game = Session
Rename-Item "$env:ProgramData\LumaGame\rest.gone" rest.exe
Enable-ScheduledTask 'LumaGame rest' | Out-Null
Set-ItemProperty $winlogon ForceAutoLogon 0 -Type DWord

Write-Host 'All so.'

