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
///  - At start and then every 12 hours it downloads two small files from the latest release: guncelleme.json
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
    private static readonly TimeSpan Every = TimeSpan.FromHours(12);
    // \A...\z and [0-9]: no trailing newline, no non-ASCII digits can slip through
    private static readonly Regex FileName = new(@"\AVEYRO-Kurulum-([0-9]+)\.([0-9]+)\.([0-9]+)\.exe\z");
    private static DispatcherTimer? _timer;
    private static bool _networkError;
    private static int _failures;
    private static volatile bool _installing;   // a verified installer was started: no more checks until VEYRO closes
    internal enum Stage { Disabled, Checking, Current, Downloading, Ready, Error }
    internal sealed record UpdateState(Stage Phase, Version? Latest, int Percent, DateTime? CheckedAt, string Message, Ready? Package);
    private static volatile UpdateState _state = new(Stage.Disabled, null, 0, null, "Yalnızca kurulu kopyada denetlenir.", null);
    internal static UpdateState State { get => _state; private set => _state = value; }
    public static Ready? Available => State.Package;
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

    public static Version Current => typeof(Updater).Assembly.GetName().Version is { } v ? (v.Revision > 0 ? v : new Version(v.Major, v.Minor, v.Build)) : new Version(0, 0, 0);

    private static string Folder => System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "guncelleme");

    public static void Start(App app)
    {
        if (_timer != null || !AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\').EndsWith(@"\VEYRO-RS", StringComparison.OrdinalIgnoreCase)) return;
        Version? announced = null, notified = null;   // each message once per version, not after every 12-hour check
        Changed += () =>
        {
            try
            {
                var s = State;
                if (s.Phase == Stage.Downloading && announced != s.Latest)
                {
                    announced = s.Latest;
                    Log.Info($"Yeni sürüm var. VEYRO {s.Latest} indiriliyor.");
                    Notices.Show(app, "VEYRO güncellemesi var", $"Sürüm {s.Latest} indiriliyor. Yükleme için onayınız istenecek.");
                }
                if (s.Phase == Stage.Ready && notified != s.Latest)
                {
                    notified = s.Latest;
                    Log.Info($"VEYRO {s.Latest} indirildi ve doğrulandı. Kurmak için Güncelleme hazır düğmesine basın.");
                    Notices.Show(app, "VEYRO güncellemesi hazır", $"Sürüm {s.Latest} doğrulandı. Kurmak için VEYRO'yu açın.");
                }
                if (s.Phase == Stage.Error && _failures == 1) Log.Warn("Güncelleme denetlenemedi. " + s.Message);
            }
            catch { /* Windows notifications may be unavailable. The footer still works. */ }
        };
        Begin();
    }

    // All transitions are serialized on the UI dispatcher. Only the worker accesses GitHub and files.
    private static void Begin()
    {
        if (_timer != null) return;
        _timer = new DispatcherTimer();
        _timer.Tick += (_, _) => Request();
        Request();
    }

    public static void Manual() => Request();

    public static bool Installing => _installing;

    /// <summary>Set by the window while the "install?" question is open: no check may replace or delete that installer.</summary>
    public static bool Hold { get; set; }

    public static void WindowOpened()
    {
        if (State.Phase != Stage.Ready && (State.CheckedAt == null || DateTime.Now - State.CheckedAt.Value >= TimeSpan.FromMinutes(1)))
            Request();
    }

    public static void NetworkRestored()
    {
        if (State.Phase == Stage.Error && _networkError) Request();
    }

    private static void Publish(UpdateState next)
    {
        State = next;
        Changed?.Invoke();
    }

    private static void Request()
    {
        var timer = _timer;
        if (timer == null || _installing || Hold || State.Phase is Stage.Checking or Stage.Downloading) return;
        timer.Stop();
        var previous = State.CheckedAt;
        var kept = State.Package;   // a verified installer stays usable while VEYRO looks again
        Publish(new(Stage.Checking, null, 0, previous, "GitHub'da yeni sürüm aranıyor.", kept));
        Task.Run(() =>
        {
            Version? latest = null;
            Ready? ready = null;
            Exception? error = null;
            try
            {
                ready = Find((v, progress) =>
                {
                    latest = v;
                    if (progress >= 0)
                        timer.Dispatcher.BeginInvoke(new Action(() =>
                            Publish(new(Stage.Downloading, v, progress, previous, $"Yeni sürüm var. VEYRO {v} indiriliyor.", null))));
                });
            }
            catch (Exception ex) { error = ex; }

            timer.Dispatcher.BeginInvoke(new Action(() =>
            {
                // only "no connection" waits for the internet to come back; an HTTP answer (403, 404...) does not
                _networkError = error is WebException { Response: null };
                _failures = error == null ? 0 : Math.Min(_failures + 1, 3);
                timer.Interval = _failures switch
                {
                    0 => Every, 1 => TimeSpan.FromMinutes(1), 2 => TimeSpan.FromMinutes(5), _ => TimeSpan.FromMinutes(30)
                };
                timer.Start();
                var now = DateTime.Now;
                if (error != null && kept != null && File.Exists(kept.Path))
                    Publish(new(Stage.Ready, kept.Version, 100, now, "Doğrulanmış güncelleme hazır. Son kontrol tamamlanamadı: " + ErrorMessage(error), kept));
                else if (error != null)
                    Publish(new(Stage.Error, latest, 0, now, ErrorMessage(error), null));
                else if (ready == null)
                    Publish(new(Stage.Current, latest, 0, now, "Daha yeni bir sürüm yok. Sürüm bilgisi doğrulandı.", null));
                else
                    Publish(new(Stage.Ready, ready.Version, 100, now, "İmza, dosya boyutu ve SHA-256 doğrulandı. Yüklemek için tıklayın.", ready));
            }));
        });
    }

    private static string ErrorMessage(Exception ex) => ex switch
    {
        WebException web when web.Status == WebExceptionStatus.Timeout => "GitHub bağlantısı zaman aşımına uğradı.",
        WebException web when web.Response is HttpWebResponse res => $"GitHub isteği başarısız (HTTP {(int)res.StatusCode}).",
        WebException => "GitHub'a ulaşılamadı. İnternet bağlantınızı kontrol edin.",
        InvalidDataException or CryptographicException or FormatException => "Güncelleme doğrulanamadı. Güvenlik için yükleme durduruldu.",
        UnauthorizedAccessException => "Güncelleme klasörüne yazılamadı.",
        IOException => "Dosya işlemi tamamlanamadı. Boş alanı ve klasör izinlerini kontrol edin.",
        _ => "Güncelleme kontrolü tamamlanamadı."
    };

    private static Ready? Find(Action<Version, int> progress)
    {
        byte[] json = Get($"{Repo}/latest/download/guncelleme.json", 16 * 1024);
        byte[] sig = Convert.FromBase64String(System.Text.Encoding.ASCII.GetString(Get($"{Repo}/latest/download/guncelleme.json.sig", 4096)).Trim());
        var m = Verify(json, sig, UpdateKey.Public) ?? throw new InvalidDataException("guncelleme.json imzası geçersiz");
        var v = Parse(m) ?? throw new InvalidDataException("guncelleme.json geçersiz");
        progress(v, v <= Current ? -1 : 0);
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
                int last = 0;
                for (int n; (n = src.Read(buf, 0, buf.Length)) > 0;)
                {
                    total += n;
                    if (total > m.Size) throw new InvalidDataException("kurulum dosyası beklenenden büyük");
                    dst.Write(buf, 0, n);
                    int percent = (int)(100 * total / m.Size);
                    if (percent >= last + 5 && percent < 100) { last = percent; progress(v, percent); }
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
        if (!Regex.IsMatch(m.Sha256, @"\A[0-9a-f]{64}\z") || m.Size <= 0 || m.Size > MaxInstaller) return null;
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
            var setup = Process.Start(new ProcessStartInfo(r.Path) { UseShellExecute = false, WorkingDirectory = Folder });
            _installing = true;
            // Setup closes VEYRO when it installs. If it ends while VEYRO still runs (cancelled, failed), updates work again.
            if (setup != null)
            {
                setup.EnableRaisingEvents = true;
                setup.Exited += (_, _) =>
                {
                    _installing = false;
                    _timer?.Dispatcher.BeginInvoke(new Action(() => { Changed?.Invoke(); Request(); }));
                };
                if (setup.HasExited) _installing = false;
            }
            Thread.Sleep(1500); // On a worker thread. Hold a read lock while setup starts.
            return true;
        }
        catch (FileNotFoundException) { error = "İndirilen kurulum dosyası bulunamadı. Windows Güvenliği geçmişini kontrol edin."; return false; }
        catch (UnauthorizedAccessException) { error = "Windows kurulum dosyasına erişime izin vermedi."; return false; }
        catch (Exception) { error = "Kurulum başlatılamadı. Güncellemeyi yeniden denetleyin."; return false; }
    }

    private static void Cleanup(string? keep)
    {
        try
        {
            if (!Directory.Exists(Folder)) return;
            foreach (var f in Directory.GetFiles(Folder))
            {
                string name = Path.GetFileName(f);
                if (name.EndsWith(".part", StringComparison.OrdinalIgnoreCase)) name = name.Substring(0, name.Length - 5);
                if (FileName.IsMatch(name) && !string.Equals(f, keep, StringComparison.OrdinalIgnoreCase)) File.Delete(f);
            }
        }
        catch { }
    }

    // Use the same public release assets as a signed-out visitor. Check every redirect before sending it.
    private static HttpWebRequest MakeRequest(Uri target)
    {
        bool page = target.Host == "github.com" &&
            target.AbsolutePath.StartsWith(new Uri(Repo).AbsolutePath + "/", StringComparison.Ordinal);
        bool asset = target.Host == "release-assets.githubusercontent.com" || target.Host == "objects.githubusercontent.com";
        if (target.Scheme != Uri.UriSchemeHttps || !target.IsDefaultPort || target.UserInfo.Length != 0 || !(page || asset))
            throw new InvalidDataException("Beklenmeyen indirme bağlantısı.");
        var req = (HttpWebRequest)WebRequest.Create(target);
        req.Method = "GET";
        req.UseDefaultCredentials = false;
        req.Credentials = null;
        req.PreAuthenticate = false;
        req.CookieContainer = null;
        req.UserAgent = "VEYRO-guncelleme";
        req.Timeout = 30_000;
        req.ReadWriteTimeout = 30_000;
        req.AllowAutoRedirect = false;
        return req;
    }

    private static HttpWebResponse Open(string url)
    {
        var target = new Uri(url);
        for (int i = 0; i <= 5; i++)
        {
            var req = MakeRequest(target);
            var res = (HttpWebResponse)req.GetResponse();
            if ((int)res.StatusCode == 200) return res;
            using (res)
            {
                int status = (int)res.StatusCode;
                string? location = res.Headers["Location"];
                if (status is not (301 or 302 or 303 or 307 or 308) || string.IsNullOrWhiteSpace(location))
                    throw new InvalidDataException("Geçersiz indirme yanıtı.");
                target = new Uri(target, location);
            }
        }
        throw new InvalidDataException("Çok fazla yönlendirme.");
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
