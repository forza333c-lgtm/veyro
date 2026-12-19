using System.Diagnostics;
using System.IO;
using System.Management;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;

namespace Veyro.Engine;

internal enum CheckLevel { Ok, Info, Warn, Problem }

internal sealed record CheckItem(CheckLevel Level, string Title, string Text);

/// <summary>
/// "Sorun kontrolü": VEYRO looks at itself on this computer and says what it finds, so nobody has to be asked for screenshots.
/// Read-only and local: nothing is sent anywhere, nothing is changed. Shows file names only, never a folder of the user.
///  - did Windows start VEYRO at this logon (Task Scheduler's own record), and if not, why;
///  - are VEYRO's files all there and unchanged (dosyalar.txt, written by build.ps1);
///  - did the antivirus (Defender) catch a VEYRO or WinDivert file in the last 30 days;
///  - is a similar program running (GoodbyeDPI and others);
///  - the network driver and the internet.
/// </summary>
internal static class Diagnose
{
    /// <summary>Written by the engine (startup.rs) when Windows started VEYRO and it could not start; deleted once shown.</summary>
    public const string StartProblemFile = "acilis-sorunu.txt";
    private const string NotedFile = "acilis-bildirildi.txt";

    [DllImport("kernel32.dll")] private static extern ulong GetTickCount64();

    private static DateTime BootTime => DateTime.Now - TimeSpan.FromMilliseconds(GetTickCount64());

    /// <summary>Same rule as the engine's log::data_dir: %LOCALAPPDATA%\VEYRO-RS, else the temp folder.</summary>
    private static string DataDir
    {
        get
        {
            string? b = Environment.GetEnvironmentVariable("LOCALAPPDATA");
            return Path.Combine(string.IsNullOrEmpty(b) ? Path.GetTempPath() : b!, "VEYRO-RS");
        }
    }

