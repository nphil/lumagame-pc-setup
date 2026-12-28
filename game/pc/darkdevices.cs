// What gives light at the desk, and how each is put out and back (dark.cs says when). Nothing is saved into a device's own memory, and a
// device that does not answer is left alone. The tries on the PC load this file by itself, so it uses nothing else of the companion's.
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;

/// A monitor or a light. `Was` reads what `Back` will need, or null where there is nothing to put out; neither changes anything by reading.
public abstract class Lamp {
    public string Id, Name;   // Id: the same device after a restart

    public abstract string Read();
    public abstract string Was();
    /// Puts it out; returns what to put back now, which may say less than `was`. A wait ends early when `hurry` is set.
    public abstract string Out(string was, WaitHandle hurry);
    public abstract bool Back(string was);
    /// A moment after `Back`: whether it really came back, asking once more if not.
    public virtual bool Confirm(string was) { return true; }

    protected static bool Wait(WaitHandle hurry, int milliseconds) {
        if (hurry != null) return hurry.WaitOne(milliseconds);
        Thread.Sleep(milliseconds);
        return false;
    }

    public static string Hex(byte[] bytes) {
        var said = new StringBuilder(bytes.Length * 2);
        foreach (var b in bytes) said.Append(b.ToString("x2"));
        return said.ToString();
    }
    public static byte[] Bytes(string hex) {
        if (hex.Length % 2 != 0) return null;
        var bytes = new byte[hex.Length / 2];
        for (int i = 0; i < bytes.Length; i++)
            if (!byte.TryParse(hex.Substring(2 * i, 2), System.Globalization.NumberStyles.HexNumber, null, out bytes[i])) return null;
        return bytes;
    }

    /// Everything that is here now, the monitors first: they are what matters most to have back.
    public static List<Lamp> All() {
        var all = new List<Lamp>();
        all.AddRange(DeskMonitor.Here());
        var hid = Hid.All();
        Add(all, Board.Find(hid));
        Add(all, Razer.Argb(hid));
        Add(all, Razer.Mouse(hid));
        Add(all, Keyboard.Find(hid));
        Add(all, Card.Find());
        return all;
    }
    static void Add(List<Lamp> all, Lamp one) { if (one != null) all.Add(one); }
}

/// A monitor on the graphics card, told to stand by over its cable (DDC/CI, VESA's MCCS), through Windows' dxva2
/// (learn.microsoft.com/windows/win32/monitor/using-the-low-level-monitor-configuration-functions). Windows' list of displays is never
/// touched: changing it hung the PC's graphics on 2026-12-23 (docs/lumagame/pc-setup.md).
public class DeskMonitor : Lamp {
    const byte Power = 0xD6, Brightness = 0x10;
    const uint Running = 1, Asleep = 4;   // 4: off by its own power management, woken by 1. Never 5, which only its button ends.

    public string Path, Model;
    /// It once did not come back from standing by, or left Windows' list: brightness alone from then on.
    public bool ByBrightness;
    /// It gave no answer when it was asked last.
    public bool Silent;

    public static List<Lamp> Here() {
        var here = new List<Lamp>();
        Each(delegate(string path, IntPtr its) {
            var parts = path.Split('#');
            string model = parts.Length > 1 ? parts[1] : path;
            here.Add(new DeskMonitor { Path = path, Model = model, Id = "monitor " + path, Name = "monitor" + (here.Count + 1) + " " + model });
        });
        return here;
    }

    public override string Read() {
        var said = new StringBuilder(Name);
        if (!With(delegate(IntPtr its) {
            int length;
            string can = null;
            if (GetCapabilitiesStringLength(its, out length) && length > 0) {
                var text = new byte[length];
                if (CapabilitiesRequestAndCapabilitiesReply(its, text, length)) can = Encoding.ASCII.GetString(text).TrimEnd('\0');
            }
            said.Append(": power mode (0xD6) " + Said(its, Power) + ", brightness (0x10) " + Said(its, Brightness) + ", says it can " + (can ?? "nothing"));
        })) said.Append(": not there any more");
        return said.ToString();
    }
    static string Said(IntPtr its, byte code) {
        uint now, max;
        return Get(its, code, out now, out max) ? now + " of " + max : "no answer (error " + Marshal.GetLastWin32Error() + ")";
    }

