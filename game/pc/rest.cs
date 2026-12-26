// What the account games run in shows while nobody uses the PC: black screens. A start from the TV then finds the account in front, with no
// change of it, which costs 12 s or more; a key or a move of the mouse at the desk brings Windows' sign-in screen. The PC falls
// asleep when it always did. setup.ps1 compiles this, play.cs, frames.cs, pad.cs, light.cs, aside.cs, dark.cs, darkdevices.cs and native.cs with
// the C# 5 compiler every Windows has and registers its uses:
//   rest.exe             in that account, from its sign-in on; as its shell too, instead of Windows' desktop (light.cs); while the TV plays
//                        and nobody is at the desk, the desk goes dark (dark.cs)
//   rest.exe aside NAME  as the system: the other accounts stand back while the TV plays (aside.cs)
//   play.exe play GAME   in that account, as what the streaming program starts for a game: punktfunk/*/package.json, `exec`
//   play.exe beside GAME the same for a game that is open and has nobody beside it any more
//   rest.exe bring NAME  as the system, two minutes after somebody left the screen or locked it: the account back in front
//   rest.exe lock NAME   as the system, whenever an account comes to the screen or leaves it: Windows locks what is in front when the PC
//                        wakes, except this account, whose lock the TV would show; and from its next sign-in on nothing starts in it by itself,
//                        and what light.cs sets there
// play.exe is a copy of rest.exe. With a game Punktfunk ends every program of the companion's name that started after Play, and the one that
// stays does when the PC was off: Play is what starts the PC then.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

static class Program {
    [STAThread]
    static void Main(string[] args) {
        if (args.Length == 2 && args[0] == "bring") { Accounts.Bring(args[1]); return; }
        if (args.Length == 2 && args[0] == "lock") { Accounts.Lock(args[1]); Accounts.StartsNothing(args[1]); return; }
        if (args.Length == 2 && args[0] == "aside") { Aside.Run(args[1]); return; }
        if (args.Length > 0 && args[0] == "away") { Accounts.GiveWay(); return; }   // Punktfunk adds the name of a file with what happened
        if (args.Length > 1 && (args[0] == "play" || args[0] == "beside")) {
            Native.SetProcessDpiAwarenessContext(new IntPtr(-4));
            bool isNew = args[0] == "play";
            string command = Game.After(Game.After(Environment.CommandLine));   // the game and its arguments, as they came
            var words = new string[args.Length - 1];
            Array.Copy(args, 1, words, 0, words.Length);
            if (isNew) Log.Anew();
            Log.Say(args[0] + " " + command + "; screens: " + string.Join(", ", Native.Screens()));
            // The window first: until another game is closed the player may think better of this one.
            var play = new Play(!isNew);
            play.Show();
            var game = Game.LeftOpen(command, words);
            if (game == null) {
                if (!isNew) return;
                play.Darken();
                game = Game.Start(command, words);
                if (game == null) return;
            }
            play.Beside(game);
            Application.Run(play);
            return;
        }
        bool first;
        using (new Mutex(true, Rest.Title, out first)) {
            if (!first) return;
            Native.SetProcessDpiAwarenessContext(new IntPtr(-4));   // per monitor: sizes are pixels, so black covers all of each screen
            // A task starts a program below normal, and what that starts inherits it: games, and the desktop.
            Process.GetCurrentProcess().PriorityClass = ProcessPriorityClass.Normal;
            // Windows would show its notices, and every program's, on the TV over the game.
            Registry.SetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\PushNotifications", "ToastEnabled", 0);
            Native.LetLoad();
            Application.Run(new Rest(args.Length == 1 && args[0] == "rehearsal"));
        }
    }
}

/// A window nobody sees, which hears the desk and keeps the black ones.
class Rest : Form {
    enum Use { Away, Resting, Playing, ByHand }

    public const string Title = "LumaGame rest";
    /// What the program beside a game tells this one is on the TV: the game alone, or black with something on it. With `Updates` comes how far it
    /// is, with the two behind it the window: one that is smaller than the screen, and one the controller is the mouse for.
    public const int Plays = 0, Nothing = 1, Soon = 2, StartsAnew = 3, Updates = 4, Small = 5, Asks = 6, NeedsTheDesk = 7;
    public static void Tell(int what, IntPtr more) { Native.PostMessageW(Native.FindWindowW(null, Title), 0x8000, new IntPtr(what), more); }

    /// A mouse on a desk that shakes reports a few of these by itself.
    const int Steps = 100;
    /// Devices report things of their own while the PC wakes and while screens come and go.
    static readonly TimeSpan Settling = TimeSpan.FromSeconds(3);
    static readonly TimeSpan Forgotten = TimeSpan.FromMinutes(10);
    /// At the end of a stream the TV's screen is there for a second longer than it is the main one.
    static readonly TimeSpan Ending = TimeSpan.FromSeconds(3);