    public static void RecordLoadFailure()
    {
        try
        {
            Directory.CreateDirectory(DataDir);
            File.WriteAllText(Path.Combine(DataDir, StartProblemFile),
                $"{DateTime.Now:yyyy-MM-dd HH:mm:ss}\nMotor dosyası yüklenemedi veya sürümü uyumsuz.");
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }

    public static List<CheckItem> Run()
    {
        var all = new List<CheckItem>();
        void Add(Func<CheckItem> f, string title)
        {
            try { all.Add(f()); } catch { all.Add(new(CheckLevel.Info, title, "Kontrol tamamlanamadı.")); }
        }
        Add(EngineItem, "VEYRO");
        Add(AutoStartItem, "Windows açılınca başlatma");
        Add(FilesItem, "VEYRO dosyaları");
        Add(() =>
        {
            var s = Updater.State;
            var level = s.Phase switch
            {
                Updater.Stage.Error => CheckLevel.Warn,
                Updater.Stage.Current or Updater.Stage.Ready => CheckLevel.Ok,
                _ => CheckLevel.Info
            };
            string latest = s.Latest == null ? "" : $" · GitHub {s.Latest}";
            string time = s.CheckedAt is DateTime at ? $" · Son kontrol {at:dd.MM HH:mm:ss}" : "";
            return new CheckItem(level, "Güncelleme", $"Kurulu sürüm {Updater.Current}{latest}{time}. {s.Message}");
        }, "Güncelleme");
        Add(AntivirusItem, "Antivirüs");
        Add(OthersItem, "Benzer programlar");
        Add(() => InternetWatch.LastOnline switch
        {
            true => new(CheckLevel.Ok, "İnternet", "Son kontrolde bağlantı görüldü."),
            false when InternetWatch.Offline => new(CheckLevel.Warn, "İnternet", "Windows internet erişimi bildirmiyor."),
            _ => new(CheckLevel.Info, "İnternet", "Bağlantı henüz doğrulanmadı.")
        }, "İnternet");
        return all;
    }

    public static string Report(IEnumerable<CheckItem> items)
    {
        var s = new StringBuilder();
        s.AppendLine($"Sorun kontrolü, {DateTime.Now:yyyy-MM-dd HH:mm:ss}");
        foreach (var i in items)
            s.AppendLine($"[{i.Level switch { CheckLevel.Ok => "TAMAM", CheckLevel.Info => "BİLGİ", CheckLevel.Warn => "UYARI", _ => "SORUN" }}] {i.Title}: {i.Text}");
        return s.ToString();
    }

    // ---- the engine and the driver ----

    private static CheckItem EngineItem()
    {
        const string T = "VEYRO";
        var app = App.Current;
        int conflict = RustEngine.Conflict;
        if (conflict == 2) return new(CheckLevel.Warn, T, "Bekliyor: GoodbyeDPI açık. GoodbyeDPI kapanınca kendiliğinden başlar.");
        if (conflict == 1) return new(CheckLevel.Warn, T, "Bekliyor: eski VEYRO sürümü açık. Onu kapatınca kendiliğinden başlar.");
        if (!app.ProtectionWanted) return new(CheckLevel.Info, T, "Duraklatıldı.");
        var st = app.Service?.GetStatus();
        if (st == null) return new(CheckLevel.Info, T, "Başlıyor.");
        if (st.Active) return DriverState(st.Dns, st.Answered, (int)st.Health);
        return new(CheckLevel.Problem, T, "Ağ sürücüsü açılamıyor: " + (st.LastError ?? st.WinDivert));
    }

    internal static CheckItem DriverState(string dns, long answered, int health)
    {
        if (health != 0) return new(health == 2 ? CheckLevel.Problem : CheckLevel.Warn, "VEYRO", "Motor bir sorun bildirdi. Ayrıntılar bölümüne bakın.");
        if (dns != "aktif") return new(CheckLevel.Warn, "VEYRO", "Ağ sürücüsü açık. DNS henüz etkin değil.");
        return new(answered > 0 ? CheckLevel.Ok : CheckLevel.Info, "VEYRO", answered > 0
            ? "Bu oturumda Discord sunucusundan yanıt alındı. Sesli oda bağlantısı ayrıca doğrulanmadı."
            : "Sürücü ve DNS etkin. Henüz Discord sunucusundan yanıt görülmedi.");
    }

    // ---- start with Windows ----

    private sealed record TaskRun(DateTime LastRun, int LastResult);

    /// <summary>This account's autostart task as Task Scheduler sees it (null: none or unreadable).</summary>
    private static TaskRun? AutoStartTask()
    {
        string sid = WindowsIdentity.GetCurrent().User?.Value ?? "";
        dynamic service = Activator.CreateInstance(Type.GetTypeFromProgID("Schedule.Service", true)!)!;
        service.Connect();
        dynamic folder = service.GetFolder("\\");
        foreach (string name in new[] { "VEYRO-RS-" + sid, "VEYRO-RS" })
        {
            try
            {
                dynamic t = folder.GetTask(name);
                return new TaskRun((DateTime)t.LastRunTime, (int)t.LastTaskResult);
            }
            catch (COMException) { }
        }
        return null;
    }

    /// <summary>The reason the engine saved for this run of the task. Kept until VEYRO starts with Windows again (the engine deletes it then).</summary>
    private static string? StartProblem(DateTime run)
    {
        string f = Path.Combine(DataDir, StartProblemFile);
        if (!File.Exists(f) || File.GetLastWriteTime(f) < run.AddSeconds(-2)) return null;
        var lines = File.ReadAllLines(f);
        return lines.Length >= 2 ? $"{lines[1]} ({lines[0]})" : null;
    }

    /// <summary>
    /// Did VEYRO really start in this run of the task (its own log says so)? The task's result alone cannot tell: when a running
    /// VEYRO is ended from outside (Task Manager), Windows records the same code 1 as for a failed start.
    /// </summary>
    internal static bool StartedAt(string dir, DateTime run)
    {
        if (!Directory.Exists(dir)) return false;
        foreach (string f in Directory.GetFiles(dir, "health*.log").Where(f => File.GetLastWriteTime(f) >= run.AddSeconds(-2)))
        {
            using var r = new StreamReader(new FileStream(f, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete));
            while (r.ReadLine() is { } line)
                if (line.Length > 24 && line.IndexOf(" VEYRO basladi", StringComparison.Ordinal) == 23 &&
                    DateTime.TryParseExact(line.Substring(0, 23), "yyyy-MM-dd HH:mm:ss.fff", System.Globalization.CultureInfo.InvariantCulture,
                                           System.Globalization.DateTimeStyles.None, out var at) &&
                    at >= run.AddSeconds(-2) && at <= run.AddSeconds(60)) return true;
        }
        return false;
    }

    private static string TaskResult(int r) => unchecked((uint)r) switch
    {
        0x80070002 => "VEYRO.exe bulunamadı. Antivirüs karantinaya almış olabilir; VEYRO'yu yeniden kurun.",
        0x800710E0 => "Windows görevi başlatmayı reddetti.",
        0x00041303 => "Görev henüz hiç çalışmadı.",
        1 => "VEYRO açılırken durdu.",
        _ => $"Windows kodu 0x{r:X8}.",
    };

    private static CheckItem AutoStartItem()
    {
        const string T = "Windows açılınca başlatma";
        if (!RustEngine.AutoStart) return new(CheckLevel.Info, T, "Kapalı. Açmak için ana ekrandaki \"Windows açılınca başlat\" anahtarını kullanın.");
        var t = AutoStartTask();
        if (t == null) return new(CheckLevel.Info, T, "Açık; Windows'un görev kaydı okunamadı.");
        string? problem = StartProblem(t.LastRun);
        bool thisBoot = t.LastRun >= BootTime.AddMinutes(-1);
        string when = t.LastRun.Date == DateTime.Today ? t.LastRun.ToString("HH:mm") : t.LastRun.ToString("dd.MM HH:mm");
        if (t.LastResult == 0x41303) return new(CheckLevel.Info, T, "Görev henüz çalışmadı. İlk oturum açılışı bekleniyor.");
        if (thisBoot && t.LastResult == 0) return new(CheckLevel.Info, T, $"Görev {when} saatinde hatasız sonlandı. VEYRO'nun hâlâ çalıştığı bu kayıttan anlaşılamaz.");
        if (thisBoot && t.LastResult == 0x41301) return new(CheckLevel.Ok, T, $"Windows görevi bu açılışta çalıştı ({when}). Bağlantı durumunu VEYRO satırından kontrol edin.");
        if (thisBoot && problem == null && StartedAt(DataDir, t.LastRun))
            return new(CheckLevel.Info, T, $"Windows VEYRO'yu {when} saatinde başlattı, çalıştı; sonra dışarıdan kapatıldı (örneğin Görev Yöneticisi). Otomatik başlatma çalışıyor. Kapatmak için VEYRO'daki \"Tamamen kapat\"ı kullanın.");
        if (thisBoot) return new(CheckLevel.Problem, T, $"Bu açılışta başlayamadı ({when}): " + (problem ?? TaskResult(t.LastResult)) + " Bu satır, bilgisayar yeniden başlatılınca yenilenir.");
        if (problem != null) return new(CheckLevel.Warn, T, "Son denemede başlayamadı: " + problem);
        return new(CheckLevel.Warn, T, "Bu açılışta çalışmadı. Bilgisayar uykudan veya hazırda bekletmeden açıldıysa bu normaldir: Windows VEYRO'yu oturum açılırken başlatır.");
    }

    /// <summary>
    /// Once, when the window opens: did VEYRO fail to start with Windows? Null when there is nothing to say. Each problem is
    /// told only once (the run it belongs to is remembered).
    /// </summary>
    public static string? StartNote()
    {
        if (!RustEngine.AutoStart) return null;
        var t = AutoStartTask();
        if (t == null || t.LastResult == 0x41303) return null;
        bool ran = t.LastRun >= BootTime.AddMinutes(-1);
        if (!ran || t.LastResult == 0 || t.LastResult == 0x41301) return null;
        if ((DateTime.Now - t.LastRun).TotalSeconds < 90) return null;
        string? problem = StartProblem(t.LastRun);
        if (problem == null && StartedAt(DataDir, t.LastRun)) return null;   // it did start; ended later from outside
        string noted = Path.Combine(DataDir, NotedFile), run = t.LastRun.ToString("yyyy-MM-dd HH:mm:ss");
        if (File.Exists(noted) && File.ReadAllText(noted).Trim() == run) return null;
        Directory.CreateDirectory(DataDir);
        File.WriteAllText(noted, run);
        return "Windows ile başlatma görevi hata bildirdi. " + (problem ?? TaskResult(t.LastResult));
    }

    // ---- files ----

    private static CheckItem FilesItem()
    {
        const string T = "VEYRO dosyaları";
        string dir = AppDomain.CurrentDomain.BaseDirectory, list = Path.Combine(dir, "dosyalar.txt");
        if (!File.Exists(list)) return new(CheckLevel.Info, T, "Denetlenemedi: dosya listesi yok (kurulu bir sürüm değil).");
        return VerifyFiles(dir, File.ReadAllLines(list));
    }

    internal static CheckItem VerifyFiles(string dir, string[] lines)
    {
        const string T = "VEYRO dosyaları";
        var required = new HashSet<string>(new[] { "VEYRO.exe", "VEYRO.exe.config", "veyro_engine.dll", "WinDivert.dll", "WinDivert64.sys" }, StringComparer.OrdinalIgnoreCase);
        var invalid = new CheckItem(CheckLevel.Warn, T, "Dosya listesi eksik veya geçersiz. Bütünlük doğrulanamadı.");
        if (lines.Length != required.Count) return invalid;
        var missing = new List<string>();
        var changed = new List<string>();
        int n = 0;
        foreach (string line in lines)
        {
            var p = line.Split(new[] { ' ' }, 2, StringSplitOptions.RemoveEmptyEntries);
            if (p.Length != 2 || p[0].Length != 64 || !p[0].All(Uri.IsHexDigit)) return invalid;
            string name = p[1].Trim().TrimStart('*');
            if (!required.Remove(name)) return invalid;
            n++;
            string f = Path.Combine(dir, name);
            if (!File.Exists(f)) missing.Add(name);
            else if (!string.Equals(Sha256(f), p[0], StringComparison.OrdinalIgnoreCase)) changed.Add(name);
        }
        if (missing.Count > 0)
            return new(CheckLevel.Problem, T, $"Eksik: {string.Join(", ", missing)}. Antivirüs karantinaya almış olabilir; VEYRO'yu yeniden kurun.");
        if (changed.Count > 0)
            return new(CheckLevel.Problem, T, $"Değişmiş: {string.Join(", ", changed)}. Dosya bozulmuş ya da değiştirilmiş; VEYRO'yu resmî sayfasından yeniden kurun.");
        return new(CheckLevel.Ok, T, $"{n} dosya yerel SHA-256 listesiyle eşleşiyor.");
    }

    private static string Sha256(string path)
    {
        using var s = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        using var h = SHA256.Create();
        return BitConverter.ToString(h.ComputeHash(s)).Replace("-", "");
    }

    // ---- antivirus ----

    private static CheckItem AntivirusItem()
    {
        const string T = "Antivirüs";
        string products = "";
        try
        {
            using var av = new ManagementObjectSearcher(@"root\SecurityCenter2", "SELECT displayName FROM AntiVirusProduct");
            var names = av.Get().Cast<ManagementObject>().Select(o => o["displayName"] as string).Where(x => !string.IsNullOrEmpty(x)).Distinct().ToList();
            if (names.Count > 0) products = " Kurulu: " + string.Join(", ", names) + ".";
        }
        catch { }

        var hits = new List<(DateTime Time, string Text, bool Installed)>();
        try
        {
            var scope = new ManagementScope(@"root\Microsoft\Windows\Defender");
            var threat = new Dictionary<long, string>();
            using (var q = new ManagementObjectSearcher(scope, new ObjectQuery("SELECT ThreatID, ThreatName FROM MSFT_MpThreat")))
                foreach (ManagementObject o in q.Get()) threat[Convert.ToInt64(o["ThreatID"])] = o["ThreatName"] as string ?? "";
            using var d = new ManagementObjectSearcher(scope, new ObjectQuery("SELECT ThreatID, InitialDetectionTime, Resources FROM MSFT_MpThreatDetection"));
            foreach (ManagementObject o in d.Get())
            {
                var resources = (o["Resources"] as string[]) ?? Array.Empty<string>();
                var ours = resources.Select(FileName).Where(IsOurs).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
                if (ours.Count == 0 || o["InitialDetectionTime"] is not string at) continue;
                DateTime when = ManagementDateTimeConverter.ToDateTime(at);
                if (when < DateTime.Now.AddDays(-30)) continue;
                threat.TryGetValue(Convert.ToInt64(o["ThreatID"]), out string? name);
                bool installed = resources.Any(r => InstalledResource(r, AppDomain.CurrentDomain.BaseDirectory));
                hits.Add((when, $"{when:dd.MM HH:mm} {string.Join(", ", ours)} ({name ?? "adı bilinmiyor"})", installed));
            }
        }
        catch { return new(CheckLevel.Info, T, "Windows Defender'ın kayıtları okunamadı; başka bir antivirüs kullanılıyor olabilir." + products); }

        if (hits.Count == 0) return new(CheckLevel.Info, T, "Okunabilen son 30 günlük Defender geçmişinde eşleşen kayıt yok." + products);
        var recent = hits.OrderByDescending(x => x.Installed).ThenByDescending(x => x.Time).Take(3);
        return new(hits.Any(x => x.Installed) ? CheckLevel.Warn : CheckLevel.Info, T,
            "Defender geçmişi (30 gün). " + string.Join(" · ", recent.Select(x => (x.Installed ? "Kurulum yolunda " : "Kurulumla eşleştirilemedi ") + x.Text)) +
            ". Güncel durum için Windows Güvenliği → Koruma geçmişi bölümüne bakın." + products);
    }

    internal static bool InstalledResource(string resource, string dir)
    {
        string name = FileName(resource);
        return IsOurs(name) && resource.Split('|')[0].Equals("file:_" + Path.Combine(dir, name), StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>A file VEYRO installs, or its installer (other downloads that merely mention WinDivert are not VEYRO's).</summary>
    private static bool IsOurs(string name) =>
        new[] { "VEYRO.exe", "veyro_engine.dll", "WinDivert.dll", "WinDivert64.sys" }.Contains(name, StringComparer.OrdinalIgnoreCase)
        || System.Text.RegularExpressions.Regex.IsMatch(name, @"\AVEYRO-Kurulum-[0-9]+\.[0-9]+\.[0-9]+\.exe\z", System.Text.RegularExpressions.RegexOptions.IgnoreCase);

    /// <summary>"file:_C:\...\VEYRO.exe" → "VEYRO.exe": the folder (and the user's name in it) is never shown.</summary>
    private static string FileName(string resource)
    {
        string r = resource;
        int cut = r.IndexOf('|');
        if (cut >= 0) r = r.Substring(0, cut);
        int slash = Math.Max(r.LastIndexOf('\\'), r.LastIndexOf('/'));
        return slash >= 0 ? r.Substring(slash + 1) : "";
    }

    // ---- similar programs ----

    private static readonly (string Process, string Name)[] Similar =
    {
        ("goodbyedpi", "GoodbyeDPI"), ("winws", "zapret"), ("ciadpi", "ByeDPI"), ("byedpi", "ByeDPI"), ("spoofdpi", "SpoofDPI"),
        ("UniversalPacketTool", "Universal Packet Tool"), ("UPT", "Universal Packet Tool"), ("VANTIX", "VANTIX"),
    };

    private static CheckItem OthersItem()
    {
        const string T = "Benzer programlar";
        var open = Similar.Where(s => { var p = Process.GetProcessesByName(s.Process); foreach (var x in p) x.Dispose(); return p.Length > 0; })
                          .Select(s => s.Name).Distinct().ToList();
        string choice = RustEngine.GoodbyeChoice switch { 2 => "birlikte çalışır", 1 => "VEYRO bekler", _ => "VEYRO bekler ve sorar" };
        if (open.Count == 0) return new(CheckLevel.Ok, T, $"Açık değil. GoodbyeDPI açılırsa: {choice}.");
        string rest = string.Join(", ", open.Where(n => n != "GoodbyeDPI"));
        string text = (open.Contains("GoodbyeDPI") ? $"GoodbyeDPI açık ({choice}). " : "") +
                      (rest.Length > 0 ? $"{rest} açık. Aynı anda çalışırsa Discord bağlantısı bozulabilir; kapatmanız önerilir." : "");
        return new(CheckLevel.Warn, T, text.Trim());
    }
}