    public override string Was() {
        string was = null;
        Silent = true;
        With(delegate(IntPtr its) {
            uint power, light, max;
            bool powers = Get(its, Power, out power, out max);
            Silent = !powers;
            if (powers && power != Running) return;   // already off by somebody's hand: left as it is
            bool lit = Get(its, Brightness, out light, out max);
            Silent &= !lit;
            was = Plan(powers && !ByBrightness, lit ? (int)light : -1);
        });
        return was;
    }

    /// What to put back: "power" for one that may be told to stand by, with its brightness in case it does not take that.
    public static string Plan(bool mayStandBy, int brightness) {
        if (mayStandBy) return brightness > 0 ? "power " + brightness : "power";
        return brightness > 0 ? "brightness " + brightness : null;
    }

    public override string Out(string was, WaitHandle hurry) {
        var words = was.Split(' ');
        string now = was;
        bool slept = false;
        With(delegate(IntPtr its) {
            if (words[0] == "power" && Set(its, Power, Asleep)) {
                uint mode, max;
                // Cut short, it counts as taken: what follows wakes it, which does no harm to one that never slept.
                if (Wait(hurry, 2000) || !Get(its, Power, out mode, out max) || mode != Running) { slept = true; now = "power"; return; }
            }
            if (words.Length > 1 && Set(its, Brightness, 0)) now = "brightness " + words[1];
        });
        if (slept && !With(delegate { })) ByBrightness = true;   // it dropped off the list: not again
        return now;
    }

    public override bool Back(string was) {
        var words = was.Split(' ');
        bool done = false;
        With(delegate(IntPtr its) {
            // Always told to run: a monitor that says it never stood by (LG's GP850 takes the order and reads 1 throughout) may still have.
            done = Set(its, Power, Running) || words[0] != "power";
            uint brightness;
            if (words.Length > 1 && uint.TryParse(words[1], out brightness)) done &= Set(its, Brightness, brightness);
        });
        return done;
    }

    public override bool Confirm(string was) {
        if (!was.StartsWith("power")) return true;
        bool awake = false;
        With(delegate(IntPtr its) {
            uint mode, max;
            awake = Get(its, Power, out mode, out max) && mode == Running;
            if (!awake) awake = Set(its, Power, Running);
        });
        return awake;
    }

    /// False when Windows has no such monitor now.
    bool With(Action<IntPtr> use) {
        bool there = false;
        Each(delegate(string path, IntPtr its) {
            if (there || path != Path) return;
            there = true;
            use(its);
        });
        return there;
    }

    /// Each monitor on a graphics card Windows draws on, with its handle for as long as `use` runs. A virtual screen, as the TV's is, hangs on
    /// no card of the PCI bus.
    static void Each(Action<string, IntPtr> use) {
        var paths = new Dictionary<string, List<string>>();
        var card = new Device { Size = Marshal.SizeOf(typeof(Device)) };
        for (int i = 0; EnumDisplayDevicesW(null, i, ref card, 0); i++) {
            if (card.Id == null || !card.Id.StartsWith(@"PCI\", StringComparison.OrdinalIgnoreCase)) continue;
            var its = new List<string>();
            var screen = new Device { Size = Marshal.SizeOf(typeof(Device)) };
            for (int j = 0; EnumDisplayDevicesW(card.Name, j, ref screen, 1); j++)   // 1: its path, the same after a restart
                if ((screen.Flags & 1) != 0) its.Add(screen.Id);   // active
            paths[card.Name] = its;
        }
        MonitorProc each = delegate(IntPtr monitor, IntPtr dc, IntPtr rect, IntPtr data) {
            var info = new Info { Size = Marshal.SizeOf(typeof(Info)) };
            List<string> its;
            int count;
            if (!GetMonitorInfoW(monitor, ref info) || !paths.TryGetValue(info.Card, out its)
                || !GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, out count) || count == 0) return true;
            var physical = new Physical[count];
            if (!GetPhysicalMonitorsFromHMONITOR(monitor, count, physical)) return true;
            try {
                for (int i = 0; i < count && i < its.Count; i++)
                    if (its[i].IndexOf("#PNK", StringComparison.OrdinalIgnoreCase) < 0) use(its[i], physical[i].Handle);
            } finally { DestroyPhysicalMonitors(count, physical); }
            return true;
        };
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, each, IntPtr.Zero);
        GC.KeepAlive(each);
    }

