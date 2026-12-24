// As many pictures a second as the TV takes, for any game. Lossless Scaling, which the owner has from Steam, looks at what a game has drawn and makes
// what lies between two of its pictures: it needs nothing of the game, changes nothing in it, and begins and ends while the game runs. Kena in 4K on
// an RTX 3080, as the TV got it on 2026-12-23: 120 a second, 72 of them the game's, and 3 of 1000 late, where the game alone gave 101 with 54 late, and
// Nvidia's frame generation, put into the same game, 113 with 125 late.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Threading;
using Microsoft.Win32;

/// Lossless Scaling beside one game.
class Smooth {
    /// What asks for it, before a game's command: `LUMAGAME_SMOOTH=` and where the program is. games/smooth.ts puts it there.
    public const string Setting = "LUMAGAME_SMOOTH";
    /// Its switch, for the window in front: F23, which no keyboard has any more and no game asks for.
    const byte Switch = 0x86;
    /// It takes a second to begin. It is asked again when it did not, and not for ever: a game may be of a kind it cannot look at.
    static readonly TimeSpan Begins = TimeSpan.FromSeconds(4);
    const int Tries = 5;
    /// It reads this when it starts, and takes its own word for what is not here. What the measurement above was made with: LSFG 4, which looks for what
    /// moves where at half the size (at three quarters 65 of the pictures are the game's, not 72), and none in reserve, which would come later and no
    /// steadier. It stays out of sight, and what the desk has on another monitor does not end it.
    static readonly string settings = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Lossless Scaling\Settings.xml");
    const string Written = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<Settings><Hotkey>F23</Hotkey><HotkeyModifierKeys>None</HotkeyModifierKeys>" +
        "<MinimizeToTray>true</MinimizeToTray><CloseToTray>true</CloseToTray><GameProfiles><Profile><Title>Default</Title><ScalingType>Off</ScalingType>" +
        "<FrameGeneration>LSFG4</FrameGeneration><LSFG3Mode1>ADAPTIVE</LSFG3Mode1><LSFG3Target>{0}</LSFG3Target><LSFGFlowScale>50</LSFGFlowScale>" +
        "<LSFGSize>BALANCED</LSFGSize><CaptureApi>WGC</CaptureApi><QueueTarget>0</QueueTarget><SyncMode>DEFAULT</SyncMode><HdrSupport>true</HdrSupport>" +
        "<GsyncSupport>false</GsyncSupport><DrawFps>false</DrawFps><ClipCursor>false</ClipCursor><MultiDisplayMode>true</MultiDisplayMode></Profile>" +
        "</GameProfiles></Settings>";

    readonly string program;
    int tried, rate;
    /// `waited`: it was open before the game came back, for as long as nobody looked.
    bool works, waited;
    TimeSpan asked;

    public Smooth(string program) { this.program = program; }

    /// It has begun, or will not.
    public bool Settled { get { return works || tried > Tries; } }

    /// The one that runs in this account. While it sets itself up it starts itself a second time.
    static List<Running> Its() {
        return Native.Processes().FindAll(one => one.Name.Equals("LosslessScaling.exe", StringComparison.OrdinalIgnoreCase)).ConvertAll(one => Running.At(one.Id)).FindAll(one => one != null);
    }

    /// It comes up with a window of its own, for a moment in front, and is ready after three seconds: before the game is the time for it, and as the TV
    /// leaves one, for when it comes back. The one that is over the game ends, or it would come up on a monitor at the desk.
    public void Start() {
        tried = 0;
        works = false;
        Open();
    }

    /// The game is back on the TV.
    public void GoOn() {
        var tv = Native.Screens().Find(s => s.Tv);
        if (Its().Count == 0 || tv.Tv && Native.RateOf(tv) != rate) {
            Start();
            return;
        }
        waited = true;
        asked = Native.Awake() - Begins;
    }

    void Open() {
        Stop();
        var tv = Native.Screens().Find(s => s.Tv);
        waited = false;
        if (!tv.Tv) return;
        rate = Native.RateOf(tv);
        try {
            Directory.CreateDirectory(Path.GetDirectoryName(settings));
            File.WriteAllText(settings, string.Format(Written, rate));
        } catch (IOException e) { Log.Say("Lossless Scaling's settings: " + e.Message); }
        // Its own window, which nobody sees, is WPF's, and WPF draws with Direct3D 9: beside a game that keeps the card busy Nvidia's driver did not
        // come back from that (2026-12-24), so a game that was left and taken up again had no pictures made for it. This account's WPF does without.
        using (var wpf = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Avalon.Graphics")) wpf.SetValue("DisableHWAcceleration", 1);
        asked = Native.Awake() - TimeSpan.FromSeconds(1);   // it knows its switch sooner than it begins
        Log.Say(Native.Start(program, "-StartMinimized") == 0 ? "Windows does not start " + program : "Lossless Scaling is to make " + rate + " a second of it");
    }

    /// The game fills the TV and is in front. One that opens another window, as after a change of its settings, is one to begin with again.
    public void Look(Rectangle tv) {
        if (tried > Tries) return;
        var its = Its().ConvertAll(one => one.Id);
        bool does = Native.Windows().Exists(one => its.Contains(Native.OwnerOf(one)) && !Native.IsIconic(one) && Native.At(one).Contains(tv));
        if (does != works) Log.Say(does ? "Lossless Scaling has begun" : "Lossless Scaling has ended");
        works = does;
        var now = Native.Awake();
        if (does) tried = 0;
        else if (now - asked >= Begins) {
            asked = now;
            if (++tried > Tries) Log.Say("Lossless Scaling does not begin with this game");
            else if (its.Count == 0 || waited && tried > 1) Open();
            else Native.Press(Switch);
        }
    }

    public static void Stop() {
        var its = Its();
        foreach (var one in its) one.End();
        for (int i = 0; i < 100 && !its.TrueForAll(one => one.Gone); i++) Thread.Sleep(20);   // a second one would only show the first one's window
    }
}
