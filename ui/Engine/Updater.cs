using System.Diagnostics;
using System.IO;
using System.Net;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Windows.Threading;
using Veyro.Engine;

namespace Veyro;

/// <summary>
/// Updates from the official GitHub releases, safely:
///  - 30 s after start and then every 12 hours it downloads two small files from the latest release: guncelleme.json
///    (version, installer name, size, SHA256) and its RSA-3072 signature. Nothing about this computer is sent.
///  - The description is used only if the signature matches the public key built into VEYRO (UpdateKey); the private key
///    exists only on the publisher's computer. A newer version number is required (no downgrade).
///  - The installer is downloaded only from this project's release page, into "Program Files\VEYRO-RS\guncelleme" (only
///    administrators can write there), checked against the signed size and SHA256, and kept locked against changes.
///  - Nothing is installed on its own: the window shows "Güncelleme hazır" and the user decides. The installer closes
///    VEYRO cleanly and offers to start it again.
/// Runs on a background thread at the lowest priority, never talks to the engine and adds no work to the packet path;
/// the Discord connection is not touched (GitHub traffic passes VEYRO unchanged like any other site).
/// </summary>
internal static class Updater
{
    private const string Repo = "https://github.com/forza333c-lgtm/veyro/releases";
    private const long MaxInstaller = 64L * 1024 * 1024;
    private static readonly TimeSpan FirstCheck = TimeSpan.FromSeconds(30), Every = TimeSpan.FromHours(12), Retry = TimeSpan.FromMinutes(30);
    private static readonly Regex FileName = new(@"^VEYRO-Kurulum-(\d+)\.(\d+)\.(\d+)\.exe$");
    private static Timer? _timer;
    private static int _busy;

    /// <summary>Verified installer ready to run (null: none).</summary>
    public static Ready? Available { get; private set; }
    public sealed record Ready(Version Version, string Path, string Sha256);
    public static event Action? Changed;

    [DataContract]
    internal sealed class Manifest
    {
        [DataMember(Name = "version")] public string? Version { get; set; }
        [DataMember(Name = "file")] public string? File { get; set; }
        [DataMember(Name = "size")] public long Size { get; set; }
        [DataMember(Name = "sha256")] public string? Sha256 { get; set; }
    }

    public static Version Current => typeof(Updater).Assembly.GetName().Version is { } v ? new Version(v.Major, v.Minor, v.Build) : new Version(0, 0, 0);

