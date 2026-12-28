// Dark desk while streaming: while the TV plays and nobody is at the desk, the PC's monitors stand by and its lights are out
// (darkdevices.cs), and all of it comes back as it was at the first key, move or button there, when the stream ends, and before this account
// leaves the screen, the PC sleeps or this program ends. What was changed is noted in a file, from which the next start puts it back.
// Part of rest.exe (rest.cs); docs/lumagame/pc-setup.md.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

class Darkness {
    /// Without a real key, move or button at the desk for this long, nobody is there.
    static readonly TimeSpan Unattended = TimeSpan.FromSeconds(60);
    /// What could not be put back, as a mouse asleep behind its receiver, is tried again at the desk's next input, this far apart.
    static readonly TimeSpan Apart = TimeSpan.FromSeconds(5);
    /// A monitor that gave no answer as the desk went dark, or was not on Windows' list yet, is asked again this far apart, this often.
    static readonly TimeSpan Later = TimeSpan.FromSeconds(30);
    const int Times = 10;

    /// There while the switch in LumaGame for PC is off (parts/dark.rs).
    readonly string off = Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "dark.off");
    readonly string noted = Log.At("dark.txt");
    /// Monitors that did not come back from standing by: brightness alone for them.
    readonly string gentle = Log.At("dark-monitors.txt");
    readonly AutoResetEvent wake = new AutoResetEvent(true);
    readonly ManualResetEvent hurry = new ManualResetEvent(false);
    readonly object hands = new object();
    List<Lamp> lamps;
    volatile bool playing, hold, again = true, dark, pending;
    long touched = DateTime.UtcNow.Ticks, tried, asked;
    int left;
    bool streams, deaf;

    public Darkness() {
        new Thread(Watch) { IsBackground = true, Priority = ThreadPriority.BelowNormal }.Start();
    }

    /// What the account does now: whether the TV plays in it, in front.
    public void Playing(bool now) {
        playing = now;
        hold = false;
        again = true;   // back on the screen, the monitors can be reached again
        if (!now) hurry.Set();
        wake.Set();
    }

    /// A real key, move or button at the desk.
    public void Touched() {
        var now = DateTime.UtcNow.Ticks;
        Interlocked.Exchange(ref touched, now);
        if (!dark && !(pending && now - tried > Apart.Ticks)) return;
        again = true;
        hurry.Set();
        wake.Set();
    }

    /// Windows' screens changed: a monitor that was gone may be back.
    public void Changed() {
        if (!pending || dark) return;
        again = true;
        wake.Set();
    }

    /// Light now, on the caller's thread: before the account leaves the screen, the PC sleeps or this program ends. Dark again only after
    /// `Playing` or `Resume`.
    public void Light() {
        hold = true;
        hurry.Set();
        lock (hands) Back();
    }

    public void Resume() {
        Interlocked.Exchange(ref touched, DateTime.UtcNow.Ticks);
        hold = false;
        wake.Set();
    }

    public static bool Due(bool on, bool playing, TimeSpan untouched, bool streams) { return on && playing && untouched >= Unattended && streams; }

    /// Everything but the stream, which costs a question to Punktfunk and is asked last.
    bool Alone() { return Due(!hold && !File.Exists(off), playing, TimeSpan.FromTicks(DateTime.UtcNow.Ticks - Interlocked.Read(ref touched)), true); }

    void Watch() {
        for (;;) {
            wake.WaitOne(!playing ? Timeout.Infinite : dark ? 500 : 1000);
            bool due = Alone();
            if (due) {
                bool? said = Host.Streams();
                if (said.HasValue) streams = said.Value;   // no answer for a moment changes nothing
                if (said.HasValue == deaf) Log.Say((deaf = !deaf) ? "Punktfunk does not say whether it streams" : "Punktfunk says again whether it streams");
                due = streams;
            }
            lock (hands) {
                if (due && !dark) Out();
                else if (due && left > 0 && DateTime.UtcNow.Ticks - asked >= Later.Ticks) Rest();
                else if (!due && (dark || again)) Back();
            }
        }
    }

    /// The lights first, then the monitors, one after another. A monitor that gave no answer is asked again at the end, and after that by
    /// `Rest`: the small one (MSR0418) is silent for seconds at a time.
    void Out() {
        hurry.Reset();
        var notes = Notes.Read(noted);
        lamps = Lamp.All();
        dark = true;
        var said = new List<string>();
        for (int i = 2 * lamps.Count - 1; i >= 0 && Alone(); i--) {
            var lamp = lamps[i % lamps.Count];
            if (i >= lamps.Count || lamp is DeskMonitor && !notes.ContainsKey(lamp.Id)) Dim(lamp, notes, said);
        }
        pending = notes.Count > 0;
        left = Times;
        asked = DateTime.UtcNow.Ticks;
        var mute = lamps.FindAll(one => one is DeskMonitor && ((DeskMonitor)one).Silent).ConvertAll(one => one.Name);
        Log.Say("nobody at the desk: dark: " + string.Join(", ", said.ToArray()) + (mute.Count > 0 ? "; no answer yet: " + string.Join(", ", mute.ToArray()) : ""));
    }

    /// The monitors that are not dark yet, while the desk is. One that was off by somebody's hand is left as it is.
    void Rest() {
        left--;
        asked = DateTime.UtcNow.Ticks;
        var notes = Notes.Read(noted);
        var said = new List<string>();
        foreach (var lamp in DeskMonitor.Here()) {
            var known = lamps.Find(one => one.Id == lamp.Id) as DeskMonitor;
            if (known != null && !known.Silent) continue;
            if (!Alone()) return;
            Dim(lamp, notes, said);
            lamps.RemoveAll(one => one.Id == lamp.Id);
            lamps.Insert(0, lamp);
        }
        pending = notes.Count > 0;
        if (said.Count > 0) Log.Say("dark as well: " + string.Join(", ", said.ToArray()));
    }

    /// Puts one out, noted before it is changed.
    void Dim(Lamp lamp, Dictionary<string, string> notes, List<string> said) {
        var monitor = lamp as DeskMonitor;
        if (monitor != null) monitor.ByBrightness = File.Exists(gentle) && Array.IndexOf(File.ReadAllLines(gentle), lamp.Id) >= 0;
        Try(lamp, delegate {
            string was;
            if (!notes.TryGetValue(lamp.Id, out was) && (was = lamp.Was()) == null) return;
            notes[lamp.Id] = was;
            Notes.Write(noted, notes);
            notes[lamp.Id] = lamp.Out(was, hurry);
            Notes.Write(noted, notes);
            said.Add(lamp.Name.Split(' ')[0]);
            if (monitor != null && monitor.ByBrightness) Gentle(lamp.Id);
        });
    }

    /// The monitors first. What does not come back stays noted.
    void Back() {
        again = false;
        dark = false;
        tried = DateTime.UtcNow.Ticks;
        var notes = Notes.Read(noted);
        if (notes.Count > 0) {
            var here = lamps != null && new List<string>(notes.Keys).TrueForAll(id => lamps.Exists(one => one.Id == id)) ? lamps : Lamp.All();
            var sent = new List<Lamp>();
            foreach (var lamp in here) {
                string was;
                if (notes.TryGetValue(lamp.Id, out was)) Try(lamp, delegate { if (lamp.Back(was)) sent.Add(lamp); });
            }
            if (sent.Exists(one => one is DeskMonitor)) Thread.Sleep(1000);
            foreach (var lamp in sent)
                Try(lamp, delegate { if (lamp.Confirm(notes[lamp.Id])) notes.Remove(lamp.Id); });
            // One told to stand by that cannot be woken, though this account is on the screen and reaches the others.
            if (Native.WTSGetActiveConsoleSessionId() == Process.GetCurrentProcess().SessionId)
                foreach (var note in notes)
                    if (note.Key.StartsWith("monitor ") && note.Value.StartsWith("power")) Gentle(note.Key);
            Notes.Write(noted, notes);
            Log.Say("the desk is as it was" + (notes.Count > 0 ? ", but for: " + string.Join(", ", new List<string>(notes.Keys).ToArray()) : ""));
        }
        lamps = null;
        pending = notes.Count > 0;
    }

    void Gentle(string monitor) {
        if (File.Exists(gentle) && Array.IndexOf(File.ReadAllLines(gentle), monitor) >= 0) return;
        Directory.CreateDirectory(Path.GetDirectoryName(gentle));
        File.AppendAllText(gentle, monitor + "\r\n");
        Log.Say("does not come back from standby, its brightness alone from now on: " + monitor);
    }

    /// One device that fails must not keep the others from coming back.
    static void Try(Lamp lamp, Action what) {
        try { what(); }
        catch (Exception e) { Log.Say(lamp.Name + ": " + e.Message); }
    }

    /// Run by `rest.exe away` before it takes this account off the screen, where no monitor can be reached: the program that rests lights up,
    /// and the answer is waited for.
    public static void Ask(IntPtr rest) {
        IntPtr answer;
        SendMessageTimeoutW(rest, Message, IntPtr.Zero, IntPtr.Zero, 2, 5000, out answer);
    }
    public const int Message = 0x8001;
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr window, int message, IntPtr w, IntPtr l, int flags, int milliseconds, out IntPtr result);
}

