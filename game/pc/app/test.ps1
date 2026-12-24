# Rehearses LumaGame on the PC (docs/lumagame/pc-app.md) on a disposable Windows Server 2025 (.github/workflows/pc-setup.yml): installs
# it, tries its files as the account for games, knocks at its doors as strangers and as a paired TV, switches, restarts, kills, takes it
# away and installs it again. Run as administrator, with the path of the built program. Never run it on a PC anybody uses.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path

$work = "$env:TEMP\lumapc-rehearsal"
$data = "$env:ProgramData\LumaGame"
$pc = "$data\pc"
$helper = "$data\helper"
$frames = "$data\frames"
$installed = "$env:ProgramFiles\LumaGame\pc\lumapc.exe"
$punktfunk = "$env:ProgramData\punktfunk"
$csc = "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$curl = "$env:SystemRoot\System32\curl.exe"
# As the TV does, some requests take a certificate and its key from files. Of curl only a build with OpenSSL does; Windows' own and Git's
# take them from Windows' store alone.
$fileCurl = Get-ChildItem "$env:SystemDrive\msys64\usr\bin", "$env:SystemDrive\msys64\mingw64\bin", "$env:SystemDrive\msys64\ucrt64\bin", "$env:SystemDrive\Strawberry\c\bin", "$env:ProgramFiles\Git" -Recurse -Filter curl.exe -ErrorAction SilentlyContinue |
    Where-Object { (& $_.FullName --version | Select-Object -First 1) -match '(Open|Libre)SSL/' } | Select-Object -First 1 -ExpandProperty FullName
$openssl = "$env:ProgramFiles\Git\usr\bin\openssl.exe"
$env:CURL_SSL_BACKEND = 'openssl'
$secret = 'Rehearsal-4711-only!'
$last = ''

function Run([string]$file, [string[]]$with, [int]$seconds = 90) {
    $start = New-Object Diagnostics.ProcessStartInfo
    $start.FileName = $file
    $start.Arguments = ($with | ForEach-Object { '"' + (($_ -replace '(\\*)"', '$1$1\"') -replace '(\\+)$', '$1$1') + '"' }) -join ' '
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($start)
    $out = $process.StandardOutput.ReadToEndAsync()
    $err = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit($seconds * 1000)) { $process.Kill(); throw "NOT SO: '$file $($start.Arguments)' ends within $seconds s" }
    $process.WaitForExit()
    [pscustomobject]@{ Code = $process.ExitCode; Out = $out.Result; Err = $err.Result }
}

# What helps to understand a failure. Nothing here may fail itself.
function Tell {
    $ErrorActionPreference = 'SilentlyContinue'
    Write-Host '== what was found =='
    if ($script:last) { Write-Host "-- last asked: $script:last" }
    foreach ($log in "$pc\log.txt", "$helper\log.txt", "$work\asked.txt") {
        if (Test-Path $log) { Write-Host "-- $log"; Get-Content $log -Tail 60 | Write-Host }
    }
    Write-Host '-- services'
    Get-CimInstance Win32_Service -Filter "Name like 'LumaGamePC%'" | Format-List Name, State, StartName, ProcessId, ExitCode, PathName | Out-String -Width 300 | Write-Host
    foreach ($name in 'LumaGamePC', 'LumaGamePCHelper') {
        foreach ($query in 'qc', 'qprivs', 'qfailure') { Write-Host (Run sc.exe @($query, $name)).Out }
    }
    Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Service Control Manager' } -MaxEvents 15 | Format-List TimeCreated, Message | Out-String -Width 300 | Write-Host
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error' } -MaxEvents 5 | Format-List TimeCreated, Message | Out-String -Width 300 | Write-Host
    Write-Host '-- firewall'
    foreach ($rule in 'LumaGame PC', 'LumaGame PC TV') { Write-Host (Run netsh.exe @('advfirewall', 'firewall', 'show', 'rule', "name=$rule", 'verbose')).Out }
    Write-Host '-- permissions'
    foreach ($at in $data, $pc, "$pc\key.pem", $helper, $frames, $installed) { $said = Run icacls.exe @($at); Write-Host "$($said.Out)$($said.Err)" }
    Write-Host '-- ports'
    Get-NetTCPConnection -State Listen | Where-Object { $_.LocalPort -in 47700, 47701, 47990 } | Format-Table LocalAddress, LocalPort, OwningProcess | Out-String | Write-Host
}

function Must($what, $so) {
    if ($so) { Write-Host "so: $what"; return }
    Write-Host "NOT SO: $what"
    throw "NOT SO: $what"
}
function Until([int]$limit, [scriptblock]$test) {
    for ($tick = 0; $tick -lt $limit * 2; $tick++) { if (& $test) { return $true }; Start-Sleep -Milliseconds 500 }
    $false
}
trap { Tell; break }

