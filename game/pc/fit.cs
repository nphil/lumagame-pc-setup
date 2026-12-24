// Has a game draw at the TV's size, and looks whether it does. Three things have one draw smaller, which is then spread over the screen without a
// word. Windows magnifies the TV three times, so that a question of Steam's can be read from the sofa, and tells a program that knows nothing of
// that a screen of 1280x720 (Kena, Chorus and Satisfactory, 2026-12-23): it is told the truth instead. A game keeps the size it was given once, on
// another screen or before that truth: its settings get the TV's before each start. Where they are is known for the two engines most games are
// built with; for any other game they are among the files it wrote while it was open. And the picture is measured: what was spread repeats at the
// distance its own points have on the screen.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32;

/// One game's size, from before a start to after its end.
class Fit {
    /// GAME|FILE OR KEY|SIZE: where a game keeps its size, and what it was given there last. `own` is the player's own choice, which stays.
    static readonly string note = Log.At("fits.txt"), results = Log.At("sizes.json");
    /// When the picture is looked at, after the game came to the TV, until it says something certain.
    static readonly TimeSpan[] Looks = new[] { 20, 40, 60, 90, 120, 180, 300 }.Select(s => TimeSpan.FromSeconds(s)).ToArray();
    /// What a file of settings ends in, and the most it holds.
    static readonly Regex Settings = new Regex(@"\.(ini|cfg|conf|config|xml|json|txt|ya?ml|toml|settings|opt|prefs)$", RegexOptions.IgnoreCase);
    const int Most = 1 << 20;
    /// Folders in a profile that are no game's.
    static readonly Regex Others = new Regex(@"\\(Temp|Packages|Microsoft|NVIDIA[^\\]*|D3DSCache|Steam|CEF|LumaGame|punktfunk|CrashDumps|CrashReportClient|npm-cache|Google|Mozilla|Lossless Scaling)$", RegexOptions.IgnoreCase);

    /// Where Windows keeps what the page "Compatibility" of a program's properties says, and the programs beside a game that draw no game.
    const string layers = @"HKEY_CURRENT_USER\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
    static readonly Regex NoGame = new Regex("launch|setup|redist|install|unins|crash|config|update", RegexOptions.IgnoreCase);

    readonly string game, folder;
    readonly DateTime began = DateTime.UtcNow;
    Size tv;
    int looked;
    bool small;

    public Fit(string game, string folder) {
        this.game = game;
        this.folder = folder;
    }

    // ---- before a start

    /// Has Windows tell the game the screen's true size, and gives the settings it has the TV's.
    public void Prepare(Size tv) {
        this.tv = tv;
        try {
            foreach (string at in Programs(folder, 5)) {
                string has = Registry.GetValue(layers, at, null) as string ?? "~";
                // "The program handles that itself": one that does know about it is not changed by this.
                if (!has.Contains("DPI")) Registry.SetValue(layers, at, has + " HIGHDPIAWARE");
            }
            bool unreal = Directory.Exists(Path.Combine(folder, @"Engine\Binaries")), unity = File.Exists(Path.Combine(folder, "UnityPlayer.dll"));
            foreach (string at in unreal ? OfUnreal() : unity ? OfUnity() : new string[0])
                if (!Noted().Any(one => Same(one, at))) Write(at, "");
            foreach (var one in Noted().Where(one => one[0] == game).ToList()) Give(one[1], one[2]);
        } catch (Exception e) { Log.Say("the size: " + e.Message); }   // it starts all the same
    }

    static IEnumerable<string> Programs(string at, int deep) {
        string[] files = new string[0], folders = new string[0];
        try {
            files = Directory.GetFiles(at, "*.exe");
            if (deep > 0) folders = Directory.GetDirectories(at);
        } catch (IOException) {
        } catch (UnauthorizedAccessException) { }
        return files.Where(one => !NoGame.IsMatch(Path.GetFileName(one))).Concat(folders.SelectMany(one => Programs(one, deep - 1)));
    }

    /// `last` is the size it was given there before. When the game was drawn at that and it says another now, its player chose that.
    void Give(string at, string last) {
        if (last == "own") return;
        var now = SizeAt(at);
        if (now.IsEmpty || now == tv) return;
        if (last == tv.Width + "x" + tv.Height && Result() == "right") {
            Log.Say("the player's own size: " + now.Width + "x" + now.Height);
            Write(at, "own");
            return;
        }
        if (at.StartsWith("HKEY_")) SetUnity(at, tv);
        else {
            Encoding how;
            string text = Read(at, out how);
            if (!File.Exists(at + ".before-lumagame")) File.Copy(at, at + ".before-lumagame");
            File.WriteAllText(at, InSize(text, tv), how);
        }
        Log.Say("its settings said " + now.Width + "x" + now.Height + ": now the TV's size, " + at);
        Write(at, tv.Width + "x" + tv.Height);
    }