    readonly bool rehearsal;
    readonly List<Black> blacks = new List<Black>();
    readonly System.Windows.Forms.Timer second = new System.Windows.Forms.Timer { Interval = 1000 };
    readonly byte[] input = new byte[64];
    readonly DeskPads pads = new DeskPads();
    Darkness darkness;
    Use use;
    DateTime deafUntil;
    DateTime? changed;
    int steps, seconds;
    /// What stands on the TV's black screen, `null` while it has none, and the window before it.
    string onTv;
    IntPtr before;
    /// Whether this account was signed in to without Windows' desktop.
    readonly bool shell = Light.IsShell();
    /// The offer of the desktop, and how many looks in a row found the TV with this account and no game beside it.
    Desk desk;
    int alone;
    EventWaitHandle tvPlays;

    /// In a `rehearsal` a program's input counts too: the machine it runs on has no hands.
    public Rest(bool rehearsal) {
        this.rehearsal = rehearsal;
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        Text = Title;
    }

    protected override void SetVisibleCore(bool value) {
        if (!IsHandleCreated) CreateHandle();
        base.SetVisibleCore(false);
    }

    protected override void OnHandleCreated(EventArgs e) {
        base.OnHandleCreated(e);
        var devices = new[] { new Native.RawDevice(2, Handle), new Native.RawDevice(6, Handle) };   // mice, keyboards
        if (!Native.RegisterRawInputDevices(devices, 2, Marshal.SizeOf(typeof(Native.RawDevice)))) throw new Win32Exception();
        Native.WTSRegisterSessionNotification(Handle, 0);
        darkness = new Darkness();
        if (shell) Light.HideMinimized();
        second.Tick += delegate {
            steps = 0;
            if (shell) OfferDesktop();
            foreach (var black in blacks) black.StayInFront();
            if (++seconds % 30 == 0) Game.LookAfter();
            if (use == Use.Playing && DateTime.UtcNow - changed > Ending) {
                changed = null;
                Native.TvFirst();
            }
            if (use == Use.ByHand && Native.Idle() > Forgotten) Become(Use.Resting);
        };
        second.Start();
        // Windows signs the account in when the PC starts. Later than that it was done by hand, by someone who wants to see it.
        bool atStart = Native.GetTickCount64() < 5 * 60 * 1000;
        bool here = Native.WTSGetActiveConsoleSessionId() == Process.GetCurrentProcess().SessionId;
        Become(!here ? Use.Away : TvIsThere() ? Use.Playing : atStart || Accounts.Brought() ? Use.Resting : Use.ByHand);
    }

    protected override void WndProc(ref Message m) {
        switch (m.Msg) {
            case 0x00FF: Heard(m.LParam); break;                                                       // WM_INPUT
            case 0x007E: BeginInvoke(new Action(ScreensChanged)); break;                               // WM_DISPLAYCHANGE
            case 0x8000: Told((int)m.WParam, m.LParam); break;
            case Darkness.Message: darkness.Light(); break;                                            // from `rest.exe away`
            case 0x0016: if (m.WParam != IntPtr.Zero) darkness.Light(); break;                         // WM_ENDSESSION: Windows signs out
            case 0x0218:                                                                               // WM_POWERBROADCAST
                if ((int)m.WParam == 4) darkness.Light();                                              // going to sleep
                if ((int)m.WParam == 0x12 || (int)m.WParam == 7) {                                     // awake again
                    Settle();
                    darkness.Resume();
                }
                break;
            case 0x02B1:                                                                               // WM_WTSSESSION_CHANGE
                if ((int)m.WParam == 1) Become(TvIsThere() ? Use.Playing : Accounts.Brought() ? Use.Resting : Use.ByHand);
                if ((int)m.WParam == 2) Become(Use.Away);
                break;
        }
        base.WndProc(ref m);
    }

    protected override void OnFormClosed(FormClosedEventArgs e) {
        darkness.Light();
        base.OnFormClosed(e);
    }

    void Settle() {
        steps = 0;
        deafUntil = DateTime.UtcNow + Settling;
    }