    /// Now and then a monitor lets a question or an order go by (two of about thirty, 2026-12-26), so each is repeated, up to three times.
    static bool Get(IntPtr its, byte code, out uint now, out uint max) {
        for (int tries = 0; ; tries++) {
            if (GetVCPFeatureAndVCPFeatureReply(its, code, IntPtr.Zero, out now, out max)) return true;
            if (tries == 3) return false;
            Thread.Sleep(120);
        }
    }
    static bool Set(IntPtr its, byte code, uint value) {
        for (int tries = 0; ; tries++) {
            if (SetVCPFeature(its, code, value)) return true;
            if (tries == 3) return false;
            Thread.Sleep(120);
        }
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Device {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Text;
        public int Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Info {
        public int Size, Left, Top, Right, Bottom, WorkLeft, WorkTop, WorkRight, WorkBottom, Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Card;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Physical {
        public IntPtr Handle;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Text;
    }
    delegate bool MonitorProc(IntPtr monitor, IntPtr dc, IntPtr rect, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string device, int index, ref Device found, int flags);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorProc each, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr monitor, ref Info info);
    [DllImport("dxva2.dll", SetLastError = true)] static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr monitor, out int count);
    [DllImport("dxva2.dll", SetLastError = true)] static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr monitor, int count, [In, Out] Physical[] found);
    [DllImport("dxva2.dll")] static extern bool DestroyPhysicalMonitors(int count, [In] Physical[] found);
    [DllImport("dxva2.dll", SetLastError = true)] static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr monitor, byte code, IntPtr type, out uint now, out uint max);
    [DllImport("dxva2.dll", SetLastError = true)] static extern bool SetVCPFeature(IntPtr monitor, byte code, uint value);
    [DllImport("dxva2.dll", SetLastError = true)] static extern bool GetCapabilitiesStringLength(IntPtr monitor, out int length);
    [DllImport("dxva2.dll", SetLastError = true)] static extern bool CapabilitiesRequestAndCapabilitiesReply(IntPtr monitor, byte[] text, int length);
}

/// One interface of a USB or Bluetooth input device (learn.microsoft.com/windows-hardware/drivers/hid).
public class Hid {
    public string Path;
    public ushort Vendor, Product, Page, Usage;
    public int In, Out, Feature;   // bytes of a report, with its number

    public override string ToString() {
        return Vendor.ToString("x4") + ":" + Product.ToString("x4") + " usage " + Page.ToString("x4") + "/" + Usage.ToString("x2") +
            " reports in " + In + " out " + Out + " feature " + Feature;
    }

    public static List<Hid> All() {
        var found = new List<Hid>();
        Guid hid;
        HidD_GetHidGuid(out hid);
        IntPtr list = SetupDiGetClassDevsW(ref hid, IntPtr.Zero, IntPtr.Zero, 0x12);   // present, with an interface
        if (list == (IntPtr)(-1)) return found;
        IntPtr detail = Marshal.AllocHGlobal(2048);
        try {
            var one = new Interface { Size = Marshal.SizeOf(typeof(Interface)) };
            for (int i = 0; SetupDiEnumDeviceInterfaces(list, IntPtr.Zero, ref hid, i, ref one); i++) {
                Marshal.WriteInt32(detail, IntPtr.Size == 8 ? 8 : 6);
                if (!SetupDiGetDeviceInterfaceDetailW(list, ref one, detail, 2048, IntPtr.Zero, IntPtr.Zero)) continue;
                var its = new Hid { Path = Marshal.PtrToStringUni(detail + 4) };
                using (var handle = its.Open(0, 0)) {
                    if (handle.IsInvalid) continue;
                    var ids = new Attributes { Size = 12 };
                    IntPtr data;
                    var caps = new ushort[32];
                    if (!HidD_GetAttributes(handle, ref ids) || !HidD_GetPreparsedData(handle, out data)) continue;
                    if (HidP_GetCaps(data, caps) == 0x110000) {
                        its.Usage = caps[0]; its.Page = caps[1]; its.In = caps[2]; its.Out = caps[3]; its.Feature = caps[4];
                    }
                    HidD_FreePreparsedData(data);
                    its.Vendor = ids.Vendor; its.Product = ids.Product;
                }
                found.Add(its);
            }
        } finally {
            Marshal.FreeHGlobal(detail);
            SetupDiDestroyDeviceInfoList(list);
        }
        return found;
    }

