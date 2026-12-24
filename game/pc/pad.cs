// The controller as a mouse, for what is on the TV and knows no controller: a licence to agree to, a shop's sign-in, a launcher.
//   left stick    the pointer     A   a click, or a drag while it is held     Y   the keyboard on the screen
//   right stick   the wheel       B   Escape, and with nothing after it the way back to LumaGame
using System;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

class Pad {
    [StructLayout(LayoutKind.Sequential)]
    struct State {
        public int Number;
        public ushort Buttons;
        public byte LeftTrigger, RightTrigger;
        public short LeftX, LeftY, RightX, RightY;
    }
    const int A = 0x1000, B = 0x2000, Y = 0x8000;
    /// With the stick all the way: screens the pointer crosses in a second, and how far the wheel turns, of which a notch is 120.
    const double Crosses = 0.6, Turns = 1800;

    readonly Timer often = new Timer { Interval = 10 };   // Windows makes 16 of it
    readonly Stopwatch clock = new Stopwatch();
    Rectangle tv;
    int looks, there, held;
    double x, y, turned;
    bool down;
    static readonly TimeSpan HandsOff = TimeSpan.FromSeconds(5);
    /// Since when B was the last that was pressed or moved; zero while it was not.
    TimeSpan back;

    public Pad() { often.Tick += delegate { Look(); }; }

    /// The pointer starts in the middle of the TV and stays on it.
    public void IsMouse(Rectangle tv) {
        this.tv = tv;
        held = -1;   // what is pressed now was meant for something else
        looks = 0;
        back = TimeSpan.Zero;
        Point(tv.X + tv.Width / 2, tv.Y + tv.Height / 2);
        clock.Restart();
        often.Start();
    }

    public void IsItself() {
        if (!often.Enabled) return;
        often.Stop();
        Click(false);
        Point(tv.Right - 1, tv.Bottom - 1);   // out of the game's way
    }

    public bool Leaves { get { return often.Enabled && back != TimeSpan.Zero && Native.Awake() - back > HandsOff; } }

    /// Moves it as a hand would: Windows hides a pointer that is only put somewhere.
    void Point(int x, int y) {
        var all = SystemInformation.VirtualScreen;
        x = Math.Max(tv.Left, Math.Min(tv.Right - 1, x)) - all.X;
        y = Math.Max(tv.Top, Math.Min(tv.Bottom - 1, y)) - all.Y;
        mouse_event(0xC001, (x * 65536 + 32768) / all.Width, (y * 65536 + 32768) / all.Height, 0, UIntPtr.Zero);
    }

    void Look() {
        // To ask for one that is not there takes Windows long: all four once in two seconds.
        if (looks++ % 128 == 0) there = 15;
        int buttons = 0;
        double right = 0, up = 0, turn = 0, passed = Math.Min(clock.Elapsed.TotalSeconds, 0.1);
        clock.Restart();
        for (int i = 0; i < 4; i++) {
            State now;
            if ((there & 1 << i) == 0) continue;
            if (!Asked(i, out now)) { there &= ~(1 << i); continue; }
            buttons |= now.Buttons;
            right += Pushed(now.LeftX);
            up += Pushed(now.LeftY);
            turn += Pushed(now.RightY);
        }
        x += right * passed * Crosses * tv.Width;
        y -= up * passed * Crosses * tv.Width;
        if (Math.Abs(x) >= 1 || Math.Abs(y) >= 1) {
            Point(Cursor.Position.X + (int)x, Cursor.Position.Y + (int)y);
            x -= (int)x;
            y -= (int)y;
        }
        turned += turn * passed * Turns;
        if (Math.Abs(turned) >= 30) {
            mouse_event(0x800, 0, 0, (int)turned, UIntPtr.Zero);
            turned -= (int)turned;
        }
        int pressed = buttons & ~held;
        held = buttons;
        if ((pressed & A) != 0) Click(true);
        if ((buttons & A) == 0) Click(false);
        if ((buttons & ~B) != 0 || right != 0 || up != 0 || turn != 0) back = TimeSpan.Zero;
        if ((pressed & B) != 0) {
            Native.Press(27);
            back = Native.Awake();
        }
        if ((pressed & Y) != 0) Keyboard();
    }

    /// Opens the keyboard on the screen, or closes it.
    public static void Keyboard() {
        if (Light.HasDesktop) { Native.Press(0x5B, 17, (byte)'O'); return; }   // the Windows key, Ctrl and O: the desktop's shortcut
        IntPtr open = Native.FindWindowW("OSKMainClass", null);
        if (open != IntPtr.Zero) Native.PostMessageW(open, 0x112, (IntPtr)0xF060, IntPtr.Zero);   // close, as its cross does
        else try { Process.Start("osk.exe"); } catch (System.ComponentModel.Win32Exception) { }   // a Windows without it
    }

    void Click(bool now) {
        if (now == down) return;
        down = now;
        mouse_event(now ? 2 : 4, 0, 0, 0, UIntPtr.Zero);
    }

    /// How far a stick is pushed, from -1 to 1: nothing near its middle, and finer the less it is.
    static double Pushed(short at) {
        double far = Math.Max(0, Math.Abs(at / 32768.0) - 0.2) / 0.8;
        return Math.Sign(at) * far * far;
    }

    static bool Asked(int number, out State now) {
        try { return XInputGetState(number, out now) == 0; } catch (DllNotFoundException) {   // a Windows for servers
            now = new State();
            return false;
        }
    }

    [DllImport("xinput1_4.dll")] static extern int XInputGetState(int number, out State state);
    [DllImport("user32.dll")] static extern void mouse_event(int what, int x, int y, int more, UIntPtr extra);
}