/// The file of what was changed: a device and what to put back, a tab between them, a line each.
static class Notes {
    public static Dictionary<string, string> Read(string file) { return File.Exists(file) ? Parse(File.ReadAllText(file)) : new Dictionary<string, string>(); }

    public static Dictionary<string, string> Parse(string text) {
        var notes = new Dictionary<string, string>();
        foreach (var line in text.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)) {
            int tab = line.IndexOf('\t');
            if (tab > 0 && tab < line.Length - 1) notes[line.Substring(0, tab)] = line.Substring(tab + 1);
        }
        return notes;
    }

    public static string Said(Dictionary<string, string> notes) {
        var said = new StringBuilder();
        foreach (var note in notes) said.Append(note.Key).Append('\t').Append(note.Value).Append("\r\n");
        return said.ToString();
    }

    public static void Write(string file, Dictionary<string, string> notes) {
        if (notes.Count == 0) {
            File.Delete(file);
            return;
        }
        Directory.CreateDirectory(Path.GetDirectoryName(file));
        File.WriteAllText(file, Said(notes));
    }
}

/// The controllers at the desk, heard by their reports (Raw Input, learn.microsoft.com/windows/win32/inputdev/raw-input). The TV's controller
/// is a device a program made: it hangs on no card of the PCI bus, as every real one does at the end of its chain, by cable or Bluetooth.
class DeskPads {
    class State {
        public byte[] Parsed;      // the device's own description of its reports
        public List<Axis> Axes = new List<Axis>();
        public ulong Buttons;
        public bool Heard;
        public int Looked;
    }
    class Axis {
        public ushort Usage;
        public uint Range, Offset, Counted;
        public bool Has;
    }