# One request to the app, by default on the page's port without anything that says who asks.
function Ask([string]$path, [string[]]$with = @(), $body = $null, [int]$port = 47700, [string]$tool = $curl) {
    $answer = "$work\answer"
    $head = "$work\headers"
    Remove-Item $answer, $head -ErrorAction SilentlyContinue
    $all = @('-sSk', '--max-time', '30', '-o', $answer, '-D', $head, '-w', '%{http_code}') + $with
    if ($null -ne $body) {
        [IO.File]::WriteAllText("$work\body", (ConvertTo-Json $body -Compress -Depth 5))
        $all += @('-H', 'Content-Type: application/json', '--data-binary', "@$work\body")
    }
    $said = Run $tool ($all + "https://127.0.0.1:$port$path")
    $text = ''
    if (Test-Path $answer) { $text = [IO.File]::ReadAllText($answer) }
    $headers = ''
    if (Test-Path $head) { $headers = [IO.File]::ReadAllText($head) }
    $json = $null
    if ($text.StartsWith('{') -or $text.StartsWith('[')) { $json = ConvertFrom-Json $text }
    $script:last = "port $port $path -> $($said.Out) $($said.Err) $text"
    [pscustomobject]@{ Status = [int]('0' + $said.Out.Trim()); Text = $text; Headers = $headers; Json = $json; Err = $said.Err }
}
function Service($name) { Get-CimInstance Win32_Service -Filter "Name='$name'" }
function Running($name) { (Service $name).State -eq 'Running' }
# Both services run and the page's port answers a stranger as it should.
function Up { Until 40 { (Running 'LumaGamePCHelper') -and (Running 'LumaGamePC') -and (Ask '/api/v1/now').Status -eq 401 } }
# A one-time code, as the window on this PC gets one.
function Code {
    $said = Run $installed @('code')
    $script:last = "lumapc code -> $($said.Code) $($said.Out) $($said.Err)"
    if ($said.Code -ne 0 -or $said.Out -notmatch '/first/([^\s/]+)') { throw "NOT SO: 'lumapc code' gives an address ($($script:last))" }
    $Matches[1]
}
# What the window on this PC sends with every request after its code.
function Window {
    $got = Ask "/first/$(Code)"
    Must 'the code lets the window in' ($got.Status -eq 303)
    $cookie = [regex]::Match($got.Headers, '(?im)^set-cookie:\s*(lumapc=[^;\r\n]+)').Groups[1].Value
    Must 'and gives it its cookie' ($cookie)
    '-H', "Cookie: $cookie", '-H', 'Origin: https://127.0.0.1:47700'
}
function Marks {
    $rules = @(Get-NetFirewallRule -DisplayName 'LumaGame PC*' | Sort-Object DisplayName | ForEach-Object {
            "$($_.DisplayName) | $($_.Direction) $($_.Action) $($_.Profile) | $(($_ | Get-NetFirewallPortFilter).Protocol) $(($_ | Get-NetFirewallPortFilter).LocalPort) | $(($_ | Get-NetFirewallApplicationFilter).Program) | $(($_ | Get-NetFirewallAddressFilter).RemoteAddress)"
        })
    $services = @('LumaGamePC', 'LumaGamePCHelper' | ForEach-Object { $s = Service $_; "$($s.Name) $($s.StartName) $($s.StartMode) $($s.PathName)" })
    ($rules + $services + "certificate $((Get-FileHash "$pc\cert.pem").Hash)" + "settings $((Get-Content -Raw "$pc\settings.json") -replace '\s')") -join "`n"
}
function DeviceIds($with) { @((Ask '/api/v1/devices' $with).Json.'in' | ForEach-Object id | Sort-Object) -join ' ' }
function ChangeIds($with) { @((Ask '/api/v1/changes' $with).Json | ForEach-Object id) -join ' ' }

Add-Type -AssemblyName System.Core
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.ComponentModel; using System.Runtime.InteropServices; using System.Security.Principal; using System.Text;
public static class Rehearsal {
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool LogonUserW(string user, string domain, string password, int type, int provider, out IntPtr token);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(int access, bool inherit, int process);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr process, int access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool GetTokenInformation(IntPtr token, int what, IntPtr at, int length, out int needed);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool LookupPrivilegeNameW(string system, IntPtr luid, StringBuilder name, ref int length);

    public static IntPtr LogOn(string user, string password) {
        IntPtr token;
        if (!LogonUserW(user, ".", password, 2, 0, out token)) throw new Win32Exception();
        return token;
    }
    public static void Close(IntPtr handle) { CloseHandle(handle); }

    // 1 is TokenUser, 2 TokenGroups, 3 TokenPrivileges.
    static IntPtr Token(int id, int what) {
        IntPtr process = OpenProcess(0x1000, false, id);
        if (process == IntPtr.Zero) throw new Win32Exception();
        IntPtr token;
        if (!OpenProcessToken(process, 8, out token)) throw new Win32Exception();
        CloseHandle(process);
        int length;
        GetTokenInformation(token, what, IntPtr.Zero, 0, out length);
        IntPtr at = Marshal.AllocHGlobal(length);
        if (!GetTokenInformation(token, what, at, length, out length)) throw new Win32Exception();
        CloseHandle(token);
        return at;
    }
    public static string User(int id) { return new SecurityIdentifier(Marshal.ReadIntPtr(Token(id, 1))).Value; }
    public static string[] Groups(int id) {
        IntPtr at = Token(id, 2);
        List<string> groups = new List<string>();
        for (int i = 0; i < Marshal.ReadInt32(at); i++) groups.Add(new SecurityIdentifier(Marshal.ReadIntPtr(at, IntPtr.Size + i * 2 * IntPtr.Size)).Value);
        return groups.ToArray();
    }
    public static string[] Privileges(int id) {
        IntPtr at = Token(id, 3);
        List<string> privileges = new List<string>();
        for (int i = 0; i < Marshal.ReadInt32(at); i++) {
            StringBuilder name = new StringBuilder(256);
            int length = name.Capacity;
            if (!LookupPrivilegeNameW(null, new IntPtr(at.ToInt64() + 4 + i * 12), name, ref length)) throw new Win32Exception();
            privileges.Add(name.ToString());
        }
        return privileges.ToArray();
    }
}
'@

# Runs the block with the rights of the account for games. Only .NET calls belong in it.
function AsGame([scriptblock]$block) {
    $logon = [Rehearsal]::LogOn('Game', $secret)
    $identity = [Security.Principal.WindowsIdentity]::new($logon)
    $context = $identity.Impersonate()
    try { & $block } finally { $context.Undo(); $identity.Dispose(); [Rehearsal]::Close($logon) }
}
# 'allowed', 'refused', or what else came of the attempt.
function Attempt([scriptblock]$attempt) {
    try { & $attempt | Out-Null; 'allowed' }
    catch {
        $cause = $_.Exception
        while ($cause.InnerException) { $cause = $cause.InnerException }
        if ($cause -is [UnauthorizedAccessException]) { 'refused' } else { "$($cause.GetType().Name): $($cause.Message)" }
    }
}
# Opens a pipe of the app with the rights the program itself asks for.
function OpenPipe([string]$name) {
    $pipe = New-Object IO.Pipes.NamedPipeClientStream -ArgumentList '.', $name, ([IO.Pipes.PipeAccessRights]0x12019b), ([IO.Pipes.PipeOptions]::None),
        ([Security.Principal.TokenImpersonationLevel]::Identification), ([IO.HandleInheritability]::None)
    try { $pipe.Connect(3000) } finally { $pipe.Dispose() }
}