    void Become(Use next) {
        use = next;
        AtFullSpeed(next == Use.Playing);
        if (next == Use.Playing) Sound.All();   // a game that lost the TV took its loudspeaker's volumes along; the PC's desktop may be next
        Light.KeepScreen(next == Use.Playing);
        if (next == Use.Playing && tvPlays == null) tvPlays = new EventWaitHandle(false, EventResetMode.ManualReset, Aside.Tv);
        else if (next != Use.Playing && tvPlays != null) {
            tvPlays.Close();
            tvPlays = null;
        }
        changed = DateTime.UtcNow;
        Settle();
        DeskPads.Listen(Handle, next == Use.Playing);
        darkness.Playing(next == Use.Playing);
        Cover();
    }

    /// "High performance" while the TV plays: with Windows' usual plan Zelda's longest frames took 44 to 62 ms, with that one 19 to 21 (RTX 3080,
    /// i7-12700K). The plan from before is noted down, for this program may be ended while the TV plays.
    static void AtFullSpeed(bool on) {
        var fast = new Guid("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
        string note = Log.At("plan.txt");
        var now = Native.Plan;
        if (on && now != fast) {
            Directory.CreateDirectory(Path.GetDirectoryName(note));
            File.WriteAllText(note, now.ToString());
            Native.Plan = fast;
        } else if (!on && File.Exists(note)) {
            Native.Plan = new Guid(File.ReadAllText(note));
            File.Delete(note);
        }
    }

    /// Without a desktop there is nothing to use after a sign-in by hand, nor on a TV that was given the desktop: that is an entry of its list
    /// which starts nothing, so no game's program stands beside it.
    void OfferDesktop() {
        bool desktop = Light.HasDesktop;
        // To look through the programs costs, and mostly a game runs: every 5 s, and every second only while the offer stands.
        if (use != Use.Playing || desktop) alone = 0;
        else if (desk != null || seconds % 5 == 0) {
            int session = Process.GetCurrentProcess().SessionId;
            alone = Array.Exists(Process.GetProcessesByName("play"), p => p.SessionId == session) ? 0 : alone + 1;
        }
        bool wanted = !desktop && (use == Use.ByHand || alone > 2);
        if (wanted && desk == null) {
            var screens = Native.Screens();
            int on = screens.FindIndex(s => s.Tv == (use == Use.Playing));
            desk = new Desk(on < 0 ? Screen.PrimaryScreen.Bounds : screens[on].At, use == Use.ByHand);
            desk.Show();
            desk.Activate();
        } else if (!wanted && desk != null) {
            desk.Close();
            desk = null;
        }
    }

    /// The TV's own screen is there for as long as a stream runs.
    public static bool TvIsThere() { return Native.Screens().Exists(s => s.Tv); }

    void ScreensChanged() {
        darkness.Changed();
        if (use == Use.Away) return;
        changed = DateTime.UtcNow;
        bool tv = TvIsThere();
        if (!tv) Told(Plays, IntPtr.Zero);
        if (tv && use != Use.Playing) Become(Use.Playing);
        else if (!tv && use == Use.Playing) Become(Use.Resting);
        else Cover();
    }

    /// Whatever is on the TV beside the game, it is not the PC's desktop.
    void Told(int what, IntPtr more) {
        bool covers = what != Plays && TvIsThere();
        onTv = !covers ? null
            : what == Soon ? "One moment"
            : what == StartsAnew ? "The game did not come back. It is starting again."
            : what == Updates ? "Steam is updating the game: " + more + " %"
            : what == NeedsTheDesk ? "This game has to put something in first, which needs an administrator. Start it once at the PC."
            : what == Asks ? "Left stick: pointer       A: click       B: back       Y: keyboard" : "";
        var window = covers && (what == Small || what == Asks) ? more : IntPtr.Zero;
        if (before != window) Native.SetWindowPos(before, new IntPtr(-2), 0, 0, 0, 0, 0x4013);   // no longer above all others
        before = window;
        Cover();
    }

    /// Black on every screen while the account rests, and on the PC's own while the TV plays.
    void Cover() {
        var screens = use == Use.Resting || use == Use.Playing ? Native.Screens().FindAll(s => !s.Tv || onTv != null) : new List<Native.Screen>();
        while (blacks.Count > screens.Count) {
            blacks[blacks.Count - 1].Close();
            blacks.RemoveAt(blacks.Count - 1);
        }
        while (blacks.Count < screens.Count) blacks.Add(new Black());
        for (int i = 0; i < screens.Count; i++) blacks[i].Over(screens[i].At, screens[i].Tv ? onTv : "", screens[i].Tv ? before : IntPtr.Zero);
    }

    void Heard(IntPtr message) {
        int size = input.Length;
        int read = Native.GetRawInputData(message, 0x10000003, input, ref size, 24);
        if (read <= 0 || BitConverter.ToInt32(input, 0) == 2) {   // a controller: its reports are longer than the others'
            if (pads.Touched(message)) darkness.Touched();
            return;
        }
        // No device: a program made it, as the streaming program does for the TV, and play.exe when a game starts.
        if (BitConverter.ToInt64(input, 8) == 0 && !rehearsal) return;
        if (DateTime.UtcNow < deafUntil) return;
        bool key = BitConverter.ToInt32(input, 0) == 1;
        bool pressed = key ? (BitConverter.ToUInt16(input, 26) & 1) == 0 : BitConverter.ToUInt16(input, 28) != 0;
        steps += pressed ? Steps : key ? 0 : Math.Abs(BitConverter.ToInt32(input, 36)) + Math.Abs(BitConverter.ToInt32(input, 40));
        if (steps < Steps) return;
        darkness.Touched();
        if (use != Use.Resting) return;
        // The sign-in screen. If Windows refuses, the account is left open rather than black.
        Become(Native.WTSDisconnectSession(IntPtr.Zero, -1, false) ? Use.Away : Use.ByHand);
    }
}

/// One black screen. It never becomes the window in front, so whatever starts is not kept behind it for long.
class Black : Form {
    public Black() {
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        AutoScaleMode = AutoScaleMode.None;
        ShowInTaskbar = false;
        BackColor = Color.Black;
    }
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams {
        get {
            var made = base.CreateParams;
            made.ExStyle |= 0x08000000 | 0x80 | 0x8;   // never in front, not in Alt+Tab, above the rest
            return made;
        }
    }
    protected override void WndProc(ref Message m) {
        if (m.Msg == 0x20) {   // WM_SETCURSOR: no pointer on black
            Native.SetCursor(IntPtr.Zero);
            m.Result = new IntPtr(1);
            return;
        }
        base.WndProc(ref m);
    }
    string says = "";
    IntPtr before;
    protected override void OnPaint(PaintEventArgs e) {
        base.OnPaint(e);
        if (says == "") return;
        var at = before == IntPtr.Zero ? ClientRectangle : new Rectangle(0, Height - Height / 16, Width, Height / 24);   // under the window
        using (var font = new Font("Segoe UI", Height / (before == IntPtr.Zero ? 45f : 60f), GraphicsUnit.Pixel))
            TextRenderer.DrawText(e.Graphics, says, font, at, Color.FromArgb(160, 160, 160), TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
    }
    /// Covers a screen, with a few words on it and a window before it.
    public void Over(Rectangle at, string what, IntPtr window) {
        if (what != says) Invalidate();
        says = what;
        before = window;
        Bounds = at;
        if (!Visible) Show();
        ToFront();
    }
    /// Lies behind everything on a screen.
    public void Under(Rectangle at) { Native.SetWindowPos(Handle, new IntPtr(1), at.X, at.Y, at.Width, at.Height, 0x250); }
    void ToFront() {
        if (before != IntPtr.Zero) Native.SetWindowPos(before, new IntPtr(-1), 0, 0, 0, 0, 0x4013);   // asked, not waited for
        Native.SetWindowPos(Handle, before == IntPtr.Zero ? new IntPtr(-1) : before, 0, 0, 0, 0, 0x13);
    }
    /// The taskbar is above the rest too, and before this one once something touched it. The window's own, such as a list that opens, may be.
    public void StayInFront() {
        for (var above = Native.GetWindow(Handle, 3); above != IntPtr.Zero; above = Native.GetWindow(above, 3)) {
            if (!Native.IsWindowVisible(above) || !Native.At(above).IntersectsWith(Bounds)) continue;
            if (before != IntPtr.Zero && Native.OwnerOf(above) == Native.OwnerOf(before)) continue;
            ToFront();
            return;
        }
    }
}

static class Accounts {
    /// Touched by `Bring`, which tells its account that no hand brought it.
    static readonly string mark = Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "brought");