    /// With no access at all a feature report still passes, also of a mouse or keyboard, which Windows lets nobody else open.
    public SafeFileHandle Open(uint access, uint flags) { return CreateFileW(Path, access, 3, IntPtr.Zero, 3, flags, IntPtr.Zero); }

    /// The report numbered `report`, or null where the device did not answer. `got`: how many bytes it sent.
    public byte[] GetFeature(byte report, out int got) {
        var data = new byte[Feature];
        data[0] = report;
        got = 0;
        using (var its = Open(0, 0))
            if (!its.IsInvalid && DeviceIoControl(its, 0xB0192, data, data.Length, data, data.Length, out got, IntPtr.Zero)) return data;
        return null;
    }

    /// Windows wants the longest report's length, whichever report this is.
    public bool SetFeature(byte[] report) {
        var data = new byte[Math.Max(Feature, report.Length)];
        Array.Copy(report, data, report.Length);
        using (var its = Open(0, 0)) return !its.IsInvalid && HidD_SetFeature(its, data, data.Length);
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Interface { public int Size; public Guid Class; public int Flags; public IntPtr Reserved; }
    [StructLayout(LayoutKind.Sequential)]
    struct Attributes { public int Size; public ushort Vendor, Product, Version; }
    [DllImport("hid.dll")] static extern void HidD_GetHidGuid(out Guid hid);
    [DllImport("hid.dll")] static extern bool HidD_GetAttributes(SafeFileHandle device, ref Attributes attributes);
    [DllImport("hid.dll")] static extern bool HidD_GetPreparsedData(SafeFileHandle device, out IntPtr data);
    [DllImport("hid.dll")] static extern bool HidD_FreePreparsedData(IntPtr data);
    [DllImport("hid.dll")] static extern int HidP_GetCaps(IntPtr data, ushort[] caps);
    [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_SetFeature(SafeFileHandle device, byte[] report, int length);
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] static extern IntPtr SetupDiGetClassDevsW(ref Guid kind, IntPtr enumerator, IntPtr window, int flags);
    [DllImport("setupapi.dll")] static extern bool SetupDiEnumDeviceInterfaces(IntPtr list, IntPtr device, ref Guid kind, int index, ref Interface found);
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] static extern bool SetupDiGetDeviceInterfaceDetailW(IntPtr list, ref Interface one, IntPtr detail, int size, IntPtr needed, IntPtr device);
    [DllImport("setupapi.dll")] static extern bool SetupDiDestroyDeviceInfoList(IntPtr list);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr security, uint how, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool DeviceIoControl(SafeFileHandle device, uint code, byte[] send, int sends, byte[] got, int room, out int length, IntPtr overlapped);
}

/// The lights of an MSI board (Mystic Light, 185 bytes). The layout is OpenRGB's (Controllers/MSIMotherboardController, its 185-byte
/// controller, which lists board MS-7D30): report 0x52 holds eighteen zones and, last, whether the board is to save them.
public class Board : Lamp {
    public const int Length = 185;
    /// Where each zone starts; an effect is its first byte, and 0 is none. 53 is the Corsair header, which keeps other things at its fifth byte.
    static readonly int[] Zones = { 1, 11, 21, 31, 42, 53, 64, 74, 84, 94, 104, 114, 124, 134, 144, 154, 164, 174 };
    Hid its;

    public static Lamp Find(List<Hid> all) {
        var its = all.Find(one => one.Vendor == 0x1462 && one.Product == 0x7D30 && one.Feature >= Length);
        return its == null ? null : new Board { its = its, Id = "board", Name = "board (MSI Mystic Light " + its + ")" };
    }

    byte[] State() {
        int got;
        var data = its.GetFeature(0x52, out got);
        if (data == null || got < Length || got > Length + 1 || data[0] != 0x52) return null;
        var state = new byte[Length];
        Array.Copy(data, state, Length);
        return state;
    }

    public override string Read() {
        var state = State();
        return Name + (state == null ? ": no answer to report 0x52" : ": " + Hex(state));
    }
    public override string Was() { var state = State(); return state == null ? null : Hex(state); }

    /// Every zone without effect and at no brightness, not to be saved.
    public static byte[] Dark(byte[] state) {
        var dark = (byte[])state.Clone();
        foreach (var zone in Zones) {
            dark[zone] = 0;
            if (zone != 53) dark[zone + 4] &= unchecked((byte)~0x7C);
        }
        dark[Length - 1] = 0;
        return dark;
    }

