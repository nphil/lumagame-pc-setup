// What Windows offers that .NET has no words for.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32;

static class Native {
    /// How the display adapter is called that the streaming program makes for the TV, by the first words of its name, and how many times as fast as the
    /// stream it runs that screen. Nothing else here depends on which program that is; setup.ps1 writes it down.
    static readonly string[] tvCard = File.ReadAllLines(Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "tv-screen.txt"));

    public struct Screen {
        public Rectangle At;
        public bool Tv;
        public string Name;
        public override string ToString() { return (Tv ? "TV " : "") + At; }
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct RawDevice {
        ushort page, usage;
        int flags;
        IntPtr window;
        public RawDevice(ushort usage, IntPtr window) { page = 1; this.usage = usage; flags = 0x100; this.window = window; }   // whoever is in front
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Adapter {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Card;
        public int State;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Monitor {
        public int Size, Left, Top, Right, Bottom, WorkLeft, WorkTop, WorkRight, WorkBottom, Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
    }
    [StructLayout(LayoutKind.Sequential)] struct LastInput { public int Size; public uint At; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct Entry {
        public int Size, Uses, Id;
        public IntPtr Heap;
        public int Module, Threads, Parent, Priority, Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
    }
    delegate bool Each(IntPtr monitor, IntPtr dc, IntPtr at, IntPtr data);
    delegate bool EachWindow(IntPtr window, IntPtr data);

    public static List<Screen> Screens() {
        var tv = new List<string>();
        var adapter = new Adapter { Size = Marshal.SizeOf(typeof(Adapter)) };
        for (int i = 0; EnumDisplayDevicesW(null, i, ref adapter, 0); i++)
            if ((adapter.State & 1) != 0 && adapter.Card.StartsWith(tvCard[0])) tv.Add(adapter.Name);
        var screens = new List<Screen>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr monitor, IntPtr dc, IntPtr at, IntPtr data) {
            var one = new Monitor { Size = Marshal.SizeOf(typeof(Monitor)) };
            if (GetMonitorInfoW(monitor, ref one))
                screens.Add(new Screen { At = Rectangle.FromLTRB(one.Left, one.Top, one.Right, one.Bottom), Tv = tv.Contains(one.Name), Name = one.Name });
            return true;
        }, IntPtr.Zero);
        return screens;
    }

    /// How many pictures a second go from the TV's screen to the TV.
    public static int RateOf(Screen tv) {
        var mode = new byte[220];   // DEVMODEW
        BitConverter.GetBytes((short)mode.Length).CopyTo(mode, 68);
        int rate = EnumDisplaySettingsW(tv.Name, -1, mode) ? BitConverter.ToInt32(mode, 184) : 0;
        if (rate <= 1) return 60;   // whatever is usual with it
        return tvCard.Length > 1 ? rate / int.Parse(tvCard[1]) : rate;
    }

    /// Windows opens what is started on the main screen. The streaming program makes the TV's the main one when a stream begins, but a monitor that wakes up
    /// after that has Windows go back to the order it remembers, and the game then opens on the desk while the TV shows an empty desktop.
    public static void TvFirst() {
        var tv = Screens().Find(s => s.Tv).At;
        if (tv.Location != Point.Empty) Log.Say("the TV's screen was not the main one: " + (First(tv) ? "it is again" : "Windows leaves it so"));
    }

    /// Makes the screen at this place the main one, until the next change of screens. The main one is where all places are counted from.
    public static bool First(Rectangle at) {
        int paths, modes;
        if (GetDisplayConfigBufferSizes(2, out paths, out modes) != 0) return false;
        byte[] path = new byte[paths * 72], mode = new byte[modes * 64];
        if (QueryDisplayConfig(2, ref paths, path, ref modes, mode, IntPtr.Zero) != 0) return false;
        for (int i = 0; i < modes * 64; i += 64) {
            if (BitConverter.ToInt32(mode, i) != 1) continue;   // what a monitor gets, not where a picture lies
            BitConverter.GetBytes(BitConverter.ToInt32(mode, i + 28) - at.X).CopyTo(mode, i + 28);
            BitConverter.GetBytes(BitConverter.ToInt32(mode, i + 32) - at.Y).CopyTo(mode, i + 32);
        }
        return SetDisplayConfig(paths, path, modes, mode, 0x4A0) == 0;   // applied as given, not remembered
    }

    public static List<Entry> Processes() {
        var all = new List<Entry>();
        var one = new Entry { Size = Marshal.SizeOf(typeof(Entry)) };
        var list = CreateToolhelp32Snapshot(2, 0);
        for (bool more = Process32FirstW(list, ref one); more; more = Process32NextW(list, ref one)) all.Add(one);
        CloseHandle(list);
        return all;
    }

    /// The ones somebody can see, from the front to the back. Some that pass for visible are a few points large, or put away by Windows.
    public static List<IntPtr> Windows() {
        var all = new List<IntPtr>();
        EnumWindows(delegate(IntPtr window, IntPtr data) {
            int away;
            if (!IsWindowVisible(window) || DwmGetWindowAttribute(window, 14, out away, 4) == 0 && away != 0) return true;
            var at = At(window);
            if (IsIconic(window) || at.Width >= 200 && at.Height >= 120) all.Add(window);
            return true;
        }, IntPtr.Zero);
        return all;
    }

    /// Where a program lies; `null` for one that is closed to this account.
    public static string ProgramAt(int id) {
        var program = OpenProcess(0x1000, false, id);
        if (program == IntPtr.Zero) return null;
        var at = new StringBuilder(1024);
        int length = at.Capacity;
        bool known = QueryFullProcessImageNameW(program, 0, at, ref length);
        CloseHandle(program);
        return known ? at.ToString() : null;
    }

    public static bool IsOnTop(IntPtr window) { return (GetWindowLongW(window, -20) & 8) != 0; }

    /// Whether a window asks for no attention: a picture while a game loads, a notice in the corner, the taskbar.
    public static bool IsAside(IntPtr window) { return (GetWindowLongW(window, -20) & 0x08000080) != 0; }

    /// Whether a program looks at controllers itself, which takes one of these parts of Windows. One that is closed to this account is a game that
    /// is guarded.
    public static bool LooksAtPads(int id) {
        var loaded = Loaded(id);
        return loaded == null || loaded.Exists(one => Regex.IsMatch(one, @"\\(xinput|dinput|gameinput|sdl|windows\.gaming\.input)[^\\]*$", RegexOptions.IgnoreCase));
    }

    /// The libraries a program loaded; `null` for one that is closed to this account.
    public static List<string> Loaded(int id) {
        var program = OpenProcess(0x410, false, id);
        if (program == IntPtr.Zero) return null;
        var parts = new IntPtr[1024];
        int size;
        var loaded = new List<string>();
        if (K32EnumProcessModulesEx(program, parts, parts.Length * IntPtr.Size, out size, 3))
            for (int i = 0; i < Math.Min(size / IntPtr.Size, parts.Length); i++) {
                var at = new StringBuilder(1024);
                K32GetModuleFileNameExW(program, parts[i], at, at.Capacity);
                loaded.Add(at.ToString());
            }
        CloseHandle(program);
        return loaded;
    }

    public static int OwnerOf(IntPtr window) {
        int number;
        GetWindowThreadProcessId(window, out number);
        return number;
    }

    public static string ProgramOf(IntPtr window) {
        try { return Process.GetProcessById(OwnerOf(window)).ProcessName; } catch (ArgumentException) { return "nothing"; }
    }

    public static string TitleOf(IntPtr window) {
        var title = new StringBuilder(200);
        GetWindowTextW(window, title, title.Capacity);
        return title.ToString();
    }

    static string KindOf(IntPtr window) {
        var kind = new StringBuilder(99);
        GetClassNameW(window, kind, kind.Capacity);
        return kind.ToString();
    }

    /// Whether this is Windows' own word over everything, such as that it refused something to a program. The Enter key presses its "Close", and
    /// the program waits for that. Escape does nothing to it on Windows 11 25H2. An older box may follow it, under the name of the file it is about.
    public static bool IsWord(IntPtr window) {
        string kind = KindOf(window);
        return kind == "Shell_SystemDialog" || kind == "#32770" && Regex.IsMatch(TitleOf(window), @"^[A-Z]:\\.+[.](exe|msi|cmd|bat)$", RegexOptions.IgnoreCase);
    }

    public static Rectangle At(IntPtr window) {
        var at = new int[4];
        GetWindowRect(window, at);
        return Rectangle.FromLTRB(at[0], at[1], at[2], at[3]);
    }
    public static long Area(IntPtr window) {
        var at = At(window);
        return (long)at.Width * at.Height;
    }

    /// Where a program draws in its window, on the screen.
    public static Rectangle Inside(IntPtr window) {
        int[] size = new int[4], at = new int[2];
        GetClientRect(window, size);
        ClientToScreen(window, at);
        return new Rectangle(at[0], at[1], size[2], size[3]);
    }

    /// Whether a window shows a title bar and is no box with a question. Some that fill the screen keep the bar among their properties and draw over it.
    public static bool HasBar(IntPtr window) {
        return (GetWindowLongW(window, -16) & 0xC00000) == 0xC00000 && Inside(window).Y - At(window).Y > 8 && KindOf(window) != "#32770";
    }

    /// Takes a window's bar and frame off and puts it there. Waits for the program the window is of.
    public static void WithoutFrame(IntPtr window, Rectangle at) {
        SetWindowLongW(window, -16, GetWindowLongW(window, -16) & ~0xC40000);
        SetWindowPos(window, IntPtr.Zero, at.X, at.Y, at.Width, at.Height, 0x24);
    }

    /// Starts a program as if Windows' desktop did, and says its number, 0 if it did not start. What this program starts itself passes for a part of
    /// it: the streaming program would show the TV the PC as soon as any of that has a window, and end all of it with this one.
    public static int Start(string program, string arguments) {
        int desktop = OwnerOf(GetShellWindow());
        if (desktop == 0) desktop = OwnerOf(FindWindowW(null, Rest.Title));   // no desktop in this account: the resting program stands for it
        var parent = OpenProcess(0x80, false, desktop != 0 ? desktop : Process.GetCurrentProcess().Id);
        IntPtr size = IntPtr.Zero, of = Marshal.AllocHGlobal(IntPtr.Size);
        InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
        var list = Marshal.AllocHGlobal(size);
        InitializeProcThreadAttributeList(list, 1, 0, ref size);
        Marshal.WriteIntPtr(of, parent);
        UpdateProcThreadAttribute(list, 0, new IntPtr(0x20000), of, new IntPtr(IntPtr.Size), IntPtr.Zero, IntPtr.Zero);
        byte[] how = new byte[112], made = new byte[24];   // STARTUPINFOEX, PROCESS_INFORMATION
        BitConverter.GetBytes(how.Length).CopyTo(how, 0);
        BitConverter.GetBytes(list.ToInt64()).CopyTo(how, 104);
        var line = new StringBuilder("\"" + program + "\" " + arguments);
        bool did = CreateProcessW(null, line, IntPtr.Zero, IntPtr.Zero, false, 0x80000, IntPtr.Zero, Path.GetDirectoryName(program), how, made);
        DeleteProcThreadAttributeList(list);
        Marshal.FreeHGlobal(list);
        Marshal.FreeHGlobal(of);
        CloseHandle(parent);
        if (!did) return 0;
        CloseHandle(new IntPtr(BitConverter.ToInt64(made, 0)));
        CloseHandle(new IntPtr(BitConverter.ToInt64(made, 8)));
        return BitConverter.ToInt32(made, 16);
    }

    public static void ToMiddle(IntPtr window, Rectangle screen) {
        var size = At(window).Size;
        SetWindowPos(window, IntPtr.Zero, screen.X + (screen.Width - size.Width) / 2, screen.Y + (screen.Height - size.Height) / 2, 0, 0, 0x4015);
    }

    /// Windows keeps a program that no hand started behind whatever is in front. The Alt key is what lets another one lift that rule; the Start
    /// menu, which opens by itself at an account's first sign-in, has to go first.
    public static void LetComeForward() {
        if (KindOf(GetForegroundWindow()) == "Windows.UI.Core.CoreWindow") Press(27);
        keybd_event(18, 0, 0, UIntPtr.Zero);
        SystemParametersInfoW(0x2001, 0, IntPtr.Zero, 3);   // the time a program has to leave the one in front alone
        keybd_event(18, 0, 2, UIntPtr.Zero);
    }

    /// Many a game answers nothing while it loads. After 5 s of that Windows puts a pale copy in the place of its window, with "Not Responding" on it,
    /// and the game drops out of full screen. In this account it waits a minute.
    public static void LetLoad() { SystemParametersInfoW(0x79, 60000, IntPtr.Zero, 0); }

    public static bool Answers(IntPtr window) {
        IntPtr said;
        return SendMessageTimeoutW(window, 0, IntPtr.Zero, IntPtr.Zero, 0, 200, out said) != IntPtr.Zero;
    }

    /// The pointer stays on the TV's screen: beside it are the monitors at the desk, where nobody on the couch finds it again. A game that holds it on
    /// a part of the screen itself goes on doing so, and Windows lets go of it whenever another window comes in front.
    public static void KeepPointer(Rectangle tv) {
        int[] now = new int[4], to = { tv.Left, tv.Top, tv.Right, tv.Bottom };
        if (!GetClipCursor(now) || !tv.Contains(Rectangle.FromLTRB(now[0], now[1], now[2], now[3]))) ClipCursor(to);
    }
    public static void FreePointer() { ClipCursor(null); }

    /// Presses keys together.
    public static void Press(params byte[] keys) {
        foreach (var key in keys) keybd_event(key, 0, 0, UIntPtr.Zero);
        for (int i = keys.Length - 1; i >= 0; i--) keybd_event(keys[i], 0, 2, UIntPtr.Zero);
    }

    /// The power plan in use.
    public static Guid Plan {
        get {
            IntPtr at;
            if (PowerGetActiveScheme(IntPtr.Zero, out at) != 0) return Guid.Empty;
            var plan = (Guid)Marshal.PtrToStructure(at, typeof(Guid));
            LocalFree(at);
            return plan;
        }
        set { PowerSetActiveScheme(IntPtr.Zero, ref value); }
    }

    /// Whether the plan in use puts the PC to sleep when nobody uses it.
    public static bool SleepsByItself() {
        IntPtr plan;
        int after = 0;
        if (PowerGetActiveScheme(IntPtr.Zero, out plan) != 0) return false;
        Guid sleep = new Guid("238c9fa8-0aad-41ed-83f4-97be242c8f20"), idle = new Guid("29f6c1db-86da-48c5-9fdb-f2b67b1f44da");
        PowerReadACValueIndex(IntPtr.Zero, plan, ref sleep, ref idle, out after);
        LocalFree(plan);
        return after != 0;
    }

    /// Since Windows started, without the time asleep.
    public static TimeSpan Awake() {
        long time;
        QueryUnbiasedInterruptTime(out time);
        return new TimeSpan(time);
    }

    /// Since the last key or move of the mouse in this account.
    public static TimeSpan Idle() {
        var last = new LastInput { Size = 8 };
        GetLastInputInfo(ref last);
        return TimeSpan.FromMilliseconds(unchecked((uint)Environment.TickCount - last.At));
    }

    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll", SetLastError = true)] public static extern bool RegisterRawInputDevices(RawDevice[] devices, int count, int size);
    [DllImport("user32.dll")] public static extern int GetRawInputData(IntPtr input, int what, byte[] data, ref int size, int header);
    [DllImport("user32.dll")] public static extern IntPtr SetCursor(IntPtr cursor);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, int flags);
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LastInput last);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string device, int index, ref Adapter adapter, int flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int which, [In, Out] byte[] mode);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, Each each, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr monitor, ref Monitor info);
    [DllImport("user32.dll")] static extern bool EnumWindows(EachWindow each, IntPtr data);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr window, int which);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, [Out] int[] at);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr window, int what);
    [DllImport("user32.dll")] static extern int SetWindowLongW(IntPtr window, int what, int value);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, [Out] int[] size);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, [In, Out] int[] at);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr window, int message, IntPtr w, IntPtr l, int how, int milliseconds, out IntPtr said);
    [DllImport("user32.dll")] static extern bool GetClipCursor([Out] int[] at);
    [DllImport("user32.dll")] static extern bool ClipCursor(int[] at);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder kind, int length);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(int what, int number, IntPtr value, int how);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder title, int length);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int what, out int value, int size);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int how);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte code, int what, UIntPtr more);
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(int which, out int paths, out int modes);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(int which, ref int paths, [Out] byte[] path, ref int modes, [Out] byte[] mode, IntPtr none);
    [DllImport("user32.dll")] static extern int SetDisplayConfig(int paths, byte[] path, int modes, byte[] mode, int how);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, int message, IntPtr w, IntPtr l);
    [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
    [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
    [DllImport("kernel32.dll")] static extern IntPtr CreateToolhelp32Snapshot(int what, int process);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32FirstW(IntPtr list, ref Entry one);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32NextW(IntPtr list, ref Entry one);
    [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(int right, bool inherited, int id);
    [DllImport("kernel32.dll")] static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
    [DllImport("kernel32.dll")]
    static extern bool UpdateProcThreadAttribute(IntPtr list, int flags, IntPtr what, IntPtr value, IntPtr size, IntPtr before, IntPtr returned);
    [DllImport("kernel32.dll")] static extern void DeleteProcThreadAttributeList(IntPtr list);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    static extern bool CreateProcessW(string program, StringBuilder line, IntPtr a, IntPtr b, bool inherits, int flags, IntPtr c, string folder, byte[] how, [Out] byte[] made);
    [DllImport("kernel32.dll")] public static extern bool GetProcessTimes(IntPtr program, out long began, out long gone, out long kernel, out long user);
    [DllImport("kernel32.dll")] public static extern int WaitForSingleObject(IntPtr handle, int milliseconds);
    [DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr program, out uint code);
    [DllImport("kernel32.dll")] public static extern bool TerminateProcess(IntPtr program, int code);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageNameW(IntPtr program, int how, StringBuilder at, ref int length);
    [DllImport("kernel32.dll")] static extern bool K32EnumProcessModulesEx(IntPtr program, [Out] IntPtr[] parts, int size, out int needed, int which);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern int K32GetModuleFileNameExW(IntPtr program, IntPtr part, StringBuilder at, int length);
    [DllImport("kernel32.dll")] public static extern int WTSGetActiveConsoleSessionId();
    [DllImport("kernel32.dll")] public static extern ulong GetTickCount64();
    [DllImport("kernel32.dll")] static extern bool QueryUnbiasedInterruptTime(out long time);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr memory);
    [DllImport("wtsapi32.dll")] public static extern bool WTSRegisterSessionNotification(IntPtr window, int flags);
    [DllImport("wtsapi32.dll")] public static extern bool WTSDisconnectSession(IntPtr server, int session, bool wait);
    [DllImport("wtsapi32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "WTSConnectSessionW")]
    public static extern bool WTSConnectSession(int session, int target, string password, bool wait);
    [DllImport("wtsapi32.dll", SetLastError = true)]
    public static extern bool WTSEnumerateSessionsW(IntPtr server, int reserved, int version, out IntPtr sessions, out int count);
    [DllImport("wtsapi32.dll")] public static extern bool WTSQuerySessionInformationW(IntPtr server, int session, int what, out IntPtr at, out int bytes);
    [DllImport("wtsapi32.dll")] public static extern void WTSFreeMemory(IntPtr memory);
    [DllImport("powrprof.dll")]
    public static extern int PowerEnumerate(IntPtr root, IntPtr plan, IntPtr group, int what, int index, byte[] found, ref int size);
    [DllImport("powrprof.dll")]
    public static extern int PowerWriteACValueIndex(IntPtr root, ref Guid plan, ref Guid group, ref Guid setting, int value);
    [DllImport("powrprof.dll")]
    static extern int PowerReadACValueIndex(IntPtr root, IntPtr plan, ref Guid group, ref Guid setting, out int value);
    [DllImport("powrprof.dll")] static extern int PowerGetActiveScheme(IntPtr root, out IntPtr plan);
    [DllImport("powrprof.dll")] static extern int PowerSetActiveScheme(IntPtr root, ref Guid plan);
}

/// The volume Windows keeps for each program at each loudspeaker.
static class Sound {
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Speakers { }
    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISpeakers { void EnumAudioEndpoints(int flow, int state, out IList found); [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out ISpeaker one); }
    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IList { void GetCount(out int count); void Item(int at, out ISpeaker one); }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISpeaker {
        void Activate(ref Guid what, int where, IntPtr with, [MarshalAs(UnmanagedType.IUnknown)] out object made);
        void Unused1();
        void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    }
    [ComImport, Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISessions { void Unused1(); void Unused2(); void GetSessionEnumerator(out ISessionList found); }
    [ComImport, Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISessionList { void GetCount(out int count); void GetSession(int at, out ISession one); }
    [ComImport, Guid("BFB7FF88-7239-4FC9-8FA2-07C950BE9C6D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISession {
        void GetState(out int state); void Unused2(); void Unused3(); void Unused4(); void Unused5(); void Unused6(); void Unused7(); void Unused8(); void Unused9();
        void Unused10(); void Unused11();
        [PreserveSig] int GetProcessId(out int id);
    }
    [ComImport, Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IVolume {
        void Unused1(); void Unused2();
        void SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, ref Guid by);
        void GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
    }

    /// What Windows' own settings use to choose the loudspeaker everything plays on; not documented, and the same since Windows 7.
    [ComImport, Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9")] class Choice { }
    [ComImport, Guid("F8679F50-850A-41CF-9C72-430F290290C8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IChoice {
        void Unused1(); void Unused2(); void Unused3(); void Unused4(); void Unused5(); void Unused6(); void Unused7(); void Unused8(); void Unused9(); void Unused10();
        [PreserveSig] int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role);
    }
    const string Loudspeakers = @"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";

    /// The loudspeaker Punktfunk listens at, the only one the TV hears; "" on a PC without it. It is made once and only hidden between streams.
    static string TvSpeaker() {
        using (var all = Registry.LocalMachine.OpenSubKey(Loudspeakers)) {
            foreach (string one in all == null ? new string[0] : all.GetSubKeyNames())
                using (var its = all.OpenSubKey(one + @"\Properties"))
                    if (its != null && (its.GetValue("{a45c254e-df1c-4efd-8020-67d146a850e0},2") as string) == "Punktfunk Speakers") return "{0.0.0.00000000}." + one;
        }
        return "";
    }

    /// Has everything play where the TV hears it. Punktfunk shows that loudspeaker only while it streams, and leaves it to Windows to choose it
    /// then: a game that opened its sound before Windows had, on the PC's monitor, was silent on the TV for as long as it ran (2026-12-25).
    /// One chosen here is Windows' choice whenever it is there, and the PC's own is again once it is hidden. `false` while it is not there.
    public static bool ToTv() {
        string tv = TvSpeaker();
        if (tv == "") return true;
        try {
            if (Default() == tv) return true;
            if (!Choose(tv)) return false;
            Log.Say("the sound goes to the TV");
            return Default() == tv;
        } catch (COMException) { return false; }
    }

    /// A game that plays elsewhere all the same, and only there, is told of a change of loudspeaker: most go along with one. `false` if none does.
    public static bool Fetch(List<int> programs) {
        string tv = TvSpeaker(), elsewhere = null;
        bool there = false;
        if (tv == "") return false;
        Each((speaker, id, session) => {
            int state;
            session.GetState(out state);
            if (state != 1 || !programs.Contains(id)) return;   // 1: it plays
            if (speaker == tv) there = true; else elsewhere = speaker;
        });
        if (there || elsewhere == null) return false;
        Log.Say("the game plays where the TV does not hear it");
        Choose(elsewhere);
        System.Threading.Thread.Sleep(300);
        Choose(tv);
        return true;
    }

    static string Default() {
        ISpeaker one;
        string id;
        if (((ISpeakers)new Speakers()).GetDefaultAudioEndpoint(0, 0, out one) < 0) return "";
        one.GetId(out id);
        return id;
    }
    static bool Choose(string id) {
        var choice = (IChoice)new Choice();
        bool so = true;
        for (int role = 0; role < 3; role++) so &= choice.SetDefaultEndpoint(id, role) >= 0;   // all of a program's uses: sounds, films, calls
        return so;
    }

    public static void Mute(List<int> programs, bool mute) { Set(id => programs.Contains(id) ? mute : (bool?)null); }

    /// Nothing else is heard: all that plays in this account is in the TV's stream, such as the tune Windows has for a thing on the USB that comes
    /// and goes, which counts as program 0. Windows remembers it for each program and loudspeaker, so [`All`] has to follow. Whoever listens there
    /// for the TV has a volume too, and hears nothing with it off (2026-12-24 and 25: the TV had hardly any sound from PC games).
    public static void Only(List<int> programs) {
        var listens = Process.GetProcessesByName("punktfunk-host").Select(one => one.Id).ToList();
        Set(id => !programs.Contains(id) && !listens.Contains(id));
    }

    public static void All() { Set(id => false); }

    static void Set(Func<int, bool?> silent) {
        Each((speaker, id, one) => {
            bool now;
            var nobody = Guid.Empty;
            var its = (IVolume)one;
            its.GetMute(out now);
            var wanted = silent(id);
            if (wanted != null && wanted != now) its.SetMute(wanted.Value, ref nobody);
        });
    }

    /// Every program at every loudspeaker: the loudspeaker, the program, and its volume there.
    static void Each(Action<string, int, ISession> look) {
        try {
            string at;
            IList speakers;
            int count, sessions, id;
            ((ISpeakers)new Speakers()).EnumAudioEndpoints(0, 1, out speakers);   // the ones that play, and are there
            speakers.GetCount(out count);
            for (int i = 0; i < count; i++) {
                ISpeaker speaker;
                object made;
                ISessionList list;
                var what = typeof(ISessions).GUID;
                speakers.Item(i, out speaker);
                speaker.GetId(out at);
                speaker.Activate(ref what, 23, IntPtr.Zero, out made);
                ((ISessions)made).GetSessionEnumerator(out list);
                list.GetCount(out sessions);
                for (int j = 0; j < sessions; j++) {
                    ISession one;
                    list.GetSession(j, out one);
                    if (one.GetProcessId(out id) >= 0) look(at, id, one);
                }
            }
        } catch (COMException) { }   // a loudspeaker went while it was looked at; the next look is a second away
    }
}
