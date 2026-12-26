// What starts a game for the TV and stands beside it until its end: play.exe, called as rest.cs says. The streaming program sees this one alone,
// whatever the game is: it shows the TV what is on the screen once this one has a window, and asks that window to close when the game is to
// end. Any that starts a program for the TV can do that. On its own Punktfunk would show a game wherever it opens, know it only until it starts
// anew, which every change of the account in front has it do, and leave one alone that the TV left.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

/// A game on a console's terms:
///   the TV plays                it is on the TV's screen and in front, and not on one of the PC's own
///   the TV is gone              it stands still, and the PC sleeps after a while with it in its memory
///   it is still open            Play goes on with that one, and no second one is started
///   it does not come back       it is started anew, and never stands still again
///   somebody else uses the PC   it stands still, and is closed when that takes longer
///   another one is started      this one is closed first
///   something else comes first  a licence, a launcher, an update: that is on the TV, on black, and the controller is its mouse
/// One that may not stand still goes on without a sound instead, until the PC sleeps.
class Play : Form {
    static readonly TimeSpan TvGone = TimeSpan.FromMinutes(5), Taken = TimeSpan.FromMinutes(10);
    /// Punktfunk takes what ends sooner for a launcher that handed over, and waits for a game that is not coming.
    static readonly TimeSpan Counts = TimeSpan.FromSeconds(7);
    /// The TV's screen arrives first and becomes the main one a second later. The picture for the TV begins another second after that, and does not
    /// when a game changes the screen's mode meanwhile, so a game comes there once it has begun. Should Punktfunk not say when, these are long
    /// enough: for a game in a window, and for one that has the screen to itself.
    static readonly TimeSpan Arriving = TimeSpan.FromSeconds(2), Streams = TimeSpan.FromSeconds(4), NotComing = TimeSpan.FromSeconds(10);
    /// To look for the game's window takes 5 ms: every second until it is there and for this long after a change of screens, when a game may
    /// move by itself, and from then on once in this time, for a launcher whose window gives way to the game's.
    static readonly TimeSpan Again = TimeSpan.FromSeconds(5);
    /// Steam goes on without some of what an administrator was refused. When nothing came this long after the last word, it waits for good.
    static readonly TimeSpan Refusal = TimeSpan.FromSeconds(15);

    readonly System.Windows.Forms.Timer second = new System.Windows.Forms.Timer { Interval = 1000 };
    /// These count the time the PC was awake: a night's sleep must not look like a night without the TV.
    readonly TimeSpan began = Native.Awake();
    TimeSpan since, changed, looked;
    readonly int session = Process.GetCurrentProcess().SessionId;
    Game game;
    /// `tv`: it looks. `left`: the TV has it, or had it. A game started at the PC itself plays without one.
    bool tv, left, away, placed;
    /// The TV's screen is there, which it is for three seconds longer than the TV looks (setup.ps1), and the TV has looked since it came.
    bool screen, streamed;
    /// Runs while a game turns to the screen it stepped aside to: halted sooner it would stand in the middle of that.
    readonly System.Windows.Forms.Timer turns = new System.Windows.Forms.Timer { Interval = 1000 };
    /// Blinks in a corner of the TV's screen, black on black, while that is empty and its pictures are to go out: Windows draws a screen only when
    /// something on it changes, and Punktfunk starts all over when none came within 1.5 s. Slower than the TV's `Flow` (start.rs). Never over a game: one
    /// that has the screen to itself loses it to such a window, and the picture breaks off (Slime Rancher 2).
    Black dot;
    readonly System.Windows.Forms.Timer blinks = new System.Windows.Forms.Timer { Interval = 100 };
    /// Lies behind everything on the TV. Without a desktop Windows has a dark grey there, which would stand around the picture a game shows first,
    /// and around one that opens in a window.
    Black sheet;
    readonly Pad pad = new Pad();
    /// Never seen. The window that stands beside a game belongs to it until the TV is to see the screen.
    readonly Form holder = new Form();
    /// What the TV shows, in the words of `Rest`, and of which window.
    int shows;
    IntPtr of;
    /// Windows' own word that was in front last, and when.
    IntPtr word;
    TimeSpan refused;

    public Play(bool left) {
        Owner = holder;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Opacity = 0;
        this.left = left;
    }

    /// Before the game starts, and never again: one that has the screen to itself may lose it to a window that comes or goes.
    public void Darken() {
        var on = Native.Screens().Find(s => s.Tv);
        if (on.Tv && !Light.HasDesktop) (sheet = new Black { Owner = holder }).Under(on.At);
    }

    public void Beside(Game game) {
        this.game = game;
        game.Note();
        tv = screen = Rest.TvIsThere();
        left |= tv;
        since = changed = Native.Awake();
        Native.WTSRegisterSessionNotification(Handle, 0);
        second.Tick += delegate { Look(); };
        turns.Tick += delegate { turns.Stop(); Look(); };
        blinks.Tick += delegate { Blink(); };
        second.Start();
        game.Ended += delegate { BeginInvoke(new Action(Look)); };
        Rest.Tell(Rest.Plays, IntPtr.Zero);
        Host.Listen(() => !screen ? 0 : streamed ? 500 : 200, streams => BeginInvoke(new Action(() => Said(streams))));
    }

    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams {
        get {
            var made = base.CreateParams;
            made.ExStyle |= 0x08000000 | 0x80 | 0x20;   // never in front, not in Alt+Tab, the mouse goes through
            made.Width = made.Height = 0;
            return made;
        }
    }

    /// Punktfunk asks every window of this program to close when the game is to end, and ends by force after ten seconds what has none. One that
    /// belongs to no other window it takes for the game's own, and has the TV show the screen. So this one is there from the start, two clear points
    /// large, which is the least Windows makes, and stands for itself once the TV is to see the screen. (A size of nothing, as it had, is not to be
    /// had: the TV then showed the PC's desktop from the fifth second until the game came.)
    void Stand(bool forTheGame) {
        Owner = forTheGame ? null : holder;
    }

    protected override void WndProc(ref Message m) {
        switch (m.Msg) {
            case 0x0010: game.Close(); Look(); return;                              // WM_CLOSE: the window goes when all is done
            case 0x0011: second.Stop(); game.GoOn(); break;                         // WM_QUERYENDSESSION
            case 0x0016: if (m.WParam == IntPtr.Zero) second.Start(); break;        // WM_ENDSESSION: it goes on after all
            case 0x007E: BeginInvoke(new Action(ScreensChanged)); break;            // WM_DISPLAYCHANGE
            case 0x0218:                                                            // WM_POWERBROADCAST: awake again
                if ((int)m.WParam != 0x12 && (int)m.WParam != 7) break;
                since = Native.Awake();
                game.Slept();
                break;
            case 0x02B1: BeginInvoke(new Action(Look)); break;                      // WM_WTSSESSION_CHANGE
        }
        base.WndProc(ref m);
    }