    public override string Out(string was, WaitHandle hurry) {
        var state = Bytes(was);
        if (state != null && state.Length == Length) its.SetFeature(Dark(state));
        return was;
    }
    public override bool Back(string was) {
        var state = Bytes(was);
        if (state == null || state.Length != Length) return true;   // nothing that can be put back
        state[Length - 1] = 0;
        return its.SetFeature(state);
    }
}

/// Razer's devices, by the 90-byte report openrazer and OpenRGB send (openrazer driver/razercommon.c and razerchromacommon.c): brightness
/// by zone, not saved, and a wireless mouse's time to idle sleep.
public class Razer : Lamp {
    /// Where a value is set and read: what shows now. 1 would be what the device keeps, which this leaves alone.
    const byte Live = 0;
    /// openrazer's shortest.
    const int Soon = 60;
    Hid its;
    byte transaction;
    byte[] zones;
    bool sleeps;

    static Razer Find(List<Hid> all, ushort product) {
        var its = all.Find(one => one.Vendor == 0x1532 && one.Product == product && one.Feature >= 91 && one.Path.ToLowerInvariant().Contains("mi_00"));
        return its == null ? null : new Razer { its = its };
    }

    public static Lamp Argb(List<Hid> all) {
        var found = Find(all, 0x0F1F);
        if (found == null) return null;
        found.Id = "argb";
        found.Name = "argb (Razer Chroma Addressable RGB Controller " + found.its + ")";
        found.transaction = 0x3F;
        found.zones = new byte[] { 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F };   // its six headers
        return found;
    }

    /// The Cobra Pro: 00AF on its cable, 00B0 through its receiver, where it also has a battery to sleep for.
    public static Lamp Mouse(List<Hid> all) {
        var wired = Find(all, 0x00AF);
        var found = wired ?? Find(all, 0x00B0);
        if (found == null) return null;
        found.Id = "mouse";
        found.Name = "mouse (Razer Cobra Pro " + found.its + ")";
        found.transaction = 0x1F;
        found.zones = new byte[] { 0x01, 0x04, 0x0A };   // wheel, logo, underneath; 0 it refuses
        found.sleeps = wired == null;
        return found;
    }

    /// The report as it goes out, its number (0) first. The checksum is all bytes from the third to the 88th, exclusive-or.
    public static byte[] Packet(byte transaction, byte kind, byte command, params byte[] arguments) {
        var packet = new byte[91];
        packet[2] = transaction;
        packet[6] = (byte)arguments.Length;
        packet[7] = kind;
        packet[8] = command;
        Array.Copy(arguments, 0, packet, 9, arguments.Length);
        for (int i = 3; i < 89; i++) packet[89] ^= packet[i];
        return packet;
    }

    /// The answer's arguments, or null. Behind a receiver a device first says it is busy; one that is asleep says it did not get through.
    byte[] Ask(byte kind, byte command, params byte[] arguments) {
        var sent = Packet(transaction, kind, command, arguments);
        if (!its.SetFeature(sent)) return null;
        for (int tries = 0; tries < 20; tries++) {
            Thread.Sleep(tries == 0 ? 35 : 20);
            int got;
            var answer = its.GetFeature(0, out got);
            if (answer == null) return null;
            if (answer[1] == 1) continue;   // busy
            if (answer[1] != 2 || answer[7] != kind || answer[8] != command) return null;
            var said = new byte[arguments.Length];
            Array.Copy(answer, 9, said, 0, said.Length);
            return said;
        }
        return null;
    }

    int Brightness(byte zone) { var said = Ask(0x0F, 0x84, Live, zone, 0); return said == null ? -1 : said[2]; }
    int Idle() { var said = Ask(0x07, 0x83, 0, 0); return said == null ? -1 : said[0] << 8 | said[1]; }
    bool Set(byte zone, byte brightness) { return Ask(0x0F, 0x04, Live, zone, brightness) != null; }
    bool Sleep(int seconds) { return Ask(0x07, 0x03, (byte)(seconds >> 8), (byte)seconds) != null; }

