// The names the original VEYRO window (App\) expects, answered by the Rust engine. No decision is taken here.
using System.Globalization;
using Veyro.Core.Health;
using Veyro.Engine;

namespace Veyro.Core { internal static class Marker { } }

namespace Veyro.Core.Health
{
    public enum HealthLevel { Iyi = 0, Uyari = 1, Kritik = 2 }

    /// <summary>Names match kind_name() in ffi.rs.</summary>
    public enum FaultKind
    {
        Unknown, NetworkDown, DriverOpenFailed, EngineRestarting, EngineCoolingDown, PacketPathStuck, DohUnreachable, DnsSlow,
        IspReset, NoServerAnswer, MeasurementBlind, HighResource,
    }

    public readonly record struct Finding(FaultKind Kind, HealthLevel Level, string Component, string Message);

    /// <summary>Order matches veyro_alert() in ffi.rs.</summary>
    public enum AlertEvent { None, CriticalStarted, Notify, NotifySuppressed, RecoveredQuietly, RecoveredAfterAlert }

    public sealed class AlertGate
    {
        public AlertEvent Update(bool critical, long nowMs) => (AlertEvent)RustEngine.Alert(critical, nowMs);
    }
}

namespace Veyro
{
    public enum LogLevel { Info, Ok, Warn, Error }

    public sealed record LogEntry(DateTime Time, LogLevel Level, string Text);

    /// <summary>The engine keeps the events; this copy only fetches the new ones (last 200 kept).</summary>
    internal static class Log
    {
        private static readonly object Gate = new();
        private static readonly LinkedList<LogEntry> Recent = new();
        private static ulong _seq;

        public static void Info(string m) => RustEngine.WriteLog(LogLevel.Info, m);
        public static void Ok(string m) => RustEngine.WriteLog(LogLevel.Ok, m);
        public static void Warn(string m) => RustEngine.WriteLog(LogLevel.Warn, m);
        public static void Error(string m) => RustEngine.WriteLog(LogLevel.Error, m);
        public static void Close() { }

        public static LogEntry[] Snapshot()
        {
            lock (Gate)
            {
                foreach (var (seq, e) in RustEngine.LogSince(_seq)) { _seq = seq; Recent.AddLast(e); }
                while (Recent.Count > 200) Recent.RemoveFirst();
                return Recent.ToArray();
            }
        }
    }

    internal sealed class Options { }

    internal sealed record ServiceStatus(
        bool Active, string WinDivert, string Dns, long DnsAnswers, long DohAnswers, long DohFallbacks,
        long Protected, long Answered, long Resets, long Unanswered,
        HealthLevel Health, string Strategy, string LastCheck, string LastRecovery,
        int Problems, int RecoveriesOk, int RecoveriesTried, TimeSpan Uptime,
        IReadOnlyList<Finding> Findings, string? LastError);

    internal sealed class ProtectionService
    {
        public ProtectionService(Options _) { }
        public bool IsActive => RustEngine.IsActive;
        public void Start() => RustEngine.Start();
        public void Stop() => RustEngine.Stop();
        public ServiceStatus GetStatus() => Parse(RustEngine.Status());

        internal static ServiceStatus Parse(List<KeyValuePair<string, string>> kv)
        {
            var d = new Dictionary<string, string>();
            var findings = new List<Finding>();
            foreach (var p in kv)
            {
                if (p.Key != "finding") { d[p.Key] = p.Value; continue; }
                string[] f = p.Value.Split(new[] { '|' }, 4);
                if (f.Length == 4) findings.Add(new(Enum.TryParse(f[0], out FaultKind k) ? k : FaultKind.Unknown, (HealthLevel)int.Parse(f[1], CultureInfo.InvariantCulture), f[2], f[3]));
            }
            string S(string key, string none = "") => d.TryGetValue(key, out var v) ? v : none;
            long N(string key) => long.TryParse(S(key), NumberStyles.Integer, CultureInfo.InvariantCulture, out long v) ? v : 0;
            return new ServiceStatus(N("active") != 0, S("driver", "başlatılıyor"), S("dns", "kapalı"), N("dnsAnswers"), N("dohAnswers"), N("dohFallbacks"),
                N("protected"), N("answered"), N("resets"), N("unanswered"), (HealthLevel)N("health"), S("strategy", "—"), S("lastCheck", "-"), S("lastRecovery", "yok"),
                (int)N("problems"), (int)N("recoveriesOk"), (int)N("recoveriesTried"), TimeSpan.FromMilliseconds(N("uptimeMs")), findings,
                d.TryGetValue("error", out var err) ? err : null);
        }
    }
}