Write-Host '== 1: the stand-ins =='
Must 'this runs as administrator' (([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator))
Must 'this machine has no LumaGame yet' (-not (Service 'LumaGamePC') -and -not (Service 'LumaGamePCHelper') -and -not (Test-Path $data))
Must 'Steam is not on this PC' (-not (Test-Path "${env:ProgramFiles(x86)}\Steam"))
foreach ($tool in $csc, $curl, $fileCurl, $openssl) { Must "$tool is there" (Test-Path $tool) }
New-Item -ItemType Directory -Force $work, $frames, $punktfunk | Out-Null

New-LocalUser -Name Game -Password (ConvertTo-SecureString $secret -AsPlainText -Force) | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member Game
Must 'Game is an account without administrator rights' (-not (Get-LocalGroupMember -SID 'S-1-5-32-544' | Where-Object Name -like '*\Game'))

# A library with a version, so the part for frame generation shows one.
[IO.File]::WriteAllText("$work\unlocker.cs", '[assembly: System.Reflection.AssemblyFileVersion("1.8.1.0")] public static class Unlocker { }')
$said = Run $csc @('/nologo', '/target:library', "/out:$frames\MFGUnlocker.dll", "$work\unlocker.cs")
Must "the stand-in for frame generation is built: $($said.Out)" ($said.Code -eq 0)
[IO.File]::WriteAllText("$frames\MFGUnlocker.ini", 'rehearsal')

# Punktfunk: its three files in the form the real one writes, and a server that answers what they promise.
$certificate = New-SelfSignedCertificate -DnsName localhost -CertStoreLocation Cert:\LocalMachine\My -NotAfter (Get-Date).AddDays(2)
$key = [guid]::NewGuid().ToString('N')
[IO.File]::WriteAllText("$punktfunk\mgmt-endpoint", "PUNKTFUNK_MGMT_URL=https://127.0.0.1:47990`n")
[IO.File]::WriteAllText("$punktfunk\mgmt-token", "PUNKTFUNK_MGMT_TOKEN=$key`n")
[IO.File]::WriteAllText("$punktfunk\native-cert.pem", "-----BEGIN CERTIFICATE-----`n$([Convert]::ToBase64String($certificate.RawData, 'InsertLineBreaks'))`n-----END CERTIFICATE-----`n")
[IO.File]::WriteAllText("$work\health.json", '{"version":"0.49.0"}')
[IO.File]::WriteAllText("$work\status.json", '{"video_streaming":true,"stream":{"width":3840,"height":2160,"fps":120,"bitrate_kbps":80000,"codec":"hevc"},"sessions":[{"id":1,"hdr":true,"client_name":"Rehearsal TV","uptime_s":60}],"games":[{"session_id":1,"app_id":"steam:400","title":"Portal","state":"window"}]}')
[IO.File]::WriteAllText("$work\library.json", '[{"id":"steam:400","store":"steam","title":"Portal","art":{},"launch":{"kind":"exec","value":"play","args":[{"name":"args","value":"steam"},{"name":"args","value":"400"},{"name":"args","value":"single"},{"name":"args","value":"C:\\Games\\Portal"}]},"stats":{"last_played_unix_ms":1700000000000}}]')
[IO.File]::WriteAllText("$work\clients.json", '[]')
[IO.File]::WriteAllText("$work\punktfunk.cs", @'
using System; using System.IO; using System.Net; using System.Net.Security; using System.Net.Sockets; using System.Security.Authentication;
using System.Security.Cryptography.X509Certificates; using System.Text; using System.Threading;
static class Punktfunk {
    static string folder, key;
    static X509Certificate2 certificate;
    static readonly object one = new object();
    static void Main(string[] args) {
        folder = args[0]; key = args[2];
        X509Store store = new X509Store(StoreName.My, StoreLocation.LocalMachine);
        store.Open(OpenFlags.ReadOnly);
        certificate = store.Certificates.Find(X509FindType.FindByThumbprint, args[1], false)[0];
        TcpListener listener = new TcpListener(IPAddress.Loopback, 47990);
        listener.Start();
        while (true) {
            TcpClient client = listener.AcceptTcpClient();
            ThreadPool.QueueUserWorkItem(delegate { Answer(client); });
        }
    }
    static void Note(string line) { lock (one) File.AppendAllText(Path.Combine(folder, "asked.txt"), DateTime.UtcNow.ToString("HH:mm:ss ") + line + "\r\n"); }
    static void Answer(TcpClient client) {
        try {
            using (client) using (SslStream tls = new SslStream(client.GetStream())) {
                client.ReceiveTimeout = client.SendTimeout = 5000;
                tls.AuthenticateAsServer(certificate, false, SslProtocols.Tls12, false);
                byte[] buffer = new byte[4096];
                string head = "";
                while (head.IndexOf("\r\n\r\n") < 0) {
                    int read = tls.Read(buffer, 0, buffer.Length);
                    if (read == 0) break;
                    head += Encoding.ASCII.GetString(buffer, 0, read);
                }
                string[] first = head.Split('\r')[0].Split(' ');
                string path = first.Length > 1 ? first[1] : "";
                string file = path == "/api/v1/health" ? "health.json" : path == "/api/v1/status" ? "status.json"
                    : path == "/api/v1/library" ? "library.json" : path == "/api/v1/native/clients" ? "clients.json" : null;
                string status = head.IndexOf("Authorization: Bearer " + key + "\r\n") < 0 ? "401 Unauthorized" : file == null ? "404 Not Found" : "200 OK";
                byte[] body = status == "200 OK" ? File.ReadAllBytes(Path.Combine(folder, file)) : new byte[0];
                byte[] top = Encoding.ASCII.GetBytes("HTTP/1.1 " + status + "\r\nContent-Length: " + body.Length + "\r\nConnection: close\r\n\r\n");
                tls.Write(top, 0, top.Length);
                tls.Write(body, 0, body.Length);
                tls.Flush();
                Note(path + " " + status);
                // The end is said first and the other side waited for: closing on unread bytes would throw the answer away.
                client.Client.Shutdown(SocketShutdown.Send);
                try { while (client.Client.Receive(buffer) > 0) { } } catch (SocketException) { }
            }
        } catch (Exception e) { Note(e.GetType().Name + ": " + e.Message); }
    }
}
'@)
$said = Run $csc @('/nologo', "/out:$work\punktfunk.exe", "$work\punktfunk.cs")
Must "the stand-in for Punktfunk is built: $($said.Out)" ($said.Code -eq 0)
$standin = Start-Process "$work\punktfunk.exe" -ArgumentList "`"$work`"", $certificate.Thumbprint, $key -WindowStyle Hidden -PassThru
Must 'the stand-in for Punktfunk answers on 47990' (Until 20 { (Run $curl @('-sk', '--max-time', '5', '-H', "Authorization: Bearer $key", 'https://127.0.0.1:47990/api/v1/health')).Out -match '0\.49\.0' })

Write-Host '== 2: setup =='
# As the PC gets it: setup.ps1's part for the app.
. "$PSScriptRoot\setup-part.ps1"
$said = SetUpByScript $Exe
Write-Host $said
Must 'setup.ps1 puts it in' (-not $script:wrong)
Must 'both services run and the page answers' (Up)
$said = Run $installed @('setup', '--name', 'pc.test')
Must "a name more is kept: $($said.Out)$($said.Err)" ($said.Code -eq 0)
Restart-Service LumaGamePC
Must 'and counts after a restart' (Up)
Must 'the program is in Program Files' (Test-Path $installed)
Must 'the service runs as NT SERVICE\LumaGamePC' ((Service 'LumaGamePC').StartName -eq 'NT SERVICE\LumaGamePC')
Must 'the helper is set to run as the system' ((Service 'LumaGamePCHelper').StartName -eq 'LocalSystem')
[Diagnostics.Process]::EnterDebugMode()
$id = (Service 'LumaGamePC').ProcessId
$groups = [Rehearsal]::Groups($id)
$privileges = [Rehearsal]::Privileges($id)
Write-Host "service: user $([Rehearsal]::User($id)), groups $groups, privileges $privileges"
Must "the service's process is its own account's" ([Rehearsal]::User($id) -eq ([Security.Principal.NTAccount]'NT SERVICE\LumaGamePC').Translate([Security.Principal.SecurityIdentifier]).Value)
Must 'it has no administrator group' ($groups -notcontains 'S-1-5-32-544')
Must 'and only the privilege to pass through folders' (($privileges -join ',') -eq 'SeChangeNotifyPrivilege')
Must "the helper's process is the system's" ([Rehearsal]::User((Service 'LumaGamePCHelper').ProcessId) -eq 'S-1-5-18')

$marks = Marks
Write-Host $marks
foreach ($rule in @{ Name = 'LumaGame PC'; Port = 47700 }, @{ Name = 'LumaGame PC TV'; Port = 47701 }) {
    $found = @(Get-NetFirewallRule -DisplayName $rule.Name -ErrorAction SilentlyContinue)
    Must "there is one firewall rule '$($rule.Name)'" ($found.Count -eq 1)
    Must "it lets in, on private networks only" ("$($found[0].Enabled) $($found[0].Direction) $($found[0].Action) $($found[0].Profile)" -eq 'True Inbound Allow Private')
    $port = $found[0] | Get-NetFirewallPortFilter
    Must "TCP $($rule.Port) only" ("$($port.Protocol) $($port.LocalPort)" -eq "TCP $($rule.Port)")
    Must 'to the installed program only' (($found[0] | Get-NetFirewallApplicationFilter).Program -eq $installed)
    Must 'from the local subnet only' ("$(($found[0] | Get-NetFirewallAddressFilter).RemoteAddress)" -eq 'LocalSubnet')
}
Must 'it has its entry in the Start menu' (Test-Path $menu)

# A device from before the second setup, to see that it is kept.
$window = Window
$devices = DeviceIds $window
Must "the window is in: $devices" ($devices)
# With a service stopped, setup.ps1 puts all of it in again.
Stop-Service LumaGamePC
$said = SetUpByScript $Exe
Write-Host $said
Must 'a second setup goes through' (-not $script:wrong)
Must 'both services run again' (Up)
Must "it changes no rule, service, certificate or setting:`n$(Marks)" ((Marks) -eq $marks)
Must 'it keeps the devices' ((DeviceIds $window) -eq $devices)
Must 'the Start menu entry is still there' (Test-Path $menu)
$readers = @((Get-Acl "$pc\key.pem").Access | ForEach-Object { $_.IdentityReference.Value })
Must "only the service may read the certificate's key: $readers" (($readers -join ',') -eq 'NT SERVICE\LumaGamePC')

Write-Host '== 3: the account for games =='
$private = @(Get-ChildItem -Recurse -Force -File $pc, $helper | ForEach-Object FullName)
Write-Host "private files: $private"
foreach ($file in "$pc\key.pem", "$pc\devices.json", "$pc\settings.json", "$helper\owner.txt") { Must "$file is there to be tried" ($private -contains $file) }
Must 'the attempts are made as Game' ((AsGame { [Security.Principal.WindowsIdentity]::GetCurrent().Name }) -like '*\Game')
foreach ($file in "$frames\MFGUnlocker.dll", $installed) {
    $got = AsGame { Attempt { [IO.File]::ReadAllBytes($file) } }
    Must "Game may read $file, which shows that its attempts work ($got)" ($got -eq 'allowed')
}
foreach ($file in $private) {
    $got = AsGame { Attempt { [IO.File]::ReadAllBytes($file) } }
    Must "Game may not read $file ($got)" ($got -eq 'refused')
}
foreach ($folder in $pc, $helper) {
    $got = AsGame { Attempt { [IO.Directory]::GetFiles($folder) } }
    Must "Game may not list $folder ($got)" ($got -eq 'refused')
}
foreach ($target in "$data\game.txt", "$frames\game.txt", "$pc\game.txt", "$(Split-Path $installed)\game.txt") {
    $got = AsGame { Attempt { [IO.File]::WriteAllText($target, 'x') } }
    Must "Game may not write $target ($got)" ($got -eq 'refused')
}
foreach ($target in "$frames\MFGUnlocker.dll", $installed) {
    $got = AsGame { Attempt { [IO.File]::OpenWrite($target).Dispose() } }
    Must "Game may not change $target ($got)" ($got -eq 'refused')
}
$got = Attempt { OpenPipe 'LumaGamePC-code' }
Must "an administrator may open the pipe for the first code, which shows that opening works ($got)" ($got -eq 'allowed')
$got = Attempt { OpenPipe 'LumaGamePC-helper' }
Must "not even an administrator may open the helper's pipe ($got)" ($got -eq 'refused')
foreach ($name in 'LumaGamePC-code', 'LumaGamePC-helper') {
    $got = AsGame { Attempt { OpenPipe $name } }
    Must "Game may not open the pipe $name ($got)" ($got -eq 'refused')
}

Write-Host '== 4: the door =='
Must 'without anything, /now is 401' ((Ask '/api/v1/now').Status -eq 401)
Must 'under a wrong name it is 403' ((Ask '/api/v1/now' @('-H', 'Host: evil.example')).Status -eq 403)
Must 'under the name given to setup it is known' ((Ask '/api/v1/now' @('-H', 'Host: pc.test:47700')).Status -eq 401)
Must 'from another site it is 403, even with the cookie' ((Ask '/api/v1/now' ($window[0], $window[1], '-H', 'Origin: https://evil.example')).Status -eq 403)
$code = Code
$first = Ask "/first/$code"
Must "a code's address lets in" ($first.Status -eq 303 -and $first.Headers -match '(?im)^set-cookie:\s*lumapc=')
$again = Ask "/first/$code"
Must "and only once ($($again.Status))" ($again.Status -ne 303 -and $again.Headers -notmatch '(?im)^set-cookie:')
$window = Window

$now = Ask '/api/v1/now' $window
Write-Host "/now: $($now.Text)"
Must 'with the cookie, /now is 200' ($now.Status -eq 200)
Must "it names this PC" ($now.Json.pc.name -eq [Net.Dns]::GetHostName())
Must 'it says there is no card to report, on a machine without an Nvidia card' (($now.Json.PSObject.Properties.Name -contains 'card') -and $null -eq $now.Json.card)
Must 'it reports processor and memory' ($now.Json.processor.name -and $now.Json.memory.total_mb -gt 1000 -and $now.Json.memory.used_mb -le $now.Json.memory.total_mb)
Must 'it has what Punktfunk says is played' ($now.Json.playing.title -eq 'Portal' -and $now.Json.stream.width -eq 3840)
$got = Ask '/api/v1/parts' $window
Write-Host "/parts: $($got.Text)"
Must '/parts is 200 and has frame generation and Punktfunk with their versions' ($got.Status -eq 200 -and
    @($got.Json | Where-Object { $_.id -eq 'frames' -and $_.installed -eq '1.8.1' -and $_.state -ne 'off' }).Count -eq 1 -and
    @($got.Json | Where-Object { $_.id -eq 'stream' -and $_.installed -eq '0.49.0' }).Count -eq 1)
$got = Ask '/api/v1/games' $window
Must '/games is 200 and has the game of the library' ($got.Status -eq 200 -and @($got.Json | Where-Object { $_.title -eq 'Portal' }).Count -eq 1)
Must '/changes is 200' ((Ask '/api/v1/changes' $window).Status -eq 200)
$got = Ask '/api/v1/devices' $window
Must '/devices is 200 and knows which device asks' ($got.Status -eq 200 -and @($got.Json.'in' | Where-Object { $_.me }).Count -eq 1)
$got = Ask '/api/v1/parts/frames/off' @($window[0], $window[1], '-X', 'POST')
Must 'a change by cookie that does not say where it comes from is 403' ($got.Status -eq 403 -and (Test-Path "$frames\MFGUnlocker.dll"))

$asked = Ask '/api/v1/pair' -body @{ name = 'Rehearsal remote'; kind = 'tv' }
Must 'one who is not in may ask to be let in' ($asked.Status -eq 200 -and $asked.Json.id -and $asked.Json.code)
Must 'and hears that it has to wait' ((Ask "/api/v1/pair/$($asked.Json.id)").Json.state -eq 'waiting')
$waiting = @((Ask '/api/v1/devices' $window).Json.asking | Where-Object { $_.name -eq 'Rehearsal remote' })
Must 'the window sees it ask, with the same code' ($waiting.Count -eq 1 -and $waiting[0].code -eq $asked.Json.code)
Must 'the window lets it in' ((Ask "/api/v1/devices/$($waiting[0].id)/allow" @($window + '-X', 'POST')).Status -eq 200)
$got = Ask "/api/v1/pair/$($asked.Json.id)"
Must 'it is given its token' ($got.Json.state -eq 'allowed' -and $got.Json.token)
$remote = '-H', "Authorization: Bearer $($got.Json.token)"
Must 'and the token works' ((Ask '/api/v1/now' $remote).Status -eq 200)
$entry = @((Ask '/api/v1/devices' $window).Json.'in' | Where-Object { $_.name -eq 'Rehearsal remote' })
Must 'the window ends the device' ($entry.Count -eq 1 -and (Ask "/api/v1/devices/$($entry[0].id)" @($window + '-X', 'DELETE')).Status -eq 200)
Must 'and its token works no more' ((Ask '/api/v1/now' $remote).Status -eq 401)

$got = Ask '/api/v1/devices' $window -body @{ name = 'Rehearsal agent' }
Must 'the window makes a token for an agent' ($got.Status -eq 200 -and $got.Json.token)
$agent = '-H', "Authorization: Bearer $($got.Json.token)"
Must 'the agent may read' ((Ask '/api/v1/now' $agent).Status -eq 200)
$got = Ask '/api/v1/ideas' $agent -body @{ title = 'Rehearsal'; text = 'Nothing to do.'; advice = 'do' }
Must 'it may suggest' ($got.Status -eq 200 -and @($got.Json | Where-Object { $_.title -eq 'Rehearsal' -and $_.by -eq 'Rehearsal agent' }).Count -eq 1)
$got = Ask '/api/v1/parts/frames/off' @($agent + '-X', 'POST')
Must 'and not change' ($got.Status -eq 403 -and (Test-Path "$frames\MFGUnlocker.dll"))

$page = Ask '/'
Must 'the page is 200 for anybody' ($page.Status -eq 200)
Must 'with its rule about what it may load' ($page.Headers -match "(?im)^content-security-policy:\s*default-src 'self'")
Must 'and it is the built page' ($page.Text -match '<script' -and $page.Text -notmatch 'This build has no page')

foreach ($i in 1..5) { $null = Ask "/first/wrong$i" }
$got = Ask "/first/$(Code)"
Must "after five wrong asks even a good code is refused ($($got.Status))" ($got.Status -eq 429)
Must 'and nobody may ask to be let in' ((Ask '/api/v1/pair' -body @{ name = 'Late'; kind = 'tv' }).Status -eq 429)
Must 'while those who are in stay in' ((Ask '/api/v1/now' $window).Status -eq 200)

Write-Host "== 5: the TV's way in =="
Write-Host (Run $fileCurl @('--version')).Out
foreach ($name in 'tv', 'stranger') {
    $said = Run $openssl @('req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-days', '2', '-subj', '/CN=punktfunk-client', '-keyout', "$work\$name.key", '-out', "$work\$name.pem")
    Must "a certificate for '$name' is made: $($said.Err)" ($said.Code -eq 0)
}
$said = Run $openssl @('x509', '-in', "$work\tv.pem", '-outform', 'DER', '-out', "$work\tv.der")
Must "the TV's certificate is read: $($said.Err)" ($said.Code -eq 0)
$fingerprint = (Get-FileHash "$work\tv.der" -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$work\clients.json", "[{`"fingerprint`":`"$fingerprint`",`"name`":`"Rehearsal TV`",`"expires_unix`":null}]")
# This curl takes what follows a colon in the certificate's name for a password.
function Shows($who) { '--cert', ("$work/$who.pem" -replace '\\', '/' -replace ':', '\:'), '--key', "$work\$who.key" }
$tv = Shows 'tv'
$got = Ask '/api/v1/now' $tv -port 47701 -tool $fileCurl
Must "the paired TV reads /now with its certificate ($($got.Status))" ($got.Status -eq 200 -and $got.Json.pc.name -and $got.Json.processor.name)
Must 'and nothing else there' ((Ask '/api/v1/parts' $tv -port 47701 -tool $fileCurl).Status -eq 404)
Must 'not even asking to be let in' ((Ask '/api/v1/pair' $tv -body @{ name = 'TV'; kind = 'tv' } -port 47701 -tool $fileCurl).Status -eq 404)
Must "the page's port does not look at certificates" ((Ask '/api/v1/now' $tv -tool $fileCurl).Status -eq 401)
$got = Ask '/api/v1/now' (Shows 'stranger') -port 47701 -tool $fileCurl
Must "a certificate that is not paired gets 401 ($($got.Status))" ($got.Status -eq 401)
$got = Ask '/api/v1/now' -port 47701 -tool $fileCurl
Must "and none at all gets no answer ($($got.Status))" ($got.Status -eq 0)

Write-Host '== 6: the switch for frame generation =='
$got = Ask '/api/v1/parts/frames/off' @($window + '-X', 'POST')
Must "off is 200 ($($got.Status))" ($got.Status -eq 200)
Must 'the folder stays and is empty' ((Test-Path $frames) -and @(Get-ChildItem -Force $frames).Count -eq 0)
Must 'what was in it is set aside' ((Test-Path "$data\frames.off\MFGUnlocker.dll") -and (Test-Path "$data\frames.off\MFGUnlocker.ini"))
Must 'and the part says off' (@($got.Json | Where-Object { $_.id -eq 'frames' -and $_.state -eq 'off' }).Count -eq 1)
$got = Ask '/api/v1/parts/frames/on' @($window + '-X', 'POST')
Must 'on brings it back' ($got.Status -eq 200 -and (Test-Path "$frames\MFGUnlocker.dll") -and (Test-Path "$frames\MFGUnlocker.ini"))
$changes = @((Ask '/api/v1/changes' $window).Json | ForEach-Object { $_ })
Write-Host ($changes | Format-Table id, what, from, to, by, undo | Out-String)
Must 'both are in /changes, the newest first' ($changes.Count -eq 2 -and "$($changes[0].from) $($changes[0].to), $($changes[1].from) $($changes[1].to)" -eq 'off on, on off' -and $changes[0].what -eq 'Frame generation')
$got = Ask "/api/v1/changes/$($changes[0].id)/undo" @($window + '-X', 'POST')
Must 'Undo switches it off again' ($got.Status -eq 200 -and -not (Test-Path "$frames\MFGUnlocker.dll") -and (Test-Path "$data\frames.off\MFGUnlocker.dll"))
Must 'and that is a change of its own' (@($got.Json | ForEach-Object { $_ }).Count -eq 3)
Must 'on once more' ((Ask '/api/v1/parts/frames/on' @($window + '-X', 'POST')).Status -eq 200 -and (Test-Path "$frames\MFGUnlocker.dll"))

Write-Host '== an update of frame generation, and Undo =='
# The real release before the newest: from here to the end of this part it is the maker's own files that are moved.
Invoke-WebRequest 'https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.8.0/MFGUnlocker-v1.8.0.zip' -OutFile "$work\unlocker.zip" -UseBasicParsing
Expand-Archive "$work\unlocker.zip" "$work\unlocker" -Force
Copy-Item "$work\unlocker\MFGUnlocker.dll" "$frames\MFGUnlocker.dll" -Force
$old = (Get-FileHash "$frames\MFGUnlocker.dll").Hash
function Frames { @((Ask '/api/v1/parts' $window).Json | ForEach-Object { $_ } | Where-Object id -eq 'frames')[0] }
# Waits until nothing runs on the part and it has this version.
function Settled($version) { Until 180 { $part = Frames; if ($part.failed) { throw "NOT SO: the update works ($($part.failed))" }; $null -eq $part.progress -and $part.installed -eq $version } }
$played = Get-Content -Raw "$work\status.json"
function Nobody-Plays { [IO.File]::WriteAllText("$work\status.json", '{"video_streaming":false,"stream":null,"sessions":[],"games":[]}') }
# The newest versions are not asked about while somebody plays.
Nobody-Plays
$got = Ask '/api/v1/parts/check' @($window + '-X', 'POST')
$newest = (Frames).newest
Must "$newest is the newest ($($got.Status))" ($got.Status -eq 200 -and $newest -and $newest -ne '1.8.0')
Must 'and 1.8.0 is in use' (Until 20 { (Frames).installed -eq '1.8.0' })
[IO.File]::WriteAllText("$work\status.json", $played)
$got = Ask '/api/v1/parts/frames/update' $window -body @{ version = $newest }
Must "nothing is updated while somebody plays ($($got.Status) $($got.Text))" ($got.Status -eq 409 -and (Get-FileHash "$frames\MFGUnlocker.dll").Hash -eq $old)
Nobody-Plays
$got = Ask '/api/v1/parts/frames/update' $window -body @{ version = '0.0.1' }
Must "nor to a version that is not the newest ($($got.Status))" ($got.Status -eq 409)
$got = Ask '/api/v1/parts/frames/update' $window -body @{ version = $newest }
Must "the update is taken on ($($got.Status) $($got.Text))" ($got.Status -eq 200)
Must "and puts $newest in" (Settled $newest)
Must 'which is another file' ((Get-FileHash "$frames\MFGUnlocker.dll").Hash -ne $old)
Must 'Undo is offered' (@((Frames).can) -contains 'undo')
Must 'the list of changes has it, with its Undo' (Until 20 {
        $change = @((Ask '/api/v1/changes' $window).Json | ForEach-Object { $_ })[0]
        "$($change.what) | $($change.detail) | $($change.from) | $($change.to) | $($change.undo)" -eq "Frame generation | Updated | 1.8.0 | $newest | True"
    })
$got = Ask '/api/v1/parts/frames/undo' @($window + '-X', 'POST')
Must "Undo is taken on ($($got.Status) $($got.Text))" ($got.Status -eq 200)
Must 'and puts 1.8.0 back' (Settled '1.8.0')
Must 'the very file it was' ((Get-FileHash "$frames\MFGUnlocker.dll").Hash -eq $old)
Must 'which is a change of its own, and the update has no Undo any more' (Until 20 {
        $two = @((Ask '/api/v1/changes' $window).Json | ForEach-Object { $_ })[0..1]
        "$($two[0].detail) $($two[0].from) $($two[0].to) $($two[0].undo), $($two[1].detail) $($two[1].undo)" -eq "Update undone $newest 1.8.0 False, Updated False"
    })
Must 'nothing of the download is left' (-not (Test-Path "$helper\update"))
[IO.File]::WriteAllText("$work\status.json", $played)

Write-Host "== the PC's games =="
# A made-up Steam with one game whose update waits. Nobody is signed in as Game here, so what Steam would be told is
# refused; the program's own tests carry it out.
$steam = "$work\Steam"
$registered = 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam'
Must 'no Steam is registered here' (-not (Test-Path $registered))
New-Item -ItemType Directory -Force "$steam\steamapps\common\Portal" | Out-Null
[IO.File]::WriteAllText("$steam\steam.exe", '')
$manifest = "$steam\steamapps\appmanifest_400.acf"
[IO.File]::WriteAllText($manifest, '"AppState" { "appid" "400" "name" "Portal" "installdir" "Portal" "StateFlags" "6" "SizeOnDisk" "1000000" "BytesToDownload" "5000" }')
New-Item -Force $registered | Out-Null
New-ItemProperty $registered -Name InstallPath -Value $steam | Out-Null
$said = (Get-FileHash $manifest).Hash
$got = Ask '/api/v1/shelf' $tv -port 47701 -tool $fileCurl
Must "the paired TV reads the shelf ($($got.Status) $($got.Text))" ($got.Status -eq 200)
$portal = @($got.Json.games | Where-Object id -eq 'steam:400')
Must 'it has the game with its size, its drive and the update that waits' ($portal.Count -eq 1 -and $portal[0].title -eq 'Portal' -and $portal[0].bytes -eq 1000000 -and
    $portal[0].drive -eq 'C' -and $portal[0].newer.bytes -eq 5000 -and $portal[0].can -contains 'update')
Must 'and the drive with its room' (@($got.Json.drives | Where-Object { $_.id -eq 'C' -and $_.free -gt 0 -and $_.takes }).Count -eq 1)
foreach ($why in 'Not while somebody plays.', 'Sign in as Game on the PC first.') {
    foreach ($action in 'update', 'remove') {
        $got = Ask "/api/v1/shelf/steam%3A400/$action" @($tv + '-X', 'POST') -port 47701 -tool $fileCurl
        Must "$action is refused: $why ($($got.Status) $($got.Text))" ($got.Status -eq 409 -and $got.Json.error -eq $why)
    }
    Nobody-Plays
}
Must 'and nothing of the game is touched' ((Get-FileHash $manifest).Hash -eq $said -and (Test-Path "$steam\steamapps\common\Portal"))
Must 'the window reads the shelf too' ((Ask '/api/v1/shelf' $window).Status -eq 200)
Must 'an agent that may only read changes nothing' ((Ask '/api/v1/shelf/steam%3A400/check' @($agent + '-X', 'POST')).Status -eq 403)
Remove-Item $registered -Recurse
Remove-Item $steam -Recurse
[IO.File]::WriteAllText("$work\status.json", $played)

Write-Host '== 7: restarts =='
$devices = DeviceIds $window
$changes = ChangeIds $window
Stop-Service LumaGamePC
Stop-Service LumaGamePCHelper
Start-Service LumaGamePCHelper
Start-Service LumaGamePC
Must 'both services run after a restart' (Up)
Must 'the devices are kept' ((DeviceIds $window) -eq $devices)
Must 'the changes are kept' ((ChangeIds $window) -eq $changes)

$id = (Service 'LumaGamePC').ProcessId
Stop-Process -Id $id -Force
Must "Windows starts the service again after its process is killed" (Until 60 { (Service 'LumaGamePC').ProcessId -notin 0, $id })
Must 'and it serves' (Up)
Must 'with its devices' ((DeviceIds $window) -eq $devices)
$id = (Service 'LumaGamePCHelper').ProcessId
Stop-Process -Id $id -Force
Must "Windows starts the helper again after its process is killed" (Until 60 { (Service 'LumaGamePCHelper').ProcessId -notin 0, $id })
Must 'both run' (Up)
Must 'the service reaches the helper again' (Until 20 { (Ask '/api/v1/now' $window).Json.playing.title -eq 'Portal' })
Must 'and the helper still gives codes' (Code)

Write-Host '== 8: a minute of nothing =='
function Use($name) {
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$((Service $name).ProcessId)"
    [pscustomobject]@{ Name = $name; MB = [math]::Round($process.WorkingSetSize / 1MB, 1); PrivateMB = [math]::Round($process.PrivatePageCount / 1MB, 1); Seconds = ($process.KernelModeTime + $process.UserModeTime) / 1e7 }
}
$before = @((Use 'LumaGamePC'), (Use 'LumaGamePCHelper'))
Start-Sleep 60
foreach ($then in $before) {
    $is = Use $then.Name
    Write-Host "$($is.Name): $($is.MB) MB working set, $($is.PrivateMB) MB private, $([math]::Round($is.Seconds - $then.Seconds, 3)) s of processor time in the minute, $([math]::Round($is.Seconds, 2)) s since it started"
    Must "$($is.Name) takes under 40 MB" ($is.MB -gt 0 -and $is.MB -lt 40)
}

Write-Host '== 9: remove, and setup again =='
$marks = Marks
$said = & "$PSScriptRoot\..\setup.ps1" -RemoveApp 6>&1 | Out-String
Write-Host $said
Must 'setup.ps1 -RemoveApp says it is removed' ($said -match 'is removed')
# 1060 is Windows' number for a service that does not exist.
Must 'the services are gone' (Until 30 { (Run sc.exe @('query', 'LumaGamePC')).Code -eq 1060 -and (Run sc.exe @('query', 'LumaGamePCHelper')).Code -eq 1060 })
Must 'the firewall rules are gone' (-not (Get-NetFirewallRule -DisplayName 'LumaGame PC*' -ErrorAction SilentlyContinue))
Must 'the program is gone' (-not (Test-Path $installed))
Must 'the page answers no more' ((Ask '/api/v1/now').Status -eq 0)
foreach ($file in "$pc\devices.json", "$pc\changes.jsonl", "$pc\cert.pem", "$pc\key.pem", "$frames\MFGUnlocker.dll") { Must "$file stays" (Test-Path $file) }
$said = SetUpByScript $Exe
Write-Host $said
Must 'setup installs it again' (-not $script:wrong -and (Up))
Must "as it was, with the same certificate:`n$(Marks)" ((Marks) -eq $marks)
Must 'and finds the devices again' ((DeviceIds $window) -eq $devices)
Must 'and the changes' ((ChangeIds $window) -eq $changes)

Write-Host "== 10: lumapc open =="
# No window can be looked at here: what would be started is printed instead.
$said = Run $installed @('open', '--print')
Write-Host "$($said.Out)$($said.Err)"
Must 'open --print ends with 0' ($said.Code -eq 0)
$lines = @($said.Out -split '\r?\n' | Where-Object { $_ })
Must 'it would start Edge' ($lines[0] -like '*\msedge.exe')
$address = @($lines | Where-Object { $_ -match '^--app=https://localhost:47700/first/[^/\s]+$' })
Must 'at an address with a code' ($address.Count -eq 1)
Must "with the PC's own profile and certificate key" ((@($lines | Where-Object { $_ -eq "--user-data-dir=$env:LOCALAPPDATA\LumaGame\window" }).Count -eq 1) -and (@($lines | Where-Object { $_ -match '^--ignore-certificate-errors-spki-list=[A-Za-z0-9+/]{43}=$' }).Count -eq 1))
Must 'and the code lets in' ((Ask "/first/$($address[0] -replace '^.*/first/', '')").Status -eq 303)

# As a virus scanner takes a program away: stopped, its services removed and its file deleted.
$take = {
    param($installed)
    foreach ($service in 'LumaGamePC', 'LumaGamePCHelper') { sc.exe stop $service | Out-Null; sc.exe delete $service | Out-Null }
    for ($tick = 0; $tick -lt 60 -and (Test-Path $installed); $tick++) { Start-Sleep -Milliseconds 500; Remove-Item $installed -Force -ErrorAction SilentlyContinue }
}
function ServiceProcess { (Get-CimInstance Win32_Service -Filter "Name='LumaGamePC'").ProcessId }

Write-Host '== 11: an update that is taken away within its first minute =='
$update = "$helper\update"
New-Item -ItemType Directory -Force $update | Out-Null
Copy-Item $installed "$update\now.exe" -Force
Copy-Item $Exe "$update\next.exe" -Force
Remove-Item "$update\done", "$update\back" -ErrorAction SilentlyContinue
$before = ServiceProcess
# As the helper starts it.
$swap = Start-Process powershell.exe "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File `"$(Split-Path $installed)\swap.ps1`" -Update `"$update`"" -PassThru -WindowStyle Hidden
$null = $swap.Handle   # without it, Windows PowerShell has no exit code to give
Must 'the new one is put in and runs' (Until 90 { (ServiceProcess) -notin 0, $before -and (Up) })
& $take $installed
Must 'swap.ps1 ends with 0' ($swap.WaitForExit(180000) -and $swap.ExitCode -eq 0)
Must 'the one before runs again' ((Test-Path $installed) -and (Up))
Must 'and says that the new one was taken away' ((Get-Content "$update\back" -Raw) -match 'took the new version away' -and -not (Test-Path "$update\done"))

Write-Host '== 12: setup.ps1 says when Defender takes it =='
Remove-App
# Defender's answers are made up: nothing here is a thing it would take.
function Get-MpThreatDetection { [pscustomobject]@{ ThreatID = 1; LastThreatStatusChangeTime = Get-Date; Resources = @("file:_$installed") } }
function Get-MpThreat { [pscustomobject]@{ ThreatName = 'Trojan:Win32/Rehearsal' } }
$taking = Start-Job -ArgumentList $installed, $take.ToString() {
    param($installed, $take)
    # Once setup.ps1 has it running.
    while (-not (Test-Path $installed) -or @(Get-Service LumaGamePC, LumaGamePCHelper -ErrorAction SilentlyContinue | Where-Object Status -eq 'Running').Count -ne 2) { Start-Sleep 1 }
    & ([scriptblock]::Create($take)) $installed
}
$said = SetUpByScript $Exe
Write-Host $said
Remove-Item function:Get-MpThreatDetection, function:Get-MpThreat
Must 'the job took it' ((Wait-Job $taking -Timeout 60).State -eq 'Completed')
Must "one sentence names what Defender said" ($script:wrong.Count -eq 1 -and $said -match 'Windows Defender took it away as Trojan:Win32/Rehearsal')
Must 'and no rest of it stays' (-not (Get-Service LumaGamePC, LumaGamePCHelper -ErrorAction SilentlyContinue) -and -not (Test-Path (Split-Path $installed)) -and
    -not (Test-Path $menu) -and -not (Get-NetFirewallRule -DisplayName 'LumaGame PC*' -ErrorAction SilentlyContinue))
Must 'what it knows about the PC stays' (Test-Path "$pc\cert.pem")

Stop-Process -Id $standin.Id -Force
Write-Host 'All of it is so.'
exit 0