    // ---- while it is on the TV

    /// `since` is how long the game is on the TV, whose screen is at `screen`.
    public void Look(TimeSpan since, Rectangle screen) {
        if (looked >= Looks.Length || since < Looks[looked]) return;
        looked++;
        try {
            // 1026x256 points from its middle: a copy that costs a game nothing it would show.
            using (var picture = new Bitmap(Points + 2, 256, PixelFormat.Format32bppRgb)) {
                if (screen.Width < picture.Width || screen.Height < picture.Height) { looked = Looks.Length; return; }
                using (var copy = Graphics.FromImage(picture))
                    copy.CopyFromScreen(screen.X + (screen.Width - picture.Width) / 2, screen.Y + (screen.Height - picture.Height) / 2, 0, 0, picture.Size);
                picture.Save(Log.At("measured.png"), ImageFormat.Png);   // what was measured last, to look at when a result is odd
                int wide;
                double detail, steps = Steps(picture, screen.Width, out wide, out detail);
                bool right = steps < 12;
                if (right ? detail < 1 : steps < 16) return;                    // too little to see, or nothing certain
                if (right) looked = Looks.Length;                               // else it looks again: some take the TV's size after their first questions
                if (!right && small) return;
                small = !right;
                Log.Say("the picture is " + (right ? "drawn at the TV's size" : "drawn smaller and spread, " + wide + " or " + (screen.Width - wide) + " points wide")
                    + " (" + steps.ToString("0.0", System.Globalization.CultureInfo.InvariantCulture) + ")");
                Conclude(right ? "right" : "small", wide);
            }
        } catch (Exception e) {
            looked = Looks.Length;
            Log.Say("the picture was not measured: " + e.Message);
        }
    }

    const int Points = 1024;
    /// The widths games offer, besides the screen's own.
    static readonly int[] Widths = { 800, 1024, 1152, 1280, 1366, 1600, 1920, 2048, 2560, 2880, 3200 };