    void ScreensChanged() {
        changed = Native.Awake();
        placed = false;
        bool now = Rest.TvIsThere();
        if (now == screen) return;
        screen = now;
        streamed = false;
        if (now != tv) TvIs(now, now ? "the TV is there" : "the TV is gone");
    }

    /// Whether pictures go to the TV, asked for as long as its screen is there.
    void Said(bool streams) {
        if (!screen) return;
        bool begins = streams && !streamed;
        streamed |= streams;
        if (streams != tv && streamed) {
            if (!streams && game.StepAside()) turns.Start();
            TvIs(streams, streams ? "the TV looks again" : "the TV leaves");
        } else if (begins) Look();
    }

    void Blink() {
        if (tv && !streamed && Native.Awake() - since < Streams) {
            var its = Native.Screens().Find(s => s.Tv).At;
            if (!game.IsAside) {
                game.Smoothen(its);
                return;
            }
            its.Size = new Size(8, 8);
            if (dot == null) dot = new Black();
            if (dot.Bounds != its) dot.Over(its, "", IntPtr.Zero);
            dot.BackColor = dot.BackColor == Color.Black ? Color.FromArgb(1, 1, 1) : Color.Black;
            return;
        }
        blinks.Stop();
        if (dot != null) dot.Close();
        dot = null;
    }

    void TvIs(bool now, string how) {
        Log.Say(how);
        tv = now;
        left = true;
        placed = false;
        since = changed = Native.Awake();
        blinks.Enabled = now && !streamed;
        Stand(false);   // when it comes the game is shown first
        Alone();
        Look();
    }

    /// Nothing is on the TV but the game, or there is no TV.
    void Alone() {
        shows = Rest.Plays;
        pad.IsItself();
    }

    /// Has the TV show something else than the game alone.
    void Show(int what, IntPtr window, Rectangle its) {
        Stand(true);
        if (what == shows && window == of) return;
        if (window != IntPtr.Zero && what != Rest.Updates && window != of) Native.ToMiddle(window, its);
        if (what == Rest.Asks) pad.IsMouse(its); else pad.IsItself();
        shows = what;
        of = window;
        Rest.Tell(what, window);
    }

    void Look() {
        if (!second.Enabled) return;   // Windows is shutting down
        if (pad.Leaves) {
            Log.Say("B, and nothing more");
            game.Close();
        }
        if (pad.Leaves || game.Over()) {
            if (game.FellOver) {
                game.WithoutFrames();
                return;
            }
            if (tv && game.DiedWaking) {
                Log.Say("the game did not survive its pause");
                Show(Rest.StartsAnew, IntPtr.Zero, Native.Screens().Find(s => s.Tv).At);
                game.StartAnew();
                placed = false;
                return;
            }
            second.Stop();
            pad.IsItself();
            Log.Say("the game is over" + game.How);
            Rest.Tell(Rest.Nothing, IntPtr.Zero);
            game.Clear();
            var early = Counts - (Native.Awake() - began);
            if (early > TimeSpan.Zero && !game.Closed) Thread.Sleep(early);
            Application.Exit();
            return;
        }
        var now = Native.Awake();
        // What Windows says of a change can be late; who is on the screen now is not.
        bool here = Native.WTSGetActiveConsoleSessionId() == session;
        if (here == away) {
            away = !here;
            since = now;
            Alone();
        }
        bool opens = tv && !streamed && now - since < (game.HasScreen ? Streams : Arriving);
        if (here && (tv || !left) && !(opens && game.HasScreen)) game.GoOn(); else game.Wait(!turns.Enabled);
        if (away) {
            if (now - since > Taken) game.Close();
        } else if (tv) {
            if (opens) return;
            game.IsHeardAlone();   // every second: what starts beside the game is heard until it is looked at
            if (placed && game.Settled && now - changed > Again && now - looked < Again && game.IsInFront) return;
            looked = now;
            var front = Native.GetForegroundWindow();
            if (Native.IsWord(front)) {
                if (front != word) Log.Say("Windows says: " + Native.TitleOf(front));
                word = front;
                refused = now;
                Native.Press(13);
            }
            var its = Native.Screens().Find(s => s.Tv).At;
            placed = game.Show(its, !placed);
            if (!placed) {
                var window = game.Asks(its);
                int updated = game.Updated();
                if (window != IntPtr.Zero) Show(Rest.Asks, window, its);
                else if (updated >= 0) Show(Rest.Updates, new IntPtr(updated), its);
                else if (word != IntPtr.Zero && now - refused > Refusal && !game.Runs) Show(Rest.NeedsTheDesk, IntPtr.Zero, its);
                else if (Owner == null && shows != Rest.StartsAnew) Show(Rest.Soon, IntPtr.Zero, its);   // answered
                return;
            }
            if (!game.Fills) Show(game.LooksAtPads ? Rest.Small : Rest.Asks, game.Window, its);
            else Show(Rest.Plays, IntPtr.Zero, its);
            if (game.CameBack()) return;
            Show(Rest.StartsAnew, IntPtr.Zero, its);
            game.StartAnew();
            placed = false;
        } else {
            if (now - since > NotComing) Stand(true);
            if (!left || now - since < TvGone || Native.Idle() < TvGone || !Native.SleepsByItself() || !Accounts.NobodyElse()) return;
            since = now;
            // Not from here: Windows asks every window first, this one too.
            ThreadPool.QueueUserWorkItem(delegate { Application.SetSuspendState(PowerState.Suspend, false, false); });
        }
    }
}

/// A program of the games folder and what it started in turn: Longshot.exe waits for longshot-game.exe, a launcher leaves once its game is up.
class Game {
    /// Punktfunk gives a game ten seconds to close, and then ends who stands beside it.
    static readonly TimeSpan Closing = TimeSpan.FromSeconds(7);
    /// A game that goes on has this long to show that it does, and longer while it uses the processor: what has much to load again after the PC
    /// slept answers nothing meanwhile.
    static readonly TimeSpan Waking = TimeSpan.FromSeconds(15), Loads = TimeSpan.FromMinutes(1);
    /// A launcher's own window is small, and so is the one some games have while they load. One that stays this long is shown.
    static readonly TimeSpan Small = TimeSpan.FromSeconds(8);
    /// A game that opens in a window is given all of the TV this many seconds after that window came, and again should it take that back.
    static readonly int[] Opens = { 2, 8, 20 };
    /// A window that comes before the game and stays this long waits for an answer.
    static readonly TimeSpan Waits = TimeSpan.FromSeconds(5);
    /// Steam itself takes 6 s and a game up to 15 s more. After this whatever came up since Play may be what holds it up.
    static readonly TimeSpan Late = TimeSpan.FromSeconds(30);
    static readonly string note = Log.At("playing.txt"), running = Log.At("keeps-running.txt");