    readonly Dictionary<IntPtr, State> known = new Dictionary<IntPtr, State>();   // null: not one at the desk
    byte[] data = new byte[128];

    /// Only while the TV plays: a controller that reports all the time would keep a resting PC busy.
    public static void Listen(IntPtr window, bool on) {
        var wanted = new[] { new Wanted { Page = 1, Usage = 4 }, new Wanted { Page = 1, Usage = 5 } };   // joysticks, gamepads
        for (int i = 0; i < wanted.Length; i++) {
            wanted[i].Flags = on ? 0x100 : 1;                   // whoever is in front; no more
            wanted[i].Window = on ? window : IntPtr.Zero;
        }
        RegisterRawInputDevices(wanted, wanted.Length, Marshal.SizeOf(typeof(Wanted)));
    }

    /// Whether this report of a controller shows a hand on it: a button, or a stick or trigger moved a quarter of its way.
    public bool Touched(IntPtr message) {
        int size = data.Length;
        if (GetRawInputData(message, 0x10000005, data, ref size, 24) <= 0 || BitConverter.ToInt32(data, 0) != 2) return false;   // the header
        var device = new IntPtr(BitConverter.ToInt64(data, 8));
        State pad;
        if (!known.TryGetValue(device, out pad)) known[device] = pad = Know(device);
        if (pad == null || pad.Heard && unchecked(Environment.TickCount - pad.Looked) < 30) return false;
        pad.Looked = Environment.TickCount;
        size = 0;
        GetRawInputData(message, 0x10000003, null, ref size, 24);
        if (size > data.Length) data = new byte[size];
        if (size < 32 || GetRawInputData(message, 0x10000003, data, ref size, 24) <= 0) return false;
        int length = BitConverter.ToInt32(data, 24);
        if (length <= 0 || 32 + length > size) return false;
        var report = new byte[length];
        Array.Copy(data, 32, report, 0, length);
        bool touched = false;
        var usages = new ushort[64];
        int count = usages.Length;
        if (HidP_GetUsages(0, 9, 0, usages, ref count, pad.Parsed, report, length) == 0x110000) {   // page 9: buttons
            ulong buttons = 0;
            for (int i = 0; i < count; i++) buttons |= 1UL << (usages[i] & 63);
            touched = pad.Heard && buttons != pad.Buttons;
            pad.Buttons = buttons;
        }
        foreach (var axis in pad.Axes) {
            uint value;
            if (HidP_GetUsageValue(0, 1, 0, axis.Usage, out value, pad.Parsed, report, length) != 0x110000) continue;   // not in this report
            value = (value + axis.Offset) & axis.Range;
            if (axis.Has && !Moved(axis.Usage, axis.Counted, value, axis.Range)) continue;
            touched |= axis.Has;
            axis.Has = true;
            axis.Counted = value;
        }
        pad.Heard = true;
        return touched;
    }