    public override string Read() {
        var said = new StringBuilder(Name + ":");
        foreach (var zone in zones) said.Append(" brightness[" + zone.ToString("x2") + "]=" + Brightness(zone));
        if (sleeps) said.Append(" idle sleep after " + Idle() + " s");
        return said.Append(" (-1: no answer)").ToString();
    }

    public override string Was() {
        var levels = new int[zones.Length];
        for (int i = 0; i < zones.Length; i++)
            if ((levels[i] = Brightness(zones[i])) < 0) return null;
        return Kept(levels, sleeps ? Idle() : -1);
    }
    /// "255,255 300": the zones' brightness and, where it is to be changed, the idle time.
    public static string Kept(int[] brightness, int idle) { return string.Join(",", brightness) + (idle > 0 ? " " + idle : ""); }

    public override string Out(string was, WaitHandle hurry) {
        foreach (var zone in zones) Set(zone, 0);
        if (was.Contains(" ")) Sleep(Soon);
        return was;
    }
    public override bool Back(string was) {
        var words = was.Split(' ');
        var levels = words[0].Split(',');
        bool done = true;
        byte level;
        int idle;
        for (int i = 0; i < zones.Length && i < levels.Length; i++)
            if (byte.TryParse(levels[i], out level)) done &= Set(zones[i], level);
        if (words.Length > 1 && int.TryParse(words[1], out idle)) done &= Sleep(idle);
        return done;
    }
}

/// A keyboard with VIA (QMK quantum/via.c, protocol 11 and newer): its lights' brightness over the raw HID interface (usage FF60/61), set
/// without the command that saves. Channel 3 is the RGB matrix, value 1 its brightness.
public class Keyboard : Lamp {
    const byte Version = 0x01, SetValue = 0x07, GetValue = 0x08, Matrix = 3, Level = 1;
    Hid its;

    public static Lamp Find(List<Hid> all) {
        var its = all.Find(one => one.Vendor == 0x3434 && one.Page == 0xFF60 && one.Usage == 0x61 && one.In >= 33 && one.Out >= 33);
        return its == null ? null : new Keyboard { its = its, Id = "keyboard", Name = "keyboard (Keychron VIA " + its + ")" };
    }

    /// The report as it goes out: its number (0), the command, and the rest of 32 bytes.
    public static byte[] Packet(int length, params byte[] command) {
        var packet = new byte[length];
        Array.Copy(command, 0, packet, 1, command.Length);
        return packet;
    }

    /// The answer to `command`, which the keyboard echoes (0xFF first where it does not know it); null after half a second.
    byte[] Ask(int echoed, params byte[] command) {
        try {
            using (var handle = its.Open(0xC0000000, 0x40000000)) {   // read and write, overlapped: a read can be given up
                if (handle.IsInvalid) return null;
                using (var line = new FileStream(handle, FileAccess.ReadWrite, its.In, true)) {
                    var sent = Packet(its.Out, command);
                    line.Write(sent, 0, sent.Length);
                    line.Flush();
                    for (int tries = 0; tries < 4; tries++) {
                        var got = new byte[its.In];
                        var reading = line.BeginRead(got, 0, got.Length, null, null);
                        if (!reading.AsyncWaitHandle.WaitOne(500)) return null;   // closing the handle ends the read
                        line.EndRead(reading);
                        int same = 0;
                        while (same < echoed && got[1 + same] == command[same]) same++;
                        if (same == echoed) return got;
                    }
                }
            }
        } catch (IOException) { }   // unplugged just now
        return null;
    }

    int Protocol() { var said = Ask(1, Version); return said == null ? -1 : said[2] << 8 | said[3]; }
    int Brightness() {
        var said = Ask(3, GetValue, Matrix, Level);
        return said == null ? -1 : said[4];
    }

    public override string Read() {
        return Name + ": VIA protocol " + Protocol() + ", brightness " + Brightness() + " (-1: no answer)";
    }
    public override string Was() {
        if (Protocol() < 11) return null;
        int now = Brightness();
        return now > 0 ? now.ToString() : null;
    }
    public override string Out(string was, WaitHandle hurry) {
        Ask(3, SetValue, Matrix, Level, 0);
        return was;
    }
    public override bool Back(string was) {
        byte level;
        if (!byte.TryParse(was, out level)) return true;
        if (Ask(3, SetValue, Matrix, Level, level) == null) return false;
        // It scales what it is told and rounds down, so what was read reads one lower once set (255 as 254, 254 as 253): one step dimmer each time.
        return level == 255 || Brightness() >= level || Ask(3, SetValue, Matrix, Level, (byte)(level + 1)) != null;
    }
}