    /// What a program is to find in its surroundings stands before it, as in a Unix shell.
    static readonly Regex Setting = new Regex("^(?:\"(?<name>[A-Z][A-Z0-9_]*)=(?<value>[^\"]*)\"|(?<name>[A-Z][A-Z0-9_]*)=(?<value>\\S*)) ");

    readonly List<Running> known = new List<Running>();
    /// All of it, and from the program on.
    readonly string command, start;
    /// Without a sound, and of these: halted, or one that may not be.
    bool still, quiet, goesOn;
    int grown;
    TimeSpan began = Native.Awake(), small, asked, back, looked, woke;
    List<IntPtr> before = Native.Windows();
    /// `filled`: filled the TV, as it is to again when it took the size of the screen it stepped aside to (Satisfactory).
    IntPtr asks, answered, filled;
    long worked;
    string seen;
    /// Its window on the TV, and whether that fills the screen.
    public IntPtr Window { get; private set; }
    public bool Fills { get; private set; }
    /// It left the TV's screen before that went, and has not filled the new one yet.
    public bool IsAside { get; private set; }
    /// It was on the TV, so what is over now was the game and no launcher.
    protected bool WasThere { get; private set; }
    /// Somebody ended it.
    public bool Closed { get; private set; }
    public event EventHandler Ended;
    /// What frames.cs put beside the program of this start, if anything; the program the game's window is of and since when it is on the TV, and
    /// what it was seen to have.
    protected Frames Frames { get; private set; }
    string program;
    int owner;
    TimeSpan arrived;
    bool? loaded;
    volatile bool brings;

    protected Game(string command) {
        this.command = command;
        for (start = command; Setting.IsMatch(start); start = After(start)) {
            var set = Setting.Match(start).Groups;
            if (set["name"].Value == Smooth.Setting) smooth = new Smooth(set["value"].Value);
        }
        Folder = Path.GetDirectoryName(Program()) + "\\";
        var named = Regex.Match(command, "\"?LUMAGAME_ID=([^\" ]+)");
        id = named.Success ? named.Groups[1].Value : Program();
    }

    protected string Folder { get; set; }
    protected virtual bool MayHaveFrames { get { return true; } }
    /// What the app and the TV know it by.
    protected virtual string Id { get { return id; } }
    Fit fit;
    readonly Smooth smooth;
    /// It is to begin again, once the game fills the TV.
    bool returns;
    readonly string id;
    string Program() { return InUse(start.Substring(0, start.Length - After(start).Length).Trim(' ', '"')); }

    /// Longshot keeps its versions beside each other, and the one built last is in use, as for the list (games/known.ts). An update and Undo change that
    /// in a moment, and the list says so up to a minute later.
    static string InUse(string program) {
        var at = Regex.Match(program, @"^(.+\\versions)\\[^\\]+\\(Longshot\.exe)$", RegexOptions.IgnoreCase);
        if (!at.Success || !Directory.Exists(at.Groups[1].Value)) return program;
        Func<string, DateTime> built = version => !Directory.Exists(version + "\\builds") ? DateTime.MinValue
            : Directory.GetDirectories(version + "\\builds").Select(one => File.GetLastWriteTimeUtc(one + "\\longshot-game.exe")).DefaultIfEmpty().Max();
        return Directory.GetDirectories(at.Groups[1].Value).Where(version => !Path.GetFileName(version).StartsWith("."))
            .OrderByDescending(built).Select(version => Path.Combine(version, at.Groups[2].Value)).FirstOrDefault(File.Exists) ?? program;
    }

    /// `steam NUMBER KIND FOLDER` is a game of Steam's, anything else a program with its arguments.
    static Game Of(string command, string[] words) {
        words = words.SkipWhile(word => word.StartsWith(Smooth.Setting + "=")).ToArray();
        return words[0] == "steam" ? new SteamGame(command, words) : new Game(command);
    }

    /// What tells one game from another. That it is to be smooth is nothing it knows of, the folder and the kind of one of Steam's can change while
    /// it is open, and the list may have heard of an update only since.
    static string NameOf(string command) {
        if (command.TrimStart('"').StartsWith(Smooth.Setting + "=")) command = After(command);
        var steam = Regex.Match(command, "^\"?steam\"? +\"?([0-9]+)");
        return steam.Success ? "steam " + steam.Groups[1].Value : Regex.Replace(command, @"\\versions\\[^\\]+\\(?=Longshot\.exe)", @"\versions\", RegexOptions.IgnoreCase);
    }

    /// The command, who stood beside the game, and the game's programs.
    static string[] Noted() {
        try { return File.ReadAllLines(note); } catch (IOException) { return new string[0]; }
    }

    /// A game that is open while nobody stands beside it, as when that program was ended, gets somebody again.
    public static void LookAfter() {
        var lines = Noted();
        if (lines.Length < 3 || Running.At(lines[1]) != null || !Array.Exists(lines, line => Running.At(line) != null)) return;
        var beside = Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "play.exe");
        Process.Start(new ProcessStartInfo(beside, "beside " + lines[0]) { UseShellExecute = false });
    }

    /// The game this command started, if it still runs. One that another command started is closed: two do not fit the graphics card.
    public static Game LeftOpen(string command, string[] words) {
        var lines = Noted();
        if (lines.Length == 0) return null;
        bool same = NameOf(lines[0]) == NameOf(command);
        var open = same ? Of(command, words) : new Game(lines[0]);
        for (int i = 1; i < lines.Length; i++) {
            var one = Running.At(lines[i]);
            if (one == null) continue;
            if (i == 1) one.End();    // who stands beside it goes without a word to the game
            else open.Know(one);
        }
        Smooth.Stop();            // it may be wanted otherwise now, and with another game not at all
        if (open.known.Count == 0) return null;
        open.still = true;        // it may be: whoever stood beside it had it so when the TV was gone
        open.GoOn();
        if (same) return open;
        open.Close();
        return null;
    }

    public static Game Start(string command, string[] words) {
        var game = Of(command, words);
        Native.TvFirst();
        for (int i = 0; i < 25 && !Sound.ToTv(); i++) System.Threading.Thread.Sleep(200);   // a game keeps the loudspeaker it opens
        Native.LetComeForward();
        game.Begin();
        return game;
    }