    /// A stick that rests wanders a little and a worn one more; the hat (0x39) only ever jumps.
    public static bool Moved(ushort usage, uint counted, uint now, uint range) {
        uint way = now > counted ? now - counted : counted - now;
        return usage == 0x39 ? way > 0 : way > range / 4;
    }

    State Know(IntPtr device) {
        var name = new StringBuilder(512);
        int size = name.Capacity;
        if (GetRawInputDeviceInfoW(device, 0x20000007, name, ref size) <= 0 || !AtTheDesk(name.ToString())) return null;
        size = 0;
        GetRawInputDeviceInfoW(device, 0x20000005, (byte[])null, ref size);
        if (size <= 0) return null;
        var pad = new State { Parsed = new byte[size] };
        var caps = new ushort[32];
        if (GetRawInputDeviceInfoW(device, 0x20000005, pad.Parsed, ref size) <= 0 || HidP_GetCaps(pad.Parsed, caps) != 0x110000) return null;
        ushort count = caps[24];   // value capabilities of an input report
        var values = new byte[72 * Math.Max(1, (int)count)];
        if (count > 0 && HidP_GetValueCaps(0, values, ref count, pad.Parsed) == 0x110000)
            for (int i = 0; i < count; i++) {
                int at = 72 * i, bits = BitConverter.ToUInt16(values, at + 18);
                if (BitConverter.ToUInt16(values, at) != 1 || bits == 0 || bits > 31) continue;   // page 1: sticks, triggers, hat
                ushort first = BitConverter.ToUInt16(values, at + 56), last = values[at + 12] != 0 ? BitConverter.ToUInt16(values, at + 58) : first;
                for (int usage = first; usage <= last; usage++)
                    if (usage >= 0x30 && usage <= 0x39)
                        pad.Axes.Add(new Axis { Usage = (ushort)usage, Range = (1u << bits) - 1, Offset = BitConverter.ToInt32(values, at + 40) < 0 ? 1u << (bits - 1) : 0 });
            }
        return pad;
    }

    static bool AtTheDesk(string path) {
        // \\?\HID#VID_054C&PID_0CE6#...#{class} is the device HID\VID_054C&PID_0CE6\...
        int end = path.LastIndexOf("#{", StringComparison.Ordinal);
        if (path.Length < 4 || end < 4) return false;
        uint node, parent;
        if (CM_Locate_DevNodeW(out node, path.Substring(4, end - 4).Replace('#', '\\'), 0) != 0) return false;
        var id = new StringBuilder(400);
        for (;;) {
            if (CM_Get_Device_IDW(node, id, id.Capacity, 0) != 0) return false;
            if (id.ToString().StartsWith(@"PCI\", StringComparison.OrdinalIgnoreCase)) return true;
            if (CM_Get_Parent(out parent, node, 0) != 0) return false;
            node = parent;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Wanted { public ushort Page, Usage; public int Flags; public IntPtr Window; }
    [DllImport("user32.dll")] static extern bool RegisterRawInputDevices(Wanted[] devices, int count, int size);
    [DllImport("user32.dll")] static extern int GetRawInputData(IntPtr input, int what, byte[] data, ref int size, int header);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetRawInputDeviceInfoW(IntPtr device, int what, StringBuilder data, ref int size);
    [DllImport("user32.dll")] static extern int GetRawInputDeviceInfoW(IntPtr device, int what, byte[] data, ref int size);
    [DllImport("hid.dll")] static extern int HidP_GetCaps(byte[] parsed, ushort[] caps);
    [DllImport("hid.dll")] static extern int HidP_GetValueCaps(int report, byte[] caps, ref ushort count, byte[] parsed);
    [DllImport("hid.dll")] static extern int HidP_GetUsages(int report, ushort page, ushort link, ushort[] usages, ref int count, byte[] parsed, byte[] data, int length);
    [DllImport("hid.dll")] static extern int HidP_GetUsageValue(int report, ushort page, ushort link, ushort usage, out uint value, byte[] parsed, byte[] data, int length);
    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)] static extern int CM_Locate_DevNodeW(out uint node, string id, int flags);
    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)] static extern int CM_Get_Device_IDW(uint node, StringBuilder id, int length, int flags);
    [DllImport("cfgmgr32.dll")] static extern int CM_Get_Parent(out uint parent, uint node, int flags);
}
