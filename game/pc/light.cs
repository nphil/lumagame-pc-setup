// A light Windows for the account games run in (docs/lumagame/light-game-mode.md): at its sign-in the companion stands where Windows' desktop
// would, so none of the desktop starts, and whoever wants the desktop is given it. setup.ps1 says whether, in two files beside the program.
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Windows.Forms;
using Microsoft.Win32;

static class Light {
    const string Policy = @"\Software\Microsoft\Windows\CurrentVersion\Policies\System";
    static readonly string folder = Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);

    /// The owner turned all of it off: `setup.ps1 -Light off`.
    public static bool Off { get { return File.Exists(Path.Combine(folder, "light.txt")); } }

    /// Whether this account signs in to the companion instead of the desktop. Windows reads it at the sign-in, so it is read once, then.
    public static bool IsShell() { return Registry.GetValue("HKEY_CURRENT_USER" + Policy, "Shell", null) != null; }

    /// What goes into the account's own settings, as the system: the account may not write the policy itself.
    public static void Set(SecurityIdentifier its) {
        using (var key = Registry.Users.CreateSubKey(its.Value + Policy)) {
            // Not before setup.ps1 has seen that every game on the TV's list starts without a desktop.
            if (!Off && File.Exists(Path.Combine(folder, "shell.txt"))) key.SetValue("Shell", Assembly.GetExecutingAssembly().Location);
            else key.DeleteValue("Shell", false);
        }
        // Game Bar: the controller's middle button opens it over the game, and it stands ready to record.
        foreach (var setting in new[] { @"Software\Microsoft\GameBar|UseNexusForGameBarEnabled", @"Software\Microsoft\GameBar|ShowStartupPanel",
            @"Software\Microsoft\Windows\CurrentVersion\GameDVR|AppCaptureEnabled", @"System\GameConfigStore|GameDVR_Enabled" }) {
            var at = setting.Split('|');
            using (var key = Registry.Users.CreateSubKey(its.Value + @"\" + at[0]))
                if (Off) key.DeleteValue(at[1], false); else key.SetValue(at[1], 0);
        }
        Sounds(its);
    }

    /// Windows' own sounds are heard on the TV over the game: an e-paper display on the PC's USB that comes and goes every five minutes chimed
    /// over it. Without them is what Windows calls the scheme ".None": no event has a sound. Each keeps its usual one beside it, which goes back.
    static void Sounds(SecurityIdentifier its) {
        using (var schemes = Registry.Users.CreateSubKey(its.Value + @"\AppEvents\Schemes")) {
            // Turned off, only what was taken away here is given back: sounds chosen since stay.
            if (Off && schemes.GetValue("") as string != ".None") return;
            using (var apps = schemes.CreateSubKey("Apps"))
                foreach (var app in apps.GetSubKeyNames())
                    using (var events = apps.OpenSubKey(app))
                        foreach (var name in events.GetSubKeyNames())
                            using (var now = events.OpenSubKey(name + @"\.Current", true)) {
                                if (now == null) continue;
                                if (!Off) { if (now.GetValue("") as string != "") now.SetValue("", ""); continue; }
                                using (var usual = events.OpenSubKey(name + @"\.Default")) {
                                    var sound = usual == null ? null : usual.GetValue("", null, RegistryValueOptions.DoNotExpandEnvironmentNames);
                                    if (sound != null) now.SetValue("", sound, usual.GetValueKind(""));
                                }
                            }
            schemes.SetValue("", Off ? ".Default" : ".None");
        }
    }

    /// Whether Windows' desktop runs in this session.
    public static bool HasDesktop { get { return GetShellWindow() != IntPtr.Zero; } }

    /// A controller's input is none to Windows, which may then start what waits for an idle PC: defragmenting, a scan, maintenance. A screen
    /// that has to stay on keeps the PC from counting as idle. Most games ask for that themselves. It holds for the thread that asked.
    public static void KeepScreen(bool on) { SetThreadExecutionState(on ? 0x80000002 : 0x80000000); }   // for good, the screen

    /// Without a taskbar Windows leaves a small title bar on the screen for every window that is made small.
    public static void HideMinimized() {
        var metrics = new int[5];   // MINIMIZEDMETRICS: its size, width, two gaps, arrangement
        metrics[0] = 20;
        if (!SystemParametersInfoW(0x2B, 20, metrics, 0)) return;
        metrics[4] |= 8;   // ARW_HIDE
        SystemParametersInfoW(0x2C, 20, metrics, 0);
    }

    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(int what, int size, int[] data, int flags);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("kernel32.dll")] static extern uint SetThreadExecutionState(uint state);
}

/// The account's desktop, for whoever wants it: at the PC after a sign-in by hand, and on the TV when the desktop is chosen there.
class Desk : Form {
    public Desk(Rectangle screen, bool atThePc) {
        int unit = screen.Height / 54;   // pixels: the program is told each screen's real ones
        Text = "LumaGame desktop";
        AutoScaleMode = AutoScaleMode.None;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        Font = new Font("Segoe UI", unit, GraphicsUnit.Pixel);
        ClientSize = new Size(24 * unit, 8 * unit);
        StartPosition = FormStartPosition.Manual;
        Location = new Point(screen.X + (screen.Width - Width) / 2, screen.Y + (screen.Height - Height) / 2);
        Controls.Add(new Label { Text = "This account starts without Windows' desktop.", TextAlign = ContentAlignment.MiddleCenter,
            Bounds = new Rectangle(0, unit, 24 * unit, 2 * unit) });
        var open = new Button { Text = "Open the desktop", Bounds = new Rectangle(atThePc ? 2 * unit : 7 * unit, 4 * unit, 10 * unit, 5 * unit / 2) };
        open.Click += delegate {
            Process.Start(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"));
            Close();
        };
        Controls.Add(open);
        AcceptButton = open;
        if (!atThePc) return;
        var leave = new Button { Text = "Sign out", Bounds = new Rectangle(14 * unit, 4 * unit, 8 * unit, 5 * unit / 2) };
        leave.Click += delegate { Process.Start(Path.Combine(Environment.SystemDirectory, "logoff.exe")); };
        Controls.Add(leave);
    }
}
