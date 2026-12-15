using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Text;
using System.Threading.Tasks;
using System.Windows;

namespace Veyro;

/// <summary>
/// Logs page: "Masaüstüne kaydet" packs everything someone needs to send when there is a problem into one zip on the
/// desktop; "Klasörü aç" opens the (hidden) data folder. Only reads files; never touches the engine or its settings.
/// The packed files hold no personal data (no user/computer name, no Wi-Fi name, no addresses): checked before release.
/// </summary>
public partial class MainWindow
{
    /// <summary>Same rule as the engine's log::data_dir: %LOCALAPPDATA%\VEYRO-RS, else the temp folder.</summary>
    private static string EngineDataDir()
    {
        string? b = Environment.GetEnvironmentVariable("LOCALAPPDATA");
        return System.IO.Path.Combine(string.IsNullOrEmpty(b) ? System.IO.Path.GetTempPath() : b!, "VEYRO-RS");
    }

    private void LogsFolder_Click(object sender, RoutedEventArgs e)
    {
        string dir = EngineDataDir();
        try
        {
            Directory.CreateDirectory(dir);
            Process.Start(new ProcessStartInfo("explorer.exe", "\"" + dir + "\"") { UseShellExecute = true });
        }
        catch (Exception ex) { LogsHint.Text = "Klasör açılamadı: " + ex.Message; }
    }

    private async void LogsSave_Click(object sender, RoutedEventArgs e)
    {
        LogsSave.IsEnabled = false;
        LogsHint.Text = "Kayıtlar hazırlanıyor…";
        var events = Log.Snapshot();
        string status = StatusTitle.Text + " — " + StatusText.Text;
        try
        {
            string zip = await Task.Run(() =>
            {
                string? check = null;
                try { check = Engine.Diagnose.Report(Engine.Diagnose.Run()); } catch { }
                return SaveLogs(events, status, check: check);
            });
            LogsHint.Text = "Masaüstüne kaydedildi: " + System.IO.Path.GetFileName(zip) + ". Sorun olduğunda bu dosyayı gönderin.";
            try { Process.Start(new ProcessStartInfo("explorer.exe", "/select,\"" + zip + "\"") { UseShellExecute = true }); } catch { }
        }
        catch (Exception ex) { LogsHint.Text = "Kaydedilemedi: " + ex.Message; }
        finally { LogsSave.IsEnabled = true; }
    }

    internal static string SaveLogs(LogEntry[] events, string status, string? desktop = null, string? dataDir = null, string? check = null)
    {
        desktop ??= Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
        dataDir ??= EngineDataDir();
        var now = DateTime.Now;
        string zip = System.IO.Path.Combine(desktop, $"VEYRO-kayitlar-{now:yyyyMMdd-HHmm}.zip");
        for (int i = 2; File.Exists(zip); i++) zip = System.IO.Path.Combine(desktop, $"VEYRO-kayitlar-{now:yyyyMMdd-HHmm}-{i}.zip");

        // Files the engine keeps. Left out: dns-cache.json (server addresses, not needed) and veyro.log (the --log trace names
        // every server a connection went to, which is browsing history).
        var files = new List<(string Full, string Name)>();
        void Add(string dir, string pattern, string prefix)
        {
            if (!Directory.Exists(dir)) return;
            foreach (var f in Directory.GetFiles(dir, pattern).OrderBy(f => f, StringComparer.OrdinalIgnoreCase))
                files.Add((f, prefix + System.IO.Path.GetFileName(f)));
        }
        Add(dataDir, "health*.log*", "");
        Add(dataDir, "selftest.txt", "");
        Add(dataDir, "strategy.json", "");
        Add(dataDir, "settings.json", "");
        Add(System.IO.Path.Combine(dataDir, "eski-kayitlar"), "*.log*", "eski-kayitlar/");

        string health = System.IO.Path.Combine(dataDir, "health.log");
        var info = new StringBuilder();
        info.AppendLine("VEYRO kayıt paketi");
        info.AppendLine($"Hazırlandı: {now:yyyy-MM-dd HH:mm:ss}");
        info.AppendLine($"VEYRO sürümü: {typeof(MainWindow).Assembly.GetName().Version}");
        info.AppendLine($"Windows: {Environment.OSVersion.Version} ({(Environment.Is64BitOperatingSystem ? "64" : "32")} bit)");
        info.AppendLine($"Durum: {status}");
        info.AppendLine($"Kayıt klasörü: {Hide(dataDir)}");
        string shell = System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "VEYRO-RS");
        if (!string.Equals(System.IO.Path.GetFullPath(shell), System.IO.Path.GetFullPath(dataDir), StringComparison.OrdinalIgnoreCase))
            info.AppendLine($"Not: Windows'un yerel uygulama klasörü farklı: {Hide(shell)}");
        if (File.Exists(health))
        {
            var fi = new FileInfo(health);
            info.AppendLine($"health.log: {fi.Length} bayt, son yazma {fi.LastWriteTime:yyyy-MM-dd HH:mm:ss}, motor şu an yazıyor: {(HeldOpen(health) ? "evet" : "HAYIR")}");
        }
        else info.AppendLine("health.log: YOK");
        info.AppendLine($"Pakete giren dosyalar: {files.Count}");
        foreach (var f in files) info.AppendLine("  " + f.Name);

        var log = new StringBuilder();
        log.AppendLine("Bu oturumun olayları (pencerede Kayıtlar sayfasında görünenler), en eskisi üstte:");
        foreach (var l in events) log.AppendLine($"{l.Time:yyyy-MM-dd HH:mm:ss} [{l.Level}] {l.Text}");

        using (var z = ZipFile.Open(zip, ZipArchiveMode.Create))
        {
            Text(z, "OKU-bilgi.txt", info.ToString());
            Text(z, "olaylar.txt", log.ToString());
            if (check != null) Text(z, "sorun-kontrolu.txt", check);
            foreach (var f in files)
            {
                try
                {
                    // The engine keeps health.log open: read it with sharing so writing never stops.
                    using var src = new FileStream(f.Full, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
                    using var dst = z.CreateEntry(f.Name, CompressionLevel.Optimal).Open();
                    src.CopyTo(dst);
                }
                catch { /* a file that vanished or is locked is skipped; the rest is still saved */ }
            }
        }
        return zip;
    }

    private static void Text(ZipArchive z, string name, string text)
    {
        using var w = new StreamWriter(z.CreateEntry(name, CompressionLevel.Optimal).Open(), new UTF8Encoding(true));
        w.Write(text.Replace("\r\n", "\n").Replace("\n", "\r\n"));
    }

    /// <summary>True when another handle (the engine) has the file open for writing.</summary>
    private static bool HeldOpen(string path)
    {
        try { using var s = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read); return false; }
        catch (IOException) { return true; }
        catch { return false; }
    }

    /// <summary>The user's folder name is personal: show the folder as %LOCALAPPDATA%\… instead.</summary>
    private static string Hide(string path)
    {
        string? local = Environment.GetEnvironmentVariable("LOCALAPPDATA");
        string prof = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        if (!string.IsNullOrEmpty(local) && path.StartsWith(local, StringComparison.OrdinalIgnoreCase)) return "%LOCALAPPDATA%" + path.Substring(local!.Length);
        if (!string.IsNullOrEmpty(prof) && path.StartsWith(prof, StringComparison.OrdinalIgnoreCase)) return "%USERPROFILE%" + path.Substring(prof.Length);
        return path.Contains("\\Users\\") ? "(kullanıcı klasörü)" : path;
    }
}