namespace Veyro.Health
{
    internal static class HealthLog { public static void Event(string m) => RustEngine.Event(m); }
}

namespace Veyro.Native
{
    internal static class Win32 { public static bool FlushDns() => RustEngine.FlushDns(); }
}

namespace Veyro.SystemIntegration
{
    /// <summary>
    /// "Windows açılınca başlat". Windows Task Scheduler needs up to a second (switching off re-reads the whole task list to be
    /// sure), so the window gets its answer at once and the engine works behind it. Quick repeated clicks end in the last
    /// choice; if Windows refuses, the switch goes back and the reason is shown.
    /// </summary>
    internal static class AutoStart
    {
        private static readonly object Gate = new();
        private static bool? _wanted;      // what the user sees
        private static bool _real;         // what Windows has
        private static Task _work = Task.CompletedTask;

        public static bool IsEnabled()
        {
            lock (Gate)
            {
                if (_wanted == null) _wanted = _real = RustEngine.AutoStart;
                else if (_work.IsCompleted) _work = Task.Run(Recheck); // changed in Task Scheduler meanwhile? shown next time
                return _wanted.Value;
            }
        }

        public static bool Enable(string _, out string? error) { error = null; Want(true); return true; }
        public static bool Disable() { Want(false); return true; }

        /// <summary>Before the process ends: a choice made a moment ago must not be lost.</summary>
        public static void Finish() { Task t; lock (Gate) t = _work; try { t.Wait(TimeSpan.FromSeconds(6)); } catch { } }

        private static void Want(bool on)
        {
            lock (Gate) { _wanted = on; _work = _work.ContinueWith(_ => Apply(), TaskScheduler.Default); }
        }

        private static void Recheck()
        {
            bool now = RustEngine.AutoStart;
            lock (Gate) { if (_wanted == _real) _wanted = now; _real = now; }
            Show();
        }

        private static void Apply()
        {
            bool on;
            lock (Gate) { on = _wanted == true; if (on == _real) return; }
            string? error = RustEngine.SetAutoStart(on);
            lock (Gate)
            {
                if (error == null) _real = on;
                else if (_wanted == on) _wanted = _real;
            }
            if (error != null) { Log.Warn("Windows açılınca başlatma ayarı değiştirilemedi."); Show("Ayar değiştirilemedi", error); }
            else if (on && RustEngine.OriginalAutoStart)
                Show("Eski VEYRO sürümü de otomatik başlıyor",
                    "Eski VEYRO sürümünün de \"Windows açılınca başlat\" ayarı açık. İkisi aynı anda çalışamaz: açılışta eskisi başlarsa bu sürüm bekler. Eski sürümde bu ayarı kapatın veya onu kaldırın.");
        }

        private static void Show(string? title = null, string? text = null) => System.Windows.Application.Current?.Dispatcher.BeginInvoke(new Action(() =>
        {
            var w = System.Windows.Application.Current.Windows.OfType<MainWindow>().FirstOrDefault();
            bool on;
            lock (Gate) on = _wanted == true;
            if (w != null && w.AutoStartSwitch.IsChecked != on) w.AutoStartSwitch.IsChecked = on;
            if (title != null) ConfirmDialog.Ask(w, title, text!, "Tamam", null);
        }));
    }

    internal static class Settings
    {
        private static bool? _tray;
        public static bool TrayIcon { get => _tray ??= RustEngine.Tray; set => _tray = value; }
        public static void Save() => RustEngine.Tray = TrayIcon;
    }
}