    void Begin() {
        began = Native.Awake();
        before = Native.Windows();
        answered = IntPtr.Zero;
        Frames.TakeBack(Folder);
        Frames.Complete(Folder, !command.Contains(":frame_generation=0"));
        var tv = Native.Screens().Find(s => s.Tv);
        fit = new Fit(Id, Folder);
        if (tv.Tv) fit.Prepare(tv.At.Size);
        if (smooth != null) smooth.Start();
        Open();
    }

    protected virtual void Open() {
        for (string line = command; line != start; line = After(line)) {
            var set = Setting.Match(line);
            Environment.SetEnvironmentVariable(set.Groups["name"].Value, set.Groups["value"].Value);
        }
        Run(Program(), After(start), true);
    }

    protected void Run(string program, string arguments, bool isTheGame) {
        int id = Native.Start(program, arguments);
        if (id == 0) Log.Say("Windows does not start " + program);
        else if (isTheGame) Know(Running.At(id));
    }

    /// The rest of a command line behind its first word.
    public static string After(string line) {
        int end = line.StartsWith("\"") ? line.IndexOf('"', 1) + 1 : line.IndexOf(' ');
        return end <= 0 ? "" : line.Substring(end).TrimStart();
    }

    public void Note() {
        var lines = new List<string> { command, Running.At(Process.GetCurrentProcess().Id).ToString() };
        foreach (var one in known) lines.Add(one.ToString());
        try {
            Directory.CreateDirectory(Path.GetDirectoryName(note));
            File.WriteAllLines(note, lines);
        } catch (IOException) { }              // the game runs without it, only the next Play knows nothing of it
    }

    void Know(Native.Entry program, Running one) {
        if (one != null) {
            Log.Say("its program " + program.Name);
            var its = Frames.Of(Native.ProgramAt(one.Id));
            if (its != null && its.IsThere) Frames = its;
        }
        Know(one);
    }
    void Know(Running one) {
        if (one == null) return;               // it is gone again, or another account's
        known.Add(one);
        if (still) one.Halt();
        one.WhenGone(delegate { if (Ended != null) Ended(this, EventArgs.Empty); });
    }

    /// Whether a program is the game's that none of the game's started.
    protected virtual bool Its(Native.Entry program) { return false; }

    protected List<Running> Live() {
        var all = Native.Processes();
        int before = known.Count;
        Predicate<Native.Entry> isNew = p => !known.Exists(k => k.Id == p.Id);
        foreach (var p in all.FindAll(isNew)) if (Its(p)) Know(p, Running.At(p.Id));
        for (int i = 0; i < known.Count; i++)
            foreach (var p in all.FindAll(isNew)) {
                if (p.Parent != known[i].Id) continue;
                var child = Running.At(p.Id);
                if (child != null && child.Began >= known[i].Began) Know(p, child);
            }
        if (known.Count > before) Note();
        foreach (var one in known) if (one.Error != 0) error = one.Error;
        known.RemoveAll(one => one.Gone);
        return known;
    }

    public virtual bool Over() { return known.TrueForAll(one => one.Gone) && Live().Count == 0; }

    public bool Runs { get { return Live().Count > 0; } }

    List<IntPtr> Windows() {
        var numbers = Live().ConvertAll(one => one.Id);
        return Native.Windows().FindAll(window => numbers.Contains(Native.OwnerOf(window)));
    }

    /// Whether the game is on the TV's screen; one that is not is moved there, for the next look. It opens on whichever screen is the main one
    /// then, and Windows moves it when the TV's goes, as a rule back when it comes. A new window, and every one `anew`, gets in front.
    public bool Show(Rectangle tv, bool anew) {
        var window = IntPtr.Zero;
        var own = Windows();
        foreach (var one in own)
            if (window == IntPtr.Zero || Native.Area(one) > Native.Area(window)) window = one;
        if (window == IntPtr.Zero || tv.IsEmpty) return false;
        var at = Native.At(window);
        bool there = tv.Contains(at.X + at.Width / 2, at.Y + at.Height / 2);
        Fills = there && Covers(Rectangle.Intersect(at, tv), tv);
        bool askew = there && !Fills && Covers(at, tv);
        var front = Native.GetForegroundWindow();
        if (anew || window != Window || !there || askew || Fills && !own.Contains(front)) {
            if (window != Window) {
                small = Native.Awake();
                grown = 0;
            }
            Window = window;
            Front(window, tv);
            front = Native.GetForegroundWindow();
        }
        if (Fills) {
            filled = window;
            IsAside = false;
        } else if (there && IsAside && window == filled && !Covers(at, tv)) Native.SetWindowPos(window, IntPtr.Zero, tv.X, tv.Y, tv.Width, tv.Height, 0x4014);
        string now = "the game is " + (there ? "on the TV, " : "on another screen, ") + (front == window ? "in front" : "behind " + Native.ProgramOf(front)) + ", " + at;
        if (now != seen) Log.Say(seen = now);
        // One that answers nothing, as while a film runs before it, would take its place in the middle only after this.
        if (there && front == window && IsInWindow && (Native.Awake() - small).TotalSeconds > Opens[grown] && Native.Answers(window)) {
            grown++;
            Grow(window, tv);
        }
        bool isIt = Fills || there && !Native.IsAside(window) && Native.Awake() - small > Small;
        if (isIt && !WasThere) IsThere(Native.OwnerOf(window));
        if (WasThere && loaded != true && Native.Awake() - arrived < TimeSpan.FromMinutes(1)) SeeWhatItLoaded();
        if (isIt && fit != null && front == window) fit.Look(Native.Awake() - arrived, tv);
        if (Fills && returns) smooth.GoOn();
        returns &= !Fills;
        if (Fills && smooth != null && front == window) smooth.Look(tv);
        if (Fills && front == window) Native.KeepPointer(tv);
        return isIt;
    }

    /// The TV's screen is there and its picture is not yet: Lossless Scaling's first second and a half, which has none, belongs there.
    public void Smoothen(Rectangle tv) {
        if (!returns || !Covers(Rectangle.Intersect(Native.At(Window), tv), tv)) return;
        if (!IsInFront) Front(Window, tv);
        if (!IsInFront) return;
        returns = false;
        smooth.GoOn();
        smooth.Look(tv);
    }

