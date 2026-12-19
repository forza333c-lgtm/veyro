using System.Runtime.InteropServices;
using System.Windows.Threading;
using Veyro.Engine;

namespace Veyro;

/// <summary>
/// "Is there internet at all?" — the modem may lose its line while the PC stays connected to it, and the engine's own
/// check (is there a route?) then still says yes. This reads Windows' own answer instead: the same state the taskbar's
/// "İnternet yok" globe shows (Network List Manager). READ-ONLY: it sends nothing, asks the engine nothing and adds no
/// packet work; it only reads a value Windows already keeps. A Discord connection the engine saw answered in the same
/// moment overrules it (then there is internet, whatever Windows thinks), so a wrong "no internet" from Windows cannot
/// raise a false alarm while Discord works.
/// </summary>
internal static class InternetWatch
{
    /// <summary>Window shows "İnternet yok" after this long without internet (short drops stay invisible).</summary>
    public static readonly TimeSpan ShowAfter = TimeSpan.FromSeconds(15);
    /// <summary>Windows notification after this long without internet.</summary>
    public static readonly TimeSpan NotifyAfter = TimeSpan.FromSeconds(60);

    private static DispatcherTimer? _timer;
    private static INetworkListManager? _nlm;
    private static DateTime? _offSince;
    private static bool _notified;
    private static long _answered = -1;

    /// <summary>True while there has been no internet for <see cref="ShowAfter"/> or longer.</summary>
    public static bool? LastOnline { get; private set; }
    public static bool Offline => _offSince is { } t && DateTime.Now - t >= ShowAfter;

    public static void Start()
    {
        if (_timer != null) return;
        _timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(5) };
        _timer.Tick += (_, _) => { try { Check(); } catch { } };
        _timer.Start();
    }

    private static void Check()
    {
        bool? online = WindowsSaysOnline();
        if (online == null) { LastOnline = null; _offSince = null; return; }   // Windows cannot tell: say nothing
        if (DiscordAnswered()) online = true;
        bool restored = LastOnline != true && online == true;
        LastOnline = online;
        if (restored) Updater.NetworkRestored();
        var now = DateTime.Now;
        var r = Step(online.Value, now, ref _offSince, ref _notified);
        if (r == Change.WentOffline)
        {
            Log.Warn("İnternet bağlantısı yok (modem veya Wi-Fi); VEYRO kaynaklı değil.");
            Health.HealthLog.Event("INTERNET yok (Windows: internet erisimi yok), bildirim gonderildi");
            Notices.Show(App.Current, "VEYRO: İnternet yok",
                "Bilgisayarın internet bağlantısı 1 dakikadır yok (modem veya Wi-Fi). Bu VEYRO kaynaklı değil; internet gelince Discord kendiliğinden bağlanır.");
        }
        else if (r == Change.BackOnline)
        {
            Log.Ok("İnternet bağlantısı geri geldi.");
            Health.HealthLog.Event("INTERNET geri geldi");
            Notices.Show(App.Current, "VEYRO: İnternet geri geldi", "İnternet bağlantısı yeniden var. VEYRO çalışmaya devam ediyor.");
        }
    }

    internal enum Change { None, WentOffline, BackOnline }

    /// <summary>The rule, separate so it can be tested: one notification per outage of 60 s+, one when it is back.</summary>
    internal static Change Step(bool online, DateTime now, ref DateTime? offSince, ref bool notified)
    {
        if (online)
        {
            offSince = null;
            if (!notified) return Change.None;
            notified = false;
            return Change.BackOnline;
        }
        offSince ??= now;
        if (notified || now - offSince.Value < NotifyAfter) return Change.None;
        notified = true;
        return Change.WentOffline;
    }

    /// <summary>A Discord connection got an answer since the last look: the internet works.</summary>
    private static bool DiscordAnswered()
    {
        var v = RustEngine.Status().FirstOrDefault(p => p.Key == "answered").Value;
        if (!long.TryParse(v, out long a)) return false;
        bool more = _answered >= 0 && a > _answered;
        _answered = a;
        return more;
    }

    private const int Ipv4Internet = 0x40, Ipv6Internet = 0x400;

    /// <summary>Windows' own internet state; null when it cannot be read.</summary>
    private static bool? WindowsSaysOnline()
    {
        try
        {
            _nlm ??= (INetworkListManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("DCB00C01-570F-4A9B-8D69-199FDBA5723B"))!)!;
            return (_nlm.GetConnectivity() & (Ipv4Internet | Ipv6Internet)) != 0;
        }
        catch { _nlm = null; return null; }
    }

    [ComImport, Guid("DCB00000-570F-4A9B-8D69-199FDBA5723B"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    private interface INetworkListManager
    {
        [return: MarshalAs(UnmanagedType.Interface)] object GetNetworks(int flags);
        [return: MarshalAs(UnmanagedType.Interface)] object GetNetwork(Guid id);
        [return: MarshalAs(UnmanagedType.Interface)] object GetNetworkConnections();
        [return: MarshalAs(UnmanagedType.Interface)] object GetNetworkConnection(Guid id);
        bool IsConnectedToInternet { [return: MarshalAs(UnmanagedType.VariantBool)] get; }
        bool IsConnected { [return: MarshalAs(UnmanagedType.VariantBool)] get; }
        int GetConnectivity();
    }
}