    public static bool Brought() { return DateTime.UtcNow - File.GetLastWriteTimeUtc(mark) < TimeSpan.FromSeconds(20); }

    public static void Bring(string name) {
        int its = SessionOf(name), there = Front();
        if (its < 0 || there < 0 || there == its) return;
        if (NameIn(there) != "" && !Locked(there)) return;   // somebody works at the PC
        File.WriteAllText(mark, "");
        File.SetLastWriteTimeUtc(mark, DateTime.UtcNow);
        if (!Native.WTSConnectSession(its, there, "", true)) throw new Win32Exception();
    }

    /// A device of the owner's shows the PC's screen, and this account rests on it, black: Windows' sign-in screen takes its place, from where
    /// he gets to his own desktop. Punktfunk runs this in whichever account is on the screen; in any but this one it does nothing.
    public static void GiveWay() {
        int own = Process.GetCurrentProcess().SessionId;
        if (Native.FindWindowW(null, Rest.Title) == IntPtr.Zero || Native.WTSGetActiveConsoleSessionId() != own) return;
        if (Array.Exists(Process.GetProcessesByName("play"), one => one.SessionId == own)) return;   // the TV's game stands there
        Darkness.Ask(Native.FindWindowW(null, Rest.Title));
        Native.WTSDisconnectSession(IntPtr.Zero, -1, false);
    }