    /// All of the TV for a game that opened in a window, as on a console: its frame goes, and it becomes as large as the shape of its picture allows.
    /// Most draw at the new size then, and what the others draw Windows spreads. On the side, for a game that loads answers late.
    static void Grow(IntPtr window, Rectangle tv) {
        var its = Native.Inside(window).Size;
        if (its.Width < 320 || its.Height < 200) return;
        double by = Math.Min((double)tv.Width / its.Width, (double)tv.Height / its.Height);
        var size = new Size((int)Math.Round(its.Width * by), (int)Math.Round(its.Height * by));
        if (Covers(new Rectangle(Point.Empty, size), tv)) size = tv.Size;
        Log.Say("it opened in a window, " + its.Width + "x" + its.Height + ", and is given " + size.Width + "x" + size.Height);
        var at = new Rectangle(tv.X + (tv.Width - size.Width) / 2, tv.Y + (tv.Height - size.Height) / 2, size.Width, size.Height);
        ThreadPool.QueueUserWorkItem(delegate { Native.WithoutFrame(window, at); });
    }

    /// As large as the TV's screen, or nearly.
    static bool Covers(Rectangle one, Rectangle tv) { return one.Width * 10 >= tv.Width * 9 && one.Height * 10 >= tv.Height * 9; }

    void IsThere(int id) {
        WasThere = true;
        arrived = Native.Awake();
        owner = id;
        program = Native.ProgramAt(id);
        if (Frames.Of(program) == null) ThreadPool.QueueUserWorkItem(delegate { brings = Frames.Brings(Folder, 10); });
    }

    /// Windows does not always say it of a program that has only just opened its window, and some load a part of themselves later: hence again for a
    /// minute, until the library is there.
    void SeeWhatItLoaded() {
        var its = Frames.Of(program);
        var has = its == null ? null : Native.Loaded(owner);
        if (has != null && has.Count > 0) loaded = its.IsIn(has);
    }

    /// It ended before it was on the TV, with something beside it that it does not bring itself.
    public bool FellOver { get { return Frames != null && !WasThere && !Closed; } }

    public void WithoutFrames() {
        Frames.GiveUp();
        Frames = null;
        Begin();
        Note();
    }

    /// Heard on the TV, and nothing beside it.
    public void IsHeardAlone() {
        var its = Live().ConvertAll(one => one.Id);
        if (Sound.ToTv() && fetched < 3 && ++looks % 5 == 0 && Sound.Fetch(its)) fetched++;
        Sound.Only(its);
    }
    int looks, fetched;

    /// Nothing about it is still to come that a look a second brings sooner.
    public bool Settled { get { return (smooth == null || smooth.Settled) && !IsInWindow; } }
    /// Whether it has yet to be given all of the TV.
    bool IsInWindow { get { return grown < Opens.Length && Native.HasBar(Window) && LooksAtPads; } }

    /// Windows keeps such a window above all others.
    public bool HasScreen { get { return Native.IsOnTop(Window); } }

    public bool IsInFront { get { return Native.GetForegroundWindow() == Window && !Native.IsIconic(Window); } }

    /// Whether it takes the controller itself, as a game does in a window and a launcher does not.
    public bool LooksAtPads { get { return Native.LooksAtPads(Native.OwnerOf(Window)); } }

    /// Brings a window to the TV's screen and in front. It is asked, not waited for: a game that loads does not answer.
    static void Front(IntPtr window, Rectangle tv) {
        var at = Native.At(window);
        var middle = new Point(at.X + at.Width / 2, at.Y + at.Height / 2);
        if (Native.IsIconic(window)) Native.ShowWindowAsync(window, 9);
        // Full screen stays full screen, any other window keeps its size. One can also be large enough and sit askew: Satisfactory, back from a smaller screen.
        else if (!tv.Contains(middle) || Covers(at, tv) && !Covers(Rectangle.Intersect(at, tv), tv)) {
            var from = Native.Screens().Find(s => s.At.Contains(middle)).At;
            var size = !from.IsEmpty && at.Contains(from) ? tv.Size : at.Size;
            Native.SetWindowPos(window, IntPtr.Zero, tv.X + (tv.Width - size.Width) / 2, tv.Y + (tv.Height - size.Height) / 2, size.Width, size.Height, 0x4000);
        }
        if (Native.SetForegroundWindow(window)) return;
        // Refused: what is in front holds on to its place, as Tailscale's error box does. The Alt key makes it let go.
        Native.keybd_event(18, 0, 0, UIntPtr.Zero);
        Native.SetForegroundWindow(window);
        Native.keybd_event(18, 0, 2, UIntPtr.Zero);
    }

    /// What has to be answered before the game can start, if anything has: brought to the TV like the game itself.
    public IntPtr Asks(Rectangle tv) {
        var now = Native.Awake();
        bool late = now - began > Late;
        if (late && !WasAsked && known.Count == 0) ShowShop();
        var window = IntPtr.Zero;
        if (Windows().Count == 0)
            window = Native.Windows().Find(one => !Native.IsIconic(one) && !Native.IsAside(one) && (IsQuestion(one) ?? late && !before.Contains(one)));
        if (window != asks) {
            asks = window;
            asked = now;
        }
        if (window == IntPtr.Zero || now - asked < Waits) return IntPtr.Zero;
        if (window != answered) Log.Say("waits for an answer: " + Native.ProgramOf(window) + ", " + Native.TitleOf(window));
        answered = window;
        if (Native.GetForegroundWindow() != window) Front(window, tv);
        return window;
    }
    /// Whether something waits for an answer now, whether something did, and whether a window is that.
    protected bool IsAsked { get { return WasAsked && Native.IsWindowVisible(answered); } }
    protected bool WasAsked { get { return answered != IntPtr.Zero; } }
    protected bool Asked(IntPtr window) { return window == answered; }

    /// Whether a window is a question of its shop's; `null` for one that is not the shop's.
    protected virtual bool? IsQuestion(IntPtr window) { return null; }

    /// Has the shop open its main window: whatever holds the game up, it says so there.
    protected virtual void ShowShop() { }

    /// It is over: nothing of a start that came to nothing stays open, and its files are free.
    public virtual void Clear() {
        if (program != null && MayHaveFrames) Frames.Give(program, brings, loaded);
        if (WasThere && fit != null) fit.Learn();
        if (smooth != null) Smooth.Stop();
        Native.FreePointer();
        Sound.All();
    }

    /// How far its shop is with bringing it up to date, in percent; -1 while it does not.
    public virtual int Updated() { return -1; }

    /// Whether it may stand still. One that did not come back from it once may not.
    protected virtual bool StandsStill() {
        try { return Array.IndexOf(File.ReadAllLines(running), NameOf(command)) < 0; } catch (IOException) { return true; }
    }

