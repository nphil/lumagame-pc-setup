// While the TV plays, the other accounts on the PC stand back: Windows runs their programs when the games leave it a core, and slowly
// (efficiency mode). None is stopped, so chats, downloads and updates go on. `rest.exe aside NAME` runs as the system, for the account games run
// in may not touch another's programs.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Threading;

static class Aside {
    /// Held by the resting program (rest.cs) while the TV plays. It goes with that program, however it ends.
    public const string Tv = @"Global\LumaGame TV";
    const int Normal = 0x20, Below = 0x4000, Above = 0x8000, Idle = 0x40;

    /// What was changed, and how it was: the time it began, then a line for each program. Only administrators may write it.
    static readonly string note = Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "aside.txt");

    public static void Run(string name) {
        bool first;
        using (new Mutex(true, @"Global\LumaGame aside", out first)) {
            if (!first) return;
            // After the PC started again every program in the note is gone.
            if (File.Exists(note) && Since() < DateTime.UtcNow.ToFileTimeUtc() - (long)Native.GetTickCount64() * 10000) File.Delete(note);
            for (int playing = 0; !Light.Off;) {
                EventWaitHandle tv;
                if (EventWaitHandle.TryOpenExisting(Tv, out tv)) {
                    tv.Close();
                    if (playing++ % 5 == 0) StandBack(name);   // programs start while the TV plays, too
                } else {
                    playing = 0;
                    if (File.Exists(note)) Return(name);
                }
                Thread.Sleep(2000);
            }
            if (File.Exists(note)) Return(name);
        }
    }

    static long Since() {
        long since;
        var lines = File.ReadAllLines(note);
        return lines.Length > 0 && long.TryParse(lines[0], out since) ? since : 0;
    }

    static void StandBack(string name) {
        if (!File.Exists(note)) File.WriteAllText(note, DateTime.UtcNow.ToFileTimeUtc() + Environment.NewLine);
        ForOthers(name, delegate(Process program, IntPtr its, long created) {
            int priority = GetPriorityClass(its);
            // What runs above the others on purpose, or stands back by itself, is left alone.
            if (priority != Normal && priority != Below && priority != Above) return;
            var was = new Throttling { Version = 1 };
            if (!GetProcessInformation(its, 4, ref was, 12)) was.Control = was.State = 0;
            File.AppendAllText(note, program.Id + " " + created + " " + priority + " " + was.Control + " " + was.State + " " + program.ProcessName + Environment.NewLine);
            SetPriorityClass(its, Idle);
            Throttle(its, 1, 1);
        });
    }

    static void Return(string name) {
        long since = Since();
        var was = new Dictionary<int, string[]>();
        var lines = File.ReadAllLines(note);
        for (int i = 1; i < lines.Length; i++) {
            var words = lines[i].Split(' ');
            // The first line of a program says how it was; a later one only that it came up again by itself.
            if (words.Length > 4 && !was.ContainsKey(int.Parse(words[0]))) was.Add(int.Parse(words[0]), words);
        }
        ForOthers(name, delegate(Process program, IntPtr its, long created) {
            string[] then;
            if (was.TryGetValue(program.Id, out then) && long.Parse(then[1]) == created) {
                if (GetPriorityClass(its) == Idle) SetPriorityClass(its, int.Parse(then[2]));
                Throttle(its, int.Parse(then[3]), int.Parse(then[4]));
            } else if (created > since && GetPriorityClass(its) == Idle) {
                // What a program that stood back started was born standing back, and would stay so.
                SetPriorityClass(its, Normal);
                Throttle(its, 0, 0);
            }
        });
        File.Delete(note);
    }

    static void Throttle(IntPtr program, int control, int state) {
        var now = new Throttling { Version = 1, Control = control, State = state };
        SetProcessInformation(program, 4, ref now, 12);   // ProcessPowerThrottling; 1 is the speed Windows runs it at
    }

    delegate void Doing(Process program, IntPtr its, long created);

    /// Every program of an account that is signed in and is not `name`, apart from what it runs as an administrator: a fan's or a card's tuning.
    static void ForOthers(string name, Doing what) {
        int games = Accounts.SessionOf(name);
        var accounts = new Dictionary<int, SecurityIdentifier>();
        foreach (var program in Process.GetProcesses()) {
            int session = program.SessionId;
            if (session == 0 || session == games) continue;
            SecurityIdentifier whose;
            if (!accounts.TryGetValue(session, out whose)) {
                IntPtr token;
                if (WTSQueryUserToken(session, out token)) {
                    using (var account = new WindowsIdentity(token)) whose = account.User;
                    CloseHandle(token);
                }
                accounts.Add(session, whose);
            }
            if (whose == null) continue;   // the sign-in screen
            var its = OpenProcess(0x1200, false, program.Id);   // to ask about it and to set it
            if (its == IntPtr.Zero) continue;
            long created, ended, kernel, user;
            IntPtr its_token;
            if (GetProcessTimes(its, out created, out ended, out kernel, out user) && OpenProcessToken(its, 8, out its_token)) {
                int elevated, size;
                using (var account = new WindowsIdentity(its_token))
                    if (account.User == whose && GetTokenInformation(its_token, 20, out elevated, 4, out size) && elevated == 0) what(program, its, created);
                CloseHandle(its_token);
            }
            CloseHandle(its);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Throttling { public int Version, Control, State; }

    [DllImport("wtsapi32.dll")] static extern bool WTSQueryUserToken(int session, out IntPtr token);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int access, bool inherit, int number);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern bool GetProcessTimes(IntPtr program, out long created, out long ended, out long kernel, out long user);
    [DllImport("kernel32.dll")] static extern int GetPriorityClass(IntPtr program);
    [DllImport("kernel32.dll")] static extern bool SetPriorityClass(IntPtr program, int priority);
    [DllImport("kernel32.dll")] static extern bool GetProcessInformation(IntPtr program, int what, ref Throttling how, int size);
    [DllImport("kernel32.dll")] static extern bool SetProcessInformation(IntPtr program, int what, ref Throttling how, int size);
    [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr program, int access, out IntPtr token);
    [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr token, int what, out int value, int size, out int needed);
}