    private static string Folder => System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "guncelleme");

    public static void Start(App app)
    {
        if (_timer != null) return;
        // Only the installed copy updates itself (a build or a copy elsewhere never replaces anything).
        if (!AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\').EndsWith(@"\VEYRO-RS", StringComparison.OrdinalIgnoreCase)) return;
        _timer = new Timer(_ => Check(app), null, FirstCheck, Timeout.InfiniteTimeSpan);
    }

    private static void Check(App app)
    {
        if (Interlocked.Exchange(ref _busy, 1) == 1) return;
        TimeSpan next = Every;
        try
        {
            Thread.CurrentThread.Priority = ThreadPriority.Lowest;
            var found = Find();
            if (found != null && (Available == null || found.Version > Available.Version))
            {
                Available = found;
                Log.Info($"Güncelleme hazır: VEYRO {found.Version} indirildi ve imzası doğrulandı. Yüklemek için pencerede \"Güncelleme hazır\"a basın.");
                app.Dispatcher.BeginInvoke(new Action(() =>
                {
                    Changed?.Invoke();
                    Notices.Show(app, "VEYRO güncellemesi hazır", $"VEYRO {found.Version} indirildi ve doğrulandı. Yüklemek için VEYRO'yu açıp \"Güncelleme hazır\"a basın.");
                }));
            }
        }
        catch (Exception ex)
        {
            next = Retry;
            Health.HealthLog.Event("GUNCELLEME denetlenemedi: " + ex.GetBaseException().Message);
        }
        finally
        {
            Interlocked.Exchange(ref _busy, 0);
            _timer?.Change(next, Timeout.InfiniteTimeSpan);
        }
    }

    /// <summary>Latest signed release, downloaded and verified; null when there is nothing newer.</summary>
    private static Ready? Find()
    {
        byte[] json = Get($"{Repo}/latest/download/guncelleme.json", 16 * 1024);
        byte[] sig = Convert.FromBase64String(System.Text.Encoding.ASCII.GetString(Get($"{Repo}/latest/download/guncelleme.json.sig", 4096)).Trim());
        var m = Verify(json, sig, UpdateKey.Public) ?? throw new InvalidDataException("guncelleme.json imzası geçersiz");
        var v = Parse(m) ?? throw new InvalidDataException("guncelleme.json geçersiz");
        if (v <= Current) { Cleanup(null); return null; }

        Directory.CreateDirectory(Folder);
        string path = System.IO.Path.Combine(Folder, m.File!);
        if (!(File.Exists(path) && Hash(path) == m.Sha256))
        {
            string part = path + ".part";
            using (var res = Open($"{Repo}/download/v{v}/{m.File}"))
            using (var src = res.GetResponseStream()!)
            using (var dst = new FileStream(part, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                var buf = new byte[81920];
                long total = 0;
                for (int n; (n = src.Read(buf, 0, buf.Length)) > 0;)
                {
                    total += n;
                    if (total > m.Size) throw new InvalidDataException("kurulum dosyası beklenenden büyük");
                    dst.Write(buf, 0, n);
                }
            }
            if (new FileInfo(part).Length != m.Size || Hash(part) != m.Sha256) { File.Delete(part); throw new InvalidDataException("kurulum dosyası imzalı bilgiyle uyuşmuyor"); }
            if (File.Exists(path)) File.Delete(path);
            File.Move(part, path);
        }
        Cleanup(path);
        return new Ready(v, path, m.Sha256!);
    }

    /// <summary>Signature check of the exact downloaded bytes; returns the description only if it is valid.</summary>
    internal static Manifest? Verify(byte[] json, byte[] signature, string publicKeyXml)
    {
        using var rsa = new RSACryptoServiceProvider();
        rsa.FromXmlString(publicKeyXml);
        if (!rsa.VerifyData(json, signature, HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1)) return null;
        try
        {
            using var ms = new MemoryStream(json);
            return (Manifest?)new DataContractJsonSerializer(typeof(Manifest)).ReadObject(ms);
        }
        catch (SerializationException) { return null; }   // signed but not a description VEYRO understands
    }

    /// <summary>Version of a signed description, or null if any field is not what VEYRO expects.</summary>
    internal static Version? Parse(Manifest m)
    {
        if (m.File == null || m.Sha256 == null || m.Version == null) return null;
        var f = FileName.Match(m.File);
        if (!f.Success || $"{f.Groups[1].Value}.{f.Groups[2].Value}.{f.Groups[3].Value}" != m.Version) return null;
        if (!Regex.IsMatch(m.Sha256, "^[0-9a-f]{64}$") || m.Size <= 0 || m.Size > MaxInstaller) return null;
        return Version.TryParse(m.Version, out var v) ? v : null;
    }

    /// <summary>Runs the verified installer (after the user said yes). The file stays locked against changes until the
    /// installer has started, and is checked once more right before.</summary>
    public static bool Install(Ready r, out string? error)
    {
        error = null;
        try
        {
            using var hold = new FileStream(r.Path, FileMode.Open, FileAccess.Read, FileShare.Read);
            using (var sha = SHA256.Create())
                if (Hex(sha.ComputeHash(hold)) != r.Sha256) { error = "Güncelleme dosyası değişmiş; güvenlik için yüklenmedi."; return false; }
            Process.Start(new ProcessStartInfo(r.Path) { UseShellExecute = false, WorkingDirectory = Folder });
            Thread.Sleep(1500); // keep the lock until the installer has opened the file itself
            return true;
        }
        catch (Exception ex) { error = ex.GetBaseException().Message; return false; }
    }

    private static void Cleanup(string? keep)
    {
        try
        {
            if (!Directory.Exists(Folder)) return;
            foreach (var f in Directory.GetFiles(Folder))
                if (!string.Equals(f, keep, StringComparison.OrdinalIgnoreCase)) File.Delete(f);
        }
        catch { }
    }

    private static HttpWebResponse Open(string url)
    {
        var req = (HttpWebRequest)WebRequest.Create(url);
        req.UserAgent = "VEYRO-guncelleme";
        req.Timeout = 30_000;
        req.ReadWriteTimeout = 30_000;
        req.AllowAutoRedirect = true;
        req.MaximumAutomaticRedirections = 5;
        var res = (HttpWebResponse)req.GetResponse();
        // GitHub sends release files from its own download host; anything else is refused.
        string host = res.ResponseUri.Host;
        if (res.ResponseUri.Scheme != "https" || !(host == "github.com" || host.EndsWith(".githubusercontent.com", StringComparison.OrdinalIgnoreCase)))
        {
            res.Dispose();
            throw new InvalidDataException("beklenmeyen indirme adresi: " + host);
        }
        return res;
    }

    private static byte[] Get(string url, int max)
    {
        using var res = Open(url);
        using var s = res.GetResponseStream()!;
        using var ms = new MemoryStream();
        var buf = new byte[4096];
        for (int n; (n = s.Read(buf, 0, buf.Length)) > 0;)
        {
            ms.Write(buf, 0, n);
            if (ms.Length > max) throw new InvalidDataException("yanıt çok büyük");
        }
        return ms.ToArray();
    }

    private static string Hash(string path)
    {
        using var f = File.OpenRead(path);
        using var sha = SHA256.Create();
        return Hex(sha.ComputeHash(f));
    }

    private static string Hex(byte[] b) => BitConverter.ToString(b).Replace("-", "").ToLowerInvariant();
}