    /// To the largest of the PC's own screens, behind the black there. One that draws with Vulkan waits for its pictures on the screen it is on, and for
    /// ever once that goes, halted or not: Tiny Glade did at every fourth pause (2026-12-24). The others get over it, and some would take the size of
    /// the other screen and change its mode on the way back (Satisfactory, Slime Rancher 2): they stay, as does one that has the screen to itself.
    public bool StepAside() {
        IsAside = false;
        var has = Native.Loaded(Native.OwnerOf(Window)) ?? new List<string>();
        var own = Native.Screens().FindAll(s => !s.Tv);
        if (!has.Exists(one => Regex.IsMatch(one, @"\\(nvoglv|amdvlk|igvk)[^\\]*$", RegexOptions.IgnoreCase)) || own.Count == 0 || HasScreen || Native.IsIconic(Window)) return false;
        var to = own.OrderByDescending(s => s.At.Width * s.At.Height).First().At;
        Log.Say("it draws with Vulkan, and steps aside");
        Native.SetWindowPos(Window, IntPtr.Zero, to.X, to.Y, 0, 0, 0x4015);
        return IsAside = true;
    }

    /// The TV does not show it now. It is silent at once, and stands still when it may, and `turned` if it stepped aside.
    public void Wait(bool turned) {
        if (still) return;
        bool begins = !quiet;
        if (begins) {
            Native.FreePointer();
            goesOn = !StandsStill();
            if (goesOn) Log.Say("the game goes on without a sound");
            quiet = true;
        }
        if (turned && !goesOn) {
            Log.Say("the game stands still");
            still = true;
            foreach (var one in Live()) one.Halt();
        } else {
            // Every second: with the TV's screen its loudspeaker is gone too, and the game goes to the PC's own.
            Sound.Mute(Live().ConvertAll(one => one.Id), true);
        }
        if (begins && smooth != null) smooth.Start();
    }

    public void GoOn() {
        if (quiet) Sound.Mute(Live().ConvertAll(one => one.Id), false);
        if (still) {
            Log.Say("the game goes on");
            foreach (var one in known) one.GoOn();
        }
        if (still || quiet) {
            returns = smooth != null;
            Slept();
        }
        still = quiet = false;
    }

    /// It stood still, by itself or with the whole PC: from here on it has to show that it works.
    public void Slept() {
        back = looked = woke = Native.Awake();
        worked = known.ConvertAll(one => one.Worked).Sum();
    }

    /// False once a game that stood still has not answered or used the processor since. Its window is the last thing it takes care of.
    public bool CameBack() {
        var now = Native.Awake();
        if (back == TimeSpan.Zero || now - looked < TimeSpan.FromSeconds(1)) return true;
        long work = Live().ConvertAll(one => one.Worked).Sum();
        bool busy = work - worked > (now - looked).Ticks / 100, works = busy && Window != IntPtr.Zero && Native.Answers(Window);
        worked = work;
        looked = now;
        if (!works && now - back < (busy ? Loads : Waking)) return true;
        back = TimeSpan.Zero;
        if (works) return true;
        Log.Say("the game did not come back");
        return false;
    }

    uint error;
    /// What the log says of its end.
    public string How { get { return error == 0 ? "" : ", with the error " + error.ToString("x"); } }

    /// It went down with an error within a minute of going on, as Splinter Cell does in its films. One the player ends has no such code.
    public bool DiedWaking {
        get { return !Closed && woke != TimeSpan.Zero && Native.Awake() - woke < TimeSpan.FromMinutes(1) && error != 0; }
    }

    /// What it had not saved is lost with it. The list keeps that from happening to the same game twice.
    public void StartAnew() {
        try { File.AppendAllText(running, NameOf(command) + "\r\n"); } catch (IOException) { }
        EndAll();
        Window = IntPtr.Zero;
        WasThere = false;
        back = woke = TimeSpan.Zero;
        error = 0;
        Log.Say("the game is started anew");
        Begin();
        Note();
    }

    /// The X of its windows, so that it can save. What is there after that is ended, and at once what has no window yet.
    public virtual void Close() {
        Closed = true;
        GoOn();
        var windows = Windows();
        foreach (var window in windows) Native.PostMessageW(window, 0x10, IntPtr.Zero, IntPtr.Zero);
        var until = DateTime.UtcNow + (windows.Count > 0 ? Closing : TimeSpan.Zero);
        while (Live().Count > 0 && DateTime.UtcNow < until) Thread.Sleep(100);
        EndAll();
    }

    void EndAll() {
        foreach (var one in Live()) one.End();
        known.Clear();
    }
}

/// A game Steam starts. Of its programs only those in its folder are known: a launcher there may leave before the game comes, and Steam, which
/// starts them all, stays.
class SteamGame : Game {
    /// Steam may take a while with a game's saves, a launcher or an answer with the game, and one whose window was there is over soon.
    static readonly TimeSpan NotYet = TimeSpan.FromMinutes(5), HandsOver = TimeSpan.FromSeconds(45), Gone = TimeSpan.FromSeconds(3);
    /// Once Steam's main window comes up after a question, the answer was no.
    static readonly TimeSpan Refused = TimeSpan.FromSeconds(8);
    /// What watches over a game against cheats lies beside it, and may take a game that was halted for one that is tampered with.
    static readonly Regex Guard = new Regex("anti-?cheat|battleye|start_protected_game|gameguard|punkbuster|xigncode|equ8", RegexOptions.IgnoreCase);