    /// A picture that is spread over more points has its own every so many of the screen's, and what lies between them is calculated: the bend from
    /// point to point then repeats at that distance, all down the picture. Says how far that stands out for the width it fits best: Zelda and Kena in
    /// 4K have 3 and 9, the same two from any smaller size 23 to 330, a menu of Kena's in 720p 27. `detail` is how much the points of the middling
    /// column bend, in shades of grey: with less than one of them the picture is too empty for a clean bill.
    static double Steps(Bitmap picture, int screen, out int wide, out double detail) {
        double[] bend = new double[Points], step = new double[Points];
        var bits = picture.LockBits(new Rectangle(0, 0, Points + 2, picture.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
        try {
            var line = new int[Points + 2];
            var grey = new double[Points + 2];
            for (int y = 0; y < picture.Height; y++) {
                Marshal.Copy(IntPtr.Add(bits.Scan0, y * bits.Stride), line, 0, line.Length);
                for (int x = 0; x < line.Length; x++) grey[x] = 0.3 * (line[x] >> 16 & 255) + 0.59 * (line[x] >> 8 & 255) + 0.11 * (line[x] & 255);
                for (int x = 0; x < Points; x++) {
                    step[x] += Math.Abs(grey[x + 1] - grey[x]);
                    bend[x] += Math.Abs(2 * grey[x + 1] - grey[x] - grey[x + 2]);
                }
            }
        } finally { picture.UnlockBits(bits); }
        wide = 0;
        detail = bend.OrderBy(v => v).ElementAt(Points / 2) / picture.Height;
        if (bend.Average() < 0.05 * picture.Height) return 0;   // black
        double[] bends = Repeats(bend), steps = Repeats(step);
        double most = 0;
        foreach (int one in Widths) {
            double part = (double)one / screen;
            if (part > 0.92) continue;
            int at = (int)Math.Round(Math.Min(part, 1 - part) * Points);
            // Half the screen's size bends every point alike, but the steps between the points take turns.
            var its = at >= Points / 2 - 1 ? steps : bends;
            double stands = Enumerable.Range(at - 1, 3).Where(i => i >= 0 && i < its.Length).Max(i => its[i]);
            if (stands > most) { most = stands; wide = one; }
        }
        return most;
    }

    /// How strongly each distance repeats in a row of values, against the middling one.
    static double[] Repeats(double[] row) {
        double mean = row.Average();
        double[] re = new double[Points], im = new double[Points];
        for (int x = 0; x < Points; x++) {
            // Against what lies around it, so that an edge in the picture does not count.
            var around = row.Skip(Math.Max(0, x - 15)).Take(Math.Min(x, 15) + 16).OrderBy(v => v).ToArray();
            double middle = around[around.Length / 2];
            re[x] = Math.Max(-3, Math.Min(3, (row[x] - middle) / (middle + 0.05 * mean + 1e-6))) * (0.5 - 0.5 * Math.Cos(2 * Math.PI * x / (Points - 1)));
        }
        Transform(re, im);
        var found = Enumerable.Range(0, Points / 2 + 1).Select(i => Math.Sqrt(re[i] * re[i] + im[i] * im[i])).ToArray();
        double usual = found.Skip(80).OrderBy(v => v).ElementAt((found.Length - 80) / 2);
        // Even blocks with nothing between them are how a game is meant to look (Loddlenaut); whoever spreads a picture calculates what lies between.
        return usual < 0.2 ? new double[found.Length] : found.Select(v => v / usual).ToArray();
    }

    /// The fast Fourier transform, in place; the length is a power of two.
    static void Transform(double[] re, double[] im) {
        int n = re.Length;
        for (int i = 1, j = 0; i < n; i++) {
            int bit = n >> 1;
            for (; (j & bit) != 0; bit >>= 1) j ^= bit;
            j ^= bit;
            if (i < j) { double r = re[i]; re[i] = re[j]; re[j] = r; }
        }
        for (int size = 2; size <= n; size <<= 1) {
            double step = -2 * Math.PI / size;
            for (int k = 0; k < size / 2; k++) {
                double cos = Math.Cos(step * k), sin = Math.Sin(step * k);
                for (int a = k; a < n; a += size) {
                    int b = a + size / 2;
                    double r = re[b] * cos - im[b] * sin, i = re[b] * sin + im[b] * cos;
                    re[b] = re[a] - r; im[b] = im[a] - i;
                    re[a] += r; im[a] += i;
                }
            }
        }
    }

    // ---- after its end

    /// Finds out where a game that was drawn smaller keeps its size: a file it wrote while it was open that names one. The next start gives it the TV's.
    public void Learn() {
        if (tv.IsEmpty || Result() != "small" || Noted().Any(one => one[0] == game)) return;
        try {
            var places = new[] { Environment.SpecialFolder.LocalApplicationData, Environment.SpecialFolder.ApplicationData, Environment.SpecialFolder.MyDocuments }
                .Select(Environment.GetFolderPath).ToList();
            string profile = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            places.Add(Path.Combine(profile, @"AppData\LocalLow"));
            places.Add(Path.Combine(profile, "Saved Games"));
            places.Add(folder);
            var found = places.SelectMany(place => Written(place, 7)).Where(at => { var its = SizeAt(at); return !its.IsEmpty && its != tv; })
                .OrderBy(at => Regex.IsMatch(at, "settings|config|graphic|video|option|prefs|user", RegexOptions.IgnoreCase) ? 0 : 1).FirstOrDefault();
            if (found == null) { Log.Say("where it keeps its size is not known"); return; }
            Log.Say("it keeps its size in " + found);
            Write(found, "");
        } catch (Exception e) { Log.Say("the size: " + e.Message); }
    }

    /// The files of settings in a folder that were written since the start.
    IEnumerable<string> Written(string place, int deep) {
        string[] files = new string[0], folders = new string[0];
        try {
            files = Directory.GetFiles(place);
            if (deep > 0) folders = Directory.GetDirectories(place);
        } catch (IOException) {
        } catch (UnauthorizedAccessException) { }
        foreach (string at in files) {
            if (!Settings.IsMatch(at)) continue;
            var file = new FileInfo(at);
            if (file.LastWriteTimeUtc >= began && file.Length < Most) yield return at;
        }
        foreach (string at in folders.Where(at => !Others.IsMatch(at)))
            foreach (string one in Written(at, deep - 1)) yield return one;
    }

    // ---- where a size is, and how it is written

    /// Unreal's: %LOCALAPPDATA%\PROJECT\Saved\Config\PLATFORM\GameUserSettings.ini. The project is a folder beside Engine; some games save under
    /// another name, which `Learn` finds.
    IEnumerable<string> OfUnreal() {
        string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        return Directory.GetDirectories(folder).Where(at => Directory.Exists(at + @"\Binaries\Win64")).Select(at => Path.Combine(local, Path.GetFileName(at), @"Saved\Config"))
            .Where(Directory.Exists).SelectMany(at => Directory.GetFiles(at, "GameUserSettings.ini", SearchOption.AllDirectories));
    }

    /// Unity's: the registry, under the maker's name and the game's, which NAME_Data\app.info says in two lines.
    IEnumerable<string> OfUnity() {
        foreach (string data in Directory.GetDirectories(folder, "*_Data")) {
            string info = Path.Combine(data, "app.info");
            var says = File.Exists(info) ? File.ReadAllLines(info) : new string[0];
            string key = says.Length > 1 ? @"HKEY_CURRENT_USER\Software\" + says[0] + "\\" + says[1] : null;
            if (key != null && !UnitySize(key).IsEmpty) yield return key;
        }
    }

    static string UnityValue(RegistryKey key, string begins) { return key == null ? null : key.GetValueNames().FirstOrDefault(name => name.StartsWith(begins)); }
    static RegistryKey Unity(string key, bool write) { return Registry.CurrentUser.OpenSubKey(key.Substring(key.IndexOf('\\') + 1), write); }
    static Size UnitySize(string at) {
        using (var key = Unity(at, false)) {
            string w = UnityValue(key, "Screenmanager Resolution Width_h"), h = UnityValue(key, "Screenmanager Resolution Height_h");
            return w == null || h == null ? Size.Empty : new Size(Convert.ToInt32(key.GetValue(w)), Convert.ToInt32(key.GetValue(h)));
        }
    }
    static void SetUnity(string at, Size size) {
        using (var key = Unity(at, true)) {
            key.SetValue(UnityValue(key, "Screenmanager Resolution Width_h"), size.Width, RegistryValueKind.DWord);
            key.SetValue(UnityValue(key, "Screenmanager Resolution Height_h"), size.Height, RegistryValueKind.DWord);
        }
    }

    static Size SizeAt(string at) {
        if (at.StartsWith("HKEY_")) return UnitySize(at);
        try {
            Encoding how;
            return SizeIn(Read(at, out how));
        } catch (IOException) {
        } catch (UnauthorizedAccessException) { }
        return Size.Empty;
    }

    static string Read(string at, out Encoding how) {
        using (var file = new StreamReader(at, new UTF8Encoding(false), true)) {
            string text = file.ReadToEnd();
            how = file.CurrentEncoding;
            // The reader names what it read as UTF-8 alike with and without the mark in front.
            if (how is UTF8Encoding) using (var bytes = File.OpenRead(at)) how = new UTF8Encoding(bytes.ReadByte() == 0xEF);
            return text;
        }
    }

    /// `NameWidth = 1920`, `"width": 1920`, `<screenWidth value="1920"/>`, `<Attr name="r_Width" value="1920"/>`, `iSize W=1920`, and the same for
    /// the height; or both in one, `Resolution=1920x1080`.
    static readonly Regex One = new Regex("(?<!\\w)(?<name>(?:[A-Za-z_][\\w ]*?)?(?<side>width|height|size ?x|size ?y|res ?x|res ?y|resolution ?x|resolution ?y|size w|size h))(?<between>[\"']?\\s*(?:value\\s*)?[=:>]\\s*[\"']?)(?<number>\\d{3,5})(?!\\d|\\.\\d)", RegexOptions.IgnoreCase);
    static readonly Regex Both = new Regex("(?<name>(?:resolution|screen ?size|video ?mode)[\"']?\\s*(?:value\\s*)?[=:>]\\s*[\"']?)(?<w>\\d{3,5})(?<between>\\s*[x*]\\s*)(?<h>\\d{3,5})", RegexOptions.IgnoreCase);
    static readonly string[] Wide = { "width", "sizex", "resx", "resolutionx", "sizew" }, High = { "height", "sizey", "resy", "resolutiony", "sizeh" };
    /// Sizes that are not the game's picture.
    static readonly Regex NoPicture = new Regex("min|max|texture|shadow|icon|thumb|atlas|font|map", RegexOptions.IgnoreCase);
    /// What a screen can be, from 4:3 to 32:9.
    static bool IsScreen(int w, int h) { return w >= 640 && h >= 360 && w <= 7680 && w * 9 >= h * 12 && w * 9 <= h * 33 && w % 2 == 0; }

    static string Side(Match one) { return one.Groups["side"].Value.Replace(" ", "").ToLowerInvariant(); }
    /// The name without its side, and how the side is written: both sides of one size have that in common.
    static string Stem(Match one) {
        string name = one.Groups["name"].Value;
        return name.Remove(name.Length - one.Groups["side"].Length).ToLowerInvariant() + Math.Max(Array.IndexOf(Wide, Side(one)), Array.IndexOf(High, Side(one)));
    }

    /// Every size a text of settings names, as the places of its two numbers.
    static List<Group[]> SizesIn(string text) {
        var found = new List<Group[]>();
        var open = new Dictionary<string, Match>();
        foreach (Match one in One.Matches(text)) {
            string stem = Stem(one);
            if (NoPicture.IsMatch(stem)) continue;
            Match other;
            bool wide = Array.IndexOf(Wide, Side(one)) >= 0;
            if (open.TryGetValue(stem, out other) && wide != Array.IndexOf(Wide, Side(other)) >= 0) {
                Match w = wide ? one : other, h = wide ? other : one;
                if (IsScreen(int.Parse(w.Groups["number"].Value), int.Parse(h.Groups["number"].Value))) found.Add(new Group[] { w.Groups["number"], h.Groups["number"] });
                open.Remove(stem);
            } else open[stem] = one;
        }
        foreach (Match one in Both.Matches(text))
            if (IsScreen(int.Parse(one.Groups["w"].Value), int.Parse(one.Groups["h"].Value))) found.Add(new Group[] { one.Groups["w"], one.Groups["h"] });
        return found;
    }

    /// The size a text of settings gives the game: the first it names.
    static Size SizeIn(string text) {
        var first = SizesIn(text).FirstOrDefault();
        return first == null ? Size.Empty : new Size(int.Parse(first[0].Value), int.Parse(first[1].Value));
    }

    /// The text with every place that says the same size as the first saying `size`.
    static string InSize(string text, Size size) {
        var was = SizeIn(text);
        var places = SizesIn(text).Where(one => one[0].Value == was.Width.ToString() && one[1].Value == was.Height.ToString())
            .SelectMany(one => new[] { new { At = one[0], Now = size.Width }, new { At = one[1], Now = size.Height } }).OrderByDescending(one => one.At.Index);
        foreach (var one in places) text = text.Remove(one.At.Index, one.At.Length).Insert(one.At.Index, one.Now.ToString());
        return text;
    }

    // ---- what is kept

    static List<string[]> Noted() {
        try { return File.ReadAllLines(note).Select(line => line.Split('|')).Where(line => line.Length == 3).ToList(); } catch (IOException) { return new List<string[]>(); }
    }
    bool Same(string[] one, string at) { return one[0] == game && one[1].Equals(at, StringComparison.OrdinalIgnoreCase); }
    void Write(string at, string size) {
        var lines = Noted().Where(one => !Same(one, at)).Select(one => string.Join("|", one)).ToList();
        lines.Add(game + "|" + at + "|" + size);
        File.WriteAllLines(note, lines);
    }

    static readonly Regex Entry = new Regex("^  \"(?<game>[^\"]+)\": (?<says>\\{.*\\}),?$");
    static Dictionary<string, string> Results() {
        var all = new Dictionary<string, string>();
        try { foreach (string line in File.ReadAllLines(results)) { var one = Entry.Match(line); if (one.Success) all[one.Groups["game"].Value] = one.Groups["says"].Value; } } catch (IOException) { }
        return all;
    }
    string Result() {
        string says;
        return Results().TryGetValue(game, out says) ? Regex.Match(says, "\"state\": \"(\\w+)\"").Groups[1].Value : "";
    }
    /// For the app that shows it: {"steam:1954200": {"wanted": [3840, 2160], "drawn": [1280, 720], "state": "small", "at": 1798070400000}, …}
    /// `wide` is what the picture was spread from, or the rest of the screen's width: its settings say which.
    void Conclude(string state, int wide) {
        var said = Noted().Where(one => one[0] == game).Select(one => SizeAt(one[1])).FirstOrDefault(size => size.Width == wide || size.Width == tv.Width - wide);
        var drawn = state == "right" ? tv : said;
        var all = Results();
        all[game] = string.Format("{{\"wanted\": [{0}, {1}], \"drawn\": {2}, \"state\": \"{3}\", \"at\": {4}}}", tv.Width, tv.Height,
            drawn.IsEmpty ? "null" : "[" + drawn.Width + ", " + drawn.Height + "]", state, (long)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalMilliseconds);
        File.WriteAllText(results, "{\r\n" + string.Join(",\r\n", all.Select(one => "  \"" + one.Key + "\": " + one.Value)) + "\r\n}\r\n");
    }
}