/// The graphics card's own light (Founders cards), by NVAPI's illumination zones (NVIDIA's public nvapi.h, MIT:
/// NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS). The values in use are read and set, not the card's defaults.
public class Card : Lamp {
    /// 76 bytes of head and 32 zones of 200; version 1 in the upper half of the first word.
    public const int Length = 76 + 32 * 200;
    IntPtr gpu;

    public static Lamp Find() {
        try {
            if (Call<Start>(0x0150e828)() != 0) return null;
            var gpus = new IntPtr[64];
            int count;
            if (Call<Enumerate>(0xe5ac921f)(gpus, out count) != 0) return null;
            for (int i = 0; i < count; i++) {
                var card = new Card { gpu = gpus[i], Id = "gpu", Name = "gpu (the card's light)" };
                var state = card.State();
                if (state != null && BitConverter.ToInt32(state, 8) > 0) return card;
            }
        } catch (DllNotFoundException) { }        // no Nvidia card
        catch (EntryPointNotFoundException) { }
        catch (NotSupportedException) { }         // a driver without these calls
        return null;
    }

    byte[] State() {
        var state = new byte[Length];
        BitConverter.GetBytes(Length | 1 << 16).CopyTo(state, 0);
        return Control(0x3dbf5764, state);
    }
    byte[] Control(uint which, byte[] state) {
        IntPtr held = Marshal.AllocHGlobal(Length);
        try {
            Marshal.Copy(state, 0, held, Length);
            if (Call<Zones>(which)(gpu, held) != 0) return null;
            var said = new byte[Length];
            Marshal.Copy(held, said, 0, Length);
            return said;
        } finally { Marshal.FreeHGlobal(held); }
    }

    public override string Read() {
        var state = State();
        if (state == null) return Name + ": no answer";
        var said = new StringBuilder(Name + ": " + BitConverter.ToInt32(state, 8) + " zones");
        for (int i = 0; i < Math.Min(32, BitConverter.ToInt32(state, 8)); i++) {
            int zone = 76 + i * 200;
            var data = new byte[12];
            Array.Copy(state, zone + 8, data, 0, data.Length);
            said.Append("; zone " + i + " type " + BitConverter.ToInt32(state, zone) + " mode " + BitConverter.ToInt32(state, zone + 4) + " data " + Hex(data));
        }
        return said.ToString();
    }
    public override string Was() { var state = State(); return state == null ? null : Hex(state); }

    /// Every zone at no brightness. Where brightness stands depends on the zone's kind (1 RGB, 2 one fixed colour, 3 RGBW, 4 one colour) and on
    /// whether it holds one setting or swings between two (mode 1).
    public static byte[] Dark(byte[] state) {
        var dark = (byte[])state.Clone();
        for (int i = 0; i < Math.Min(32, BitConverter.ToInt32(state, 8)); i++) {
            int zone = 76 + i * 200, kind = BitConverter.ToInt32(state, zone), data = zone + 8;
            int size = kind == 1 ? 4 : kind == 3 ? 5 : kind == 2 || kind == 4 ? 1 : 0;
            if (size == 0) continue;
            dark[data + size - 1] = 0;
            if (BitConverter.ToInt32(state, zone + 4) == 1) dark[data + 2 * size - 1] = 0;
        }
        return dark;
    }

    public override string Out(string was, WaitHandle hurry) {
        var state = Bytes(was);
        if (state != null && state.Length == Length) Control(0x197d065e, Dark(state));
        return was;
    }
    public override bool Back(string was) {
        var state = Bytes(was);
        return state == null || state.Length != Length || Control(0x197d065e, state) != null;
    }

    static T Call<T>(uint id) where T : class {
        IntPtr at = QueryInterface(id);
        if (at == IntPtr.Zero) throw new NotSupportedException();
        return (T)(object)Marshal.GetDelegateForFunctionPointer(at, typeof(T));
    }
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Start();
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Enumerate([Out] IntPtr[] gpus, out int count);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Zones(IntPtr gpu, IntPtr control);
    [DllImport("nvapi64.dll", EntryPoint = "nvapi_QueryInterface", CallingConvention = CallingConvention.Cdecl)] static extern IntPtr QueryInterface(uint id);
}