    static readonly string steam = Path.Combine(Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath", null) as string ?? "", "steam.exe");
    readonly string number;
    readonly HashSet<string> strangers = new HashSet<string>();
    /// It is over when none of its programs came until then.
    TimeSpan until;
    /// Until the look through its folder is done it may not stand still.
    volatile bool mayStandStill;

    public SteamGame(string command, string[] words) : base(command) {
        number = words[1];
        Folder = words[3].TrimEnd('\\') + "\\";
        if (words[2] == "single") ThreadPool.QueueUserWorkItem(delegate { mayStandStill = !Guarded(Folder, 4); });
    }

    protected override bool MayHaveFrames { get { return mayStandStill; } }
    protected override string Id { get { return "steam:" + number; } }

    static bool Guarded(string folder, int deep) {
        try {
            if (Array.Exists(Directory.GetFileSystemEntries(folder), at => Guard.IsMatch(Path.GetFileName(at)))) return true;
            return deep > 0 && Array.Exists(Directory.GetDirectories(folder), at => Guarded(at, deep - 1));
        } catch (IOException) {
        } catch (UnauthorizedAccessException) { }
        return false;
    }

    /// Without its own window, its offers and its question which of a game's programs to start. What was added to Steam by hand has a longer
    /// number, and Steam starts that by its address alone.
    protected override void Open() {
        until = Native.Awake() + NotYet;
        // What it has to ask is in its main window while that is open, and a start that waits for an answer there is not asked about again.
        if (Native.Windows().Exists(one => IsSteams(one) && !Native.IsIconic(one) && !Native.IsAside(one))) {
            Log.Say("Steam was left open: it starts anew");
            Run(steam, "-shutdown", false);
            Quit(TimeSpan.FromSeconds(5));
        }
        NoteWhatIsIn();
        Run(steam, "-silent " + (number.Length > 10 ? "steam://rungameid/" + number : "-applaunch " + number), false);
    }

    /// What one of Steam's scripts has an administrator put in: its name on Steam's list of what is in, where that list is, and by which program.
    static readonly Regex PutsIn = new Regex("\"(?<name>[^\"]+)\"\\s*\\{\\s*\"hasrunkey\"\\s+\"(?<list>[^\"]+)\"\\s+\"process 1\"\\s+\"(?<by>[^\"]+)\"", RegexOptions.IgnoreCase);

    /// Steam has an administrator put in what a game is built on, and nobody in front of the TV is one: the start then stands still for good. It goes
    /// by a list of its own, which every account may write, and asks also when Windows has the part, or a newer one, from elsewhere, as from the setup.
    void NoteWhatIsIn() {
        try {
            var scripts = new List<string>(Directory.GetFiles(Folder, "installscript*.vdf"));
            foreach (string library in new[] { Path.Combine(Path.GetDirectoryName(steam), "steamapps"), Path.GetFullPath(Folder + @"..\..") }.Distinct(StringComparer.OrdinalIgnoreCase)) {
                string brought = Path.Combine(library, @"common\Steamworks Shared\_CommonRedist");
                if (Directory.Exists(brought)) scripts.AddRange(Directory.GetFiles(brought, "installscript*.vdf", SearchOption.AllDirectories));
            }
            foreach (string script in scripts)
                foreach (Match one in PutsIn.Matches(File.ReadAllText(script))) {
                    // Steam's part of the machine's registry is the one for 32-bit programs.
                    string name = one.Groups["name"].Value, list = Regex.Replace(one.Groups["list"].Value.Replace(@"\\", @"\"), @"^HKEY_LOCAL_MACHINE\\Software\\", @"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\", RegexOptions.IgnoreCase);
                    if (Registry.GetValue(list, name, null) != null || !WindowsHas(name, one.Groups["by"].Value.Replace(@"\\", @"\"))) continue;
                    Registry.SetValue(list, name, 1);
                    Log.Say("Windows has it, so Steam need not put it in: " + list.Substring(list.LastIndexOf('\\') + 1) + ", " + name);
                }
        } catch (Exception e) { Log.Say("Steam's list: " + e.Message); }   // the game starts all the same
    }

    /// Whether Windows has what a program would put in, by that program's path. The setup sees to all of Microsoft's (setup.ps1).
    static bool WindowsHas(string name, string by) {
        Func<string, bool> both = file => new[] { "System32", "SysWOW64" }.All(at => File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), at, file)));
        const string programs = @"Microsoft\Windows\CurrentVersion\Uninstall\", machine = @"HKEY_LOCAL_MACHINE\SOFTWARE\";
        Func<string, string, bool> entered = (x86, x64) => Registry.GetValue(machine + @"WOW6432Node\" + programs + x86, "DisplayName", null) != null && Registry.GetValue(machine + programs + x64, "DisplayName", null) != null;
        switch (Regex.Match(by, @"vcredist\\(20[0-9]{2})\\", RegexOptions.IgnoreCase).Groups[1].Value) {
            case "2005": return entered("{710f4c1c-cc18-4c49-8cbf-51240c89a1a2}", "{ad8a2fa1-06e7-4b0d-927d-6e54b3d31028}");
            case "2008": return entered("{9BE518E6-ECC6-35A9-88E4-87755C07200F}", "{5FCE6D76-F5DC-37AB-B2B8-22AB8CEDB1D4}");
            case "2010": return both("msvcr100.dll");
            case "2012": return both("msvcr110.dll");
            case "2013": return both("msvcr120.dll");
        }
        // All since 2015 are one to Windows, the newest.
        var since = Regex.Match(name, "(x86|x64) .*?(14[.][0-9.]+)");
        if (since.Success) {
            var there = Registry.GetValue(machine + @"WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\" + since.Groups[1].Value, "Version", null) as string;
            return there != null && new Version(there.TrimStart('v')) >= new Version(since.Groups[2].Value);
        }
        if (by.EndsWith("dxsetup.exe", StringComparison.OrdinalIgnoreCase)) return both("d3dx9_43.dll") && both("xinput1_3.dll") && both("XAudio2_7.dll");
        if (Regex.IsMatch(by, "vulkanrt", RegexOptions.IgnoreCase)) return both("vulkan-1.dll");
        // 4 is a part of Windows. 3.5 is not, but few that list it use it (Road Redemption runs without), and a start that waits for it never comes.
        return Regex.IsMatch(by, @"\\dotnet\\", RegexOptions.IgnoreCase);
    }

    protected override bool Its(Native.Entry program) {
        string mark = program.Id + " " + program.Parent + " " + program.Name;
        if (strangers.Contains(mark)) return false;
        string at = Native.ProgramAt(program.Id);
        if (at != null && at.StartsWith(Folder, StringComparison.OrdinalIgnoreCase)) return true;
        if (at != null) strangers.Add(mark);
        return false;
    }

    public override bool Over() {
        if (Closed) return base.Over();
        var now = Native.Awake();
        // The program that has something beside it is the game's own: no launcher gives way to it any more.
        if (!base.Over() || !WasThere && (IsAsked || Updated() >= 0)) until = now + (WasThere || Frames != null ? Gone : HandsOver);
        else if (WasAsked && !WasThere && now > until - HandsOver + Refused && Native.Windows().Exists(one => IsMain(one) && !Asked(one) && !Native.IsIconic(one))) return true;
        return now > until;
    }

    protected override bool StandsStill() { return mayStandStill && base.StandsStill(); }

    static bool IsSteams(IntPtr window) { return Native.ProgramOf(window).StartsWith("steam", StringComparison.OrdinalIgnoreCase); }
    static bool IsMain(IntPtr window) { return Native.TitleOf(window) == "Steam" && Native.ProgramOf(window).ToLowerInvariant() == "steamwebhelper"; }

    /// A licence to agree to, two saves to choose from, a sign-in, Steam bringing itself up to date. Where it just started that is in its main window,
    /// which it does not show otherwise; else in a window of its own, and then the main one comes up when the answer was no.
    protected override bool? IsQuestion(IntPtr window) {
        if (!IsSteams(window)) return null;
        return !IsMain(window) || !WasAsked || Asked(window);
    }

    protected override void ShowShop() {
        var main = Native.Windows().Find(IsMain);
        if (Native.IsIconic(main)) Native.ShowWindowAsync(main, 9);
    }

    public override void Clear() {
        if (WasAsked && !WasThere) Quit(TimeSpan.Zero);
        base.Clear();
    }

    /// While none of its programs runs Steam may still be about to start it. Later it stays, with the saves to put into its cloud.
    public override void Close() {
        if (!WasThere && Live().Count == 0) Quit(TimeSpan.Zero);
        base.Close();
    }

    /// Ends Steam if it did not end by itself: after a sleep of the PC's it takes half a minute, and a start it gets meanwhile is lost.
    static void Quit(TimeSpan patience) {
        var until = DateTime.UtcNow + patience;
        var its = new Regex("^steam(webhelper)?[.]exe$", RegexOptions.IgnoreCase);
        List<Running> left;
        do {
            Thread.Sleep(100);
            left = Native.Processes().FindAll(one => its.IsMatch(one.Name)).ConvertAll(one => Running.At(one.Id)).FindAll(one => one != null);
        } while (left.Count > 0 && DateTime.UtcNow < until);
        foreach (var one in left) one.End();
    }

    public override int Updated() {
        if (!1.Equals(Registry.GetValue(@"HKEY_CURRENT_USER\Software\Valve\Steam\Apps\" + number, "Updating", 0))) return -1;
        try {
            string note = File.ReadAllText(Folder + @"..\..\appmanifest_" + number + ".acf");
            double all = Size(note, "BytesToDownload");
            return all > 0 ? (int)Math.Min(100, Size(note, "BytesDownloaded") * 100 / all) : 0;
        } catch (IOException) { return 0; }
    }
    static double Size(string note, string name) {
        var said = Regex.Match(note, "\"" + name + "\"\\s+\"([0-9]+)\"");
        return said.Success ? double.Parse(said.Groups[1].Value) : 0;
    }
}

/// A program that runs, held so that Windows gives its number to no other one meanwhile. One that is guarded lets nobody do more than look.
class Running {
    public readonly int Id;
    public readonly long Began;
    readonly IntPtr handle;
    bool halted;

    Running(int id, IntPtr handle) {
        Id = id;
        this.handle = handle;
        long gone, kernel, user;
        Native.GetProcessTimes(handle, out Began, out gone, out kernel, out user);
    }
    ~Running() { Native.CloseHandle(handle); }
    public static Running At(int id) {
        var handle = Native.OpenProcess(0x101000, false, id);   // to look at it and to wait for its end
        if (handle == IntPtr.Zero) return null;
        var one = new Running(id, handle);
        return one.Gone ? null : one;
    }
    /// The one a line of the note means, as [`ToString`] wrote it.
    public static Running At(string line) {
        int id;
        if (!int.TryParse(line.Split(' ')[0], out id)) return null;
        var one = At(id);
        return one != null && one.ToString() == line ? one : null;
    }
    public override string ToString() { return Id + " " + Began; }

    public bool Gone { get { return Native.WaitForSingleObject(handle, 0) == 0; } }
    /// The error of Windows' own it ended with, such as c0000005 for memory that is not its; else 0.
    public uint Error {
        get {
            uint code;
            return Gone && Native.GetExitCodeProcess(handle, out code) && code >= 0xC0000000 ? code : 0;
        }
    }
    /// The time it used the processor.
    public long Worked {
        get {
            long began, gone, kernel, user;
            return Native.GetProcessTimes(handle, out began, out gone, out kernel, out user) ? kernel + user : 0;
        }
    }
    public void WhenGone(Action then) {
        var end = new ManualResetEvent(false) { SafeWaitHandle = new Microsoft.Win32.SafeHandles.SafeWaitHandle(handle, false) };
        ThreadPool.RegisterWaitForSingleObject(end, delegate { then(); }, null, -1, true);
    }
    void With(int right, Action<IntPtr> what) {
        if (Gone) return;
        var opened = Native.OpenProcess(right, false, Id);
        if (opened == IntPtr.Zero) return;
        what(opened);
        Native.CloseHandle(opened);
    }
    /// Windows counts: what is halted twice goes on only when it is woken twice.
    public void Halt() {
        if (halted) return;
        halted = true;
        With(0x800, one => Native.NtSuspendProcess(one));
    }
    public void GoOn() {
        halted = false;
        With(0x800, one => Native.NtResumeProcess(one));
    }
    public void End() { With(1, one => Native.TerminateProcess(one, 1)); }
}

/// What Punktfunk says of its stream to every account of the PC, for its icon beside the clock.
static class Host {
    /// Left to itself such a program speaks what Punktfunk no longer does, and hears nothing.
    static Host() { ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12; }

    /// Asks again after as many milliseconds as `every` says then; nothing is worth asking at 0.
    public static void Listen(Func<int> every, Action<bool> tell) {
        new Thread(delegate() {
            try {
                for (;;) {
                    int next = every();
                    bool? streams = next == 0 ? null : Streams();
                    if (streams.HasValue) tell(streams.Value);
                    Thread.Sleep(next == 0 ? 200 : next);
                }
            } catch (InvalidOperationException) { }   // the game is over, and with it the window that listens
        }) { IsBackground = true }.Start();
    }

    /// Whether pictures go to somebody, from the first one on. Nothing when it does not say.
    public static bool? Streams() {
        try {
            var asked = (HttpWebRequest)WebRequest.Create(Written("mgmt-endpoint") + "/api/v1/local/summary");
            asked.Headers["Authorization"] = "Bearer " + Written("tray-token");
            asked.ServerCertificateValidationCallback = delegate { return true; };   // its own, on this PC
            asked.Proxy = null;
            asked.Timeout = 2000;
            using (var answer = new StreamReader(asked.GetResponse().GetResponseStream())) {
                var said = Regex.Match(answer.ReadToEnd(), "\"video_streaming\": *(true|false)");
                return said.Success ? said.Groups[1].Value == "true" : (bool?)null;
            }
        } catch (WebException) { return null; } catch (IOException) { return null; } catch (UnauthorizedAccessException) { return null; }
    }

    static string Written(string file) {
        string all = File.ReadAllText(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "punktfunk", file)).Trim();
        return all.Substring(all.IndexOf('=') + 1);
    }
}

/// What happened to the last game and, in a second file, to the one before it: for the day a start goes wrong.
static class Log {
    static readonly string file = At("play.txt");
    public static string At(string name) {
        return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "LumaGame", name);
    }
    public static void Anew() {
        try {
            File.Copy(file, At("play-before.txt"), true);
            File.Delete(file);
        } catch (IOException) { }              // there is none yet
    }
    public static void Say(string what) {
        try {
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            File.AppendAllText(file, DateTime.Now.ToString("HH:mm:ss.f ") + what + "\r\n");
        } catch (IOException) { }              // the other program writes into it
    }
}