    public static void Lock(string name) {
        int its = SessionOf(name), there = Front();
        int ask = its >= 0 && its == there ? 0 : 1;
        var none = new Guid("fea3413e-7e05-4911-9a71-700331f1c294");     // settings of no group
        var onWake = new Guid("0e796bdb-100d-47d6-a2d5-f7d2daa51f51");   // "Require a password on wakeup"
        var found = new byte[16];
        for (int i = 0, size = 16; Native.PowerEnumerate(IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 16, i, found, ref size) == 0; i++, size = 16) {
            var plan = new Guid(found);
            Native.PowerWriteACValueIndex(IntPtr.Zero, ref plan, ref none, ref onWake, ask);
        }
        Native.Plan = Native.Plan;   // what was written counts from the next time a plan is chosen, be it the same one
    }

    /// Installers have their program start in every account: a browser, an updater, a window that says the network belongs to somebody else.
    /// They take memory and time from a game. Tasks are not among them. The account may not write this itself, and Windows reads it at a sign-in.
    public static void StartsNothing(string name) {
        if (SessionOf(name) < 0) return;   // its settings are there only while it is signed in
        var its = (SecurityIdentifier)new NTAccount(name).Translate(typeof(SecurityIdentifier));
        Light.Set(its);
        foreach (string what in new[] { "DisableLocalMachineRun", "DisableCurrentUserRun" })
            Registry.SetValue(@"HKEY_USERS\" + its.Value + @"\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer", what, 1);
        // There is no such policy for everybody's Startup folder, so this account may not look into it.
        var folder = new DirectoryInfo(Environment.GetFolderPath(Environment.SpecialFolder.CommonStartup));
        var rules = folder.GetAccessControl();
        rules.AddAccessRule(new FileSystemAccessRule(its, FileSystemRights.ListDirectory, InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit, PropagationFlags.None, AccessControlType.Deny));
        folder.SetAccessControl(rules);
    }

    /// The session on the screen. While one takes over from another there is none for a moment.
    static int Front() {
        int there = Native.WTSGetActiveConsoleSessionId();
        for (int i = 0; i < 30 && there < 0; i++) {
            Thread.Sleep(1000);
            there = Native.WTSGetActiveConsoleSessionId();
        }
        return there;
    }

    public static int SessionOf(string name) {
        IntPtr list;
        int count, found = -1;
        if (!Native.WTSEnumerateSessionsW(IntPtr.Zero, 0, 1, out list, out count)) throw new Win32Exception();
        for (int i = 0; i < count; i++) {
            int session = Marshal.ReadInt32(list, i * 24);
            if (string.Equals(NameIn(session), name, StringComparison.OrdinalIgnoreCase)) found = session;
        }
        Native.WTSFreeMemory(list);
        return found;
    }

    /// Whether no other account is being used, at the PC or from afar.
    public static bool NobodyElse() {
        IntPtr list;
        int count, others = 0, own = Process.GetCurrentProcess().SessionId;
        if (!Native.WTSEnumerateSessionsW(IntPtr.Zero, 0, 1, out list, out count)) return false;
        for (int i = 0; i < count; i++)
            if (Marshal.ReadInt32(list, i * 24) != own && Marshal.ReadInt32(list, i * 24 + 16) == 0) others++;   // 0 is active
        Native.WTSFreeMemory(list);
        return others == 0;
    }

    /// Who is signed in there; "" on the sign-in screen.
    static string NameIn(int session) {
        IntPtr at;
        int bytes;
        if (!Native.WTSQuerySessionInformationW(IntPtr.Zero, session, 5, out at, out bytes)) return "";
        string name = Marshal.PtrToStringUni(at);
        Native.WTSFreeMemory(at);
        return name;
    }

    static bool Locked(int session) {
        IntPtr at;
        int bytes;
        if (!Native.WTSQuerySessionInformationW(IntPtr.Zero, session, 25, out at, out bytes)) return false;
        int flags = Marshal.ReadInt32(at, 16);   // WTSINFOEX: Level, SessionId, SessionState, SessionFlags; 0 is locked, 1 is not
        Native.WTSFreeMemory(at);
        return flags == 0;
    }
}
