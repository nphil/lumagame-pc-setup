// Frame generation on the graphics cards Nvidia leaves out. MFG Unlocker (github.com/dashdogy/MFG-Unlocker, MIT) is a library that has to lie beside
// a game's program under the name of one of Windows' own, which the program then loads instead. setup.ps1 puts it into the folder `frames` here
// when the owner wants it. A game that is played alone, brings Nvidia's frame generation and has no guard against cheats gets it at its end; from
// the next Play on its own settings offer the choice. Without that folder every game loses it again when it is started next.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;

/// The library beside one program.
class Frames {
    static readonly string library = Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), @"frames\MFGUnlocker.dll");
    /// Nvidia's own part, for a game that knows how to use it and does not bring it.
    static readonly string streamline = Path.Combine(Path.GetDirectoryName(library), "streamline");
    /// PROGRAM|NAME for each game that has it, and no name for one it does not work with.
    static readonly string note = Log.At("frames.txt");
    /// The names it may have, in its makers' order.
    static readonly string[] Names = { "version.dll", "winmm.dll", "dinput8.dll", "dxgi.dll", "d3d12.dll", "winhttp.dll", "dsound.dll", "wininet.dll" };

    readonly string program;
    string name;

    Frames(string program, string name) {
        this.program = program;
        this.name = name;
    }

    static List<string[]> Noted() {
        try { return File.ReadAllLines(note).Select(line => line.Split('|')).Where(line => line.Length == 2).ToList(); } catch (IOException) { return new List<string[]>(); }
    }
    /// `null` for a program that never had it.
    public static Frames Of(string program) {
        var line = Noted().Find(one => one[0].Equals(program, StringComparison.OrdinalIgnoreCase));
        return line == null ? null : new Frames(line[0], line[1]);
    }

    string At { get { return Path.Combine(Path.GetDirectoryName(program), name); } }
    public bool IsThere { get { return name != "" && File.Exists(At); } }
    static bool IsLongshot(string program) { return Path.GetFileName(program).Equals("longshot-game.exe", StringComparison.OrdinalIgnoreCase); }
    /// Whether it is one of the libraries a program loaded.
    public bool IsIn(List<string> loaded) { return loaded.Exists(one => one.Equals(At, StringComparison.OrdinalIgnoreCase)); }

    /// Before a start: what the owner no longer wants goes from the games in this folder.
    public static void TakeBack(string folder) {
        if (File.Exists(library)) return;
        foreach (var line in Noted().FindAll(one => one[0].StartsWith(folder, StringComparison.OrdinalIgnoreCase))) {
            var one = new Frames(line[0], line[1]);
            if (one.Remove()) one.Write(null);
        }
    }

    /// Before a start of Longshot, from the folder of its version. Its frame generation goes through Nvidia's files once they lie beside the build of
    /// the game. They are Nvidia's to give, so Longshot leaves them out, and its updates make a new folder without them. The library goes there
    /// with them: which name Longshot loads is known. A start that does not want frame generation gets neither and is as its makers give it: with
    /// both there and the choice off, its end leaves 29 faults of the card in Windows' log, and none with either alone (driver 621.47).
    public static void Complete(string folder, bool wanted) {
        string builds = Path.Combine(folder, "builds");
        if (!File.Exists(library) || !Directory.Exists(streamline) || !Directory.Exists(builds)) return;
        foreach (var program in Directory.GetDirectories(builds).Select(at => Path.Combine(at, "longshot-game.exe")).Where(File.Exists)) {
            try {
                var one = Of(program);
                if (!wanted) {
                    if (one != null) one.Remove();
                    continue;
                }
                foreach (var file in Directory.GetFiles(streamline)) {
                    string its = Path.Combine(Path.GetDirectoryName(program), Path.GetFileName(file));
                    if (!IsCopy(its, file)) File.Copy(file, its, true);
                }
                one = one ?? new Frames(program, "winmm.dll");
                if (one.name == "" || IsCopy(one.At, library)) continue;
                one.Put();
                one.Write(one.name);
                Log.Say("frame generation: " + one.At);
            } catch (IOException e) { Log.Say("frame generation: " + e.Message);   // the game is open
            } catch (UnauthorizedAccessException e) { Log.Say("frame generation: " + e.Message); }
        }
    }

    static bool IsCopy(string at, string file) { return File.Exists(at) && new FileInfo(at).Length == new FileInfo(file).Length; }

    /// After the end of a game whose window was `program`'s and that `brings` frame generation: puts it there, or under its next name when the
    /// program did not load it. `loaded` is `null` when nobody saw what the program loaded: then it stays as it is.
    public static void Give(string program, bool brings, bool? loaded) {
        try {
            var one = Of(program);
            if (!File.Exists(library) || IsLongshot(program) || one == null && !brings || one != null && (one.name == "" || loaded == null)) return;
            if (loaded == true && IsCopy(one.At, library)) return;
            if (one == null || loaded == false && one.IsThere) {
                one = one ?? new Frames(program, "");
                if (!one.Remove()) return;     // still in use: the next end sees to it, and there are never two of it
                var names = LoadedWith(program).ToList();
                // Those the program itself names are loaded as it starts, before anything it brings.
                var order = Names.OrderBy(name => names.Contains(name) ? 0 : 1).ToList();
                order = order.Skip(order.IndexOf(one.name) + 1).ToList();
                one.name = order.Find(name => !File.Exists(Path.Combine(Path.GetDirectoryName(program), name))) ?? "";
            }
            if (one.name != "") one.Put();
            one.Write(one.name);
            Log.Say(one.name != "" ? "frame generation: " + one.At : "frame generation: no way in");
        } catch (Exception e) { Log.Say("frame generation: " + e.Message); }
    }

    /// The game did not come up with it.
    public void GiveUp() {
        Log.Say("the game does not come up with " + At);
        Remove();
        Write("");
    }

    /// Longshot loses Nvidia's files too: it does not bring them.
    bool Remove() {
        try {
            if (IsThere) File.Delete(At);
            if (IsLongshot(program)) foreach (var file in Directory.GetFiles(Path.GetDirectoryName(program), "sl.*.dll")) File.Delete(file);
            return true;
        } catch (IOException) { return false; } catch (UnauthorizedAccessException) { return false; }
    }

    /// Its own menu would come up at the first start, over the game, and at a key ever after: that is off (F24, which no keyboard has). Some games
    /// offer the choice only to newer cards, so it tells them of one. Without the third it makes frames for a game that has frame generation
    /// switched off.
    void Put() {
        File.Copy(library, At, true);
        string settings = Path.Combine(Path.GetDirectoryName(program), "MFG-Unlocker");
        Directory.CreateDirectory(settings);
        settings = Path.Combine(settings, "RTX40MFG-UI.ini");
        if (!File.Exists(settings)) File.WriteAllText(settings, "[Overlay]\r\nFirstLaunchMenuShown=1\r\nToggleKey=135\r\n[Compatibility]\r\nGpuNameOverride=1\r\n[SceneFeed]\r\nEnabled=0\r\n[Diagnostics]\r\nLogging=0\r\n");
    }

    void Write(string name) {
        var lines = Noted().Where(one => one[0] != program).Select(one => string.Join("|", one)).ToList();
        if (name != null) lines.Add(program + "|" + name);
        File.WriteAllLines(note, lines);
    }

    /// Whether Nvidia's frame generation is among a game's files, by way of Streamline: through NGX alone the library cannot have it start.
    public static bool Brings(string folder, int deep) {
        try {
            if (File.Exists(Path.Combine(folder, "sl.dlss_g.dll"))) return true;
            return deep > 0 && Directory.GetDirectories(folder).Any(at => Brings(at, deep - 1));
        } catch (IOException) {
        } catch (UnauthorizedAccessException) { }
        return false;
    }

    /// The libraries Windows loads with a 64-bit program, as the program's file names them.
    static IEnumerable<string> LoadedWith(string program) {
        var names = new List<string>();
        using (var file = new BinaryReader(new FileStream(program, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))) {
            Func<long, uint> at = where => { file.BaseStream.Position = where; return file.ReadUInt32(); };
            long head = at(0x3C);
            uint parts = at(head + 4) >> 16, sections = (uint)head + 24 + (at(head + 20) & 0xFFFF);
            if ((at(head + 24) & 0xFFFF) != 0x20B) return names;
            Func<uint, long> inFile = address => {
                for (uint i = 0, one = sections; i < parts; i++, one += 40) {
                    uint starts = at(one + 12);
                    if (address >= starts && address < starts + at(one + 16)) return address - starts + at(one + 20);
                }
                throw new InvalidDataException("not a program Windows starts");
            };
            uint table = at(head + 144);
            if (table == 0) return names;
            for (long one = inFile(table); at(one + 12) != 0; one += 20) {
                file.BaseStream.Position = inFile(at(one + 12));
                var name = new StringBuilder();
                for (byte letter; (letter = file.ReadByte()) != 0; ) name.Append((char)letter);
                names.Add(name.ToString().ToLowerInvariant());
            }
        }
        return names;
    }
}
