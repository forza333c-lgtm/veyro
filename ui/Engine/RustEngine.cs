using System.Globalization;
using System.Runtime.InteropServices;

namespace Veyro.Engine;

/// <summary>The only place that calls veyro_engine.dll (engine/crates/veyro-engine/src/ffi.rs). Strings are UTF-16.</summary>
internal static class RustEngine
{
    /// <summary>Raised together with ABI in ffi.rs whenever a function changes.</summary>
    private const int Abi = 2;
    public const int OpenUi = -1;
    internal const char Us = '\u001f', Rs = '\u001e';
    private const string Dll = "veyro_engine.dll";
    private const DllImportSearchPath Where = DllImportSearchPath.AssemblyDirectory | DllImportSearchPath.System32;

    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_abi();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_free(IntPtr p);
    [DllImport(Dll, CharSet = CharSet.Unicode), DefaultDllImportSearchPaths(Where)] private static extern int veyro_main(string args);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_start();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_stop();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_is_active();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern IntPtr veyro_status();
    [DllImport(Dll, CharSet = CharSet.Unicode), DefaultDllImportSearchPaths(Where)] private static extern void veyro_log(int level, string text);
    [DllImport(Dll, CharSet = CharSet.Unicode), DefaultDllImportSearchPaths(Where)] private static extern void veyro_event(string text);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern IntPtr veyro_log_since(ulong seq);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_flush_dns();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_tray();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_set_tray(int on);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_autostart();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern IntPtr veyro_set_autostart(int on);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern IntPtr veyro_methods();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_set_method(int id);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_test_methods();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_original_autostart();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern IntPtr veyro_notice();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_alert(int critical, ulong nowMs);
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_conflict();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern int veyro_goodbye();
    [DllImport(Dll), DefaultDllImportSearchPaths(Where)] private static extern void veyro_set_goodbye(int v);

    public static void CheckVersion()
    {
        int v = veyro_abi();
        if (v != Abi) throw new InvalidOperationException($"Motor ve pencere farklı sürümlerden ({v} / {Abi}).");
    }

    private static string? Take(IntPtr p)
    {
        if (p == IntPtr.Zero) return null;
        try { return Marshal.PtrToStringUni(p); } finally { veyro_free(p); }
    }

    public static int Main(string[] args) => veyro_main(string.Join(Us.ToString(), args));
    public static void Start() => veyro_start();
    public static void Stop() => veyro_stop();
    public static bool IsActive => veyro_is_active() != 0;
    public static void WriteLog(LogLevel level, string text) => veyro_log((int)level, text);
    public static void Event(string text) => veyro_event(text);
    public static bool FlushDns() => veyro_flush_dns() != 0;
    public static bool Tray { get => veyro_tray() != 0; set => veyro_set_tray(value ? 1 : 0); }
    public static bool AutoStart => veyro_autostart() != 0;
    /// <summary>A Windows notification the engine wants shown (title, text), once; otherwise null.</summary>
    public static string[]? Notice() => Take(veyro_notice())?.Split(new[] { Us }, 2);
    public static bool OriginalAutoStart => veyro_original_autostart() != 0;
    /// <summary>What VEYRO is waiting for: 0 nothing, 1 the original VEYRO, 2 GoodbyeDPI.</summary>
    public static int Conflict => veyro_conflict();
    /// <summary>While GoodbyeDPI runs: 0 not asked yet (waits), 1 wait, 2 run together.</summary>
    public static int GoodbyeChoice { get => veyro_goodbye(); set => veyro_set_goodbye(value); }
    /// <summary>Null when it worked, otherwise the reason for the user.</summary>
    public static string? SetAutoStart(bool on) => Take(veyro_set_autostart(on ? 1 : 0));
    public static int Alert(bool critical, long nowMs) => veyro_alert(critical ? 1 : 0, (ulong)Math.Max(0, nowMs));

    /// <summary>Status as (key, value) pairs; "finding" may repeat.</summary>
    public static List<KeyValuePair<string, string>> Status() => Pairs(Take(veyro_status()));

    /// <summary>The connection-method page: see veyro_methods() in ffi.rs.</summary>
    public static List<KeyValuePair<string, string>> Methods() => Pairs(Take(veyro_methods()));
    /// <summary>-1 = automatic.</summary>
    public static void SetMethod(int id) => veyro_set_method(id);
    public static void TestMethods() => veyro_test_methods();

    private static List<KeyValuePair<string, string>> Pairs(string? text)
    {
        var list = new List<KeyValuePair<string, string>>();
        foreach (string r in (text ?? "").Split(new[] { Rs }, StringSplitOptions.RemoveEmptyEntries))
        {
            int i = r.IndexOf(Us);
            if (i > 0) list.Add(new(r.Substring(0, i), r.Substring(i + 1)));
        }
        return list;
    }

    public static IEnumerable<(ulong Seq, LogEntry Entry)> LogSince(ulong seq)
    {
        foreach (string r in (Take(veyro_log_since(seq)) ?? "").Split(new[] { Rs }, StringSplitOptions.RemoveEmptyEntries))
        {
            string[] f = r.Split(new[] { Us }, 4);
            if (f.Length != 4) continue;
            DateTime.TryParseExact(f[2], "HH:mm:ss", CultureInfo.InvariantCulture, DateTimeStyles.None, out DateTime t);
            yield return (ulong.Parse(f[0], CultureInfo.InvariantCulture), new LogEntry(t, (LogLevel)int.Parse(f[1], CultureInfo.InvariantCulture), f[3]));
        }
    }
}
