using System.Diagnostics;
using System.Windows.Threading;
using Veyro.Core.Health;
using Forms = System.Windows.Forms;

namespace Veyro;

/// <summary>
/// Windows notification for a real, ongoing connection problem. Reads the same status the window shows
/// ("Sorun var" = red) every 5 s on the UI thread; <see cref="AlertGate"/> decides (60 s of red before a
/// notification, one per episode, 10 min cooldown). Read-only: it never restarts, repairs or reroutes anything,
/// and adds no work to the packet path. Logs only state transitions.
/// </summary>
internal sealed class ConnectionAlerts : IDisposable
{
    private const string Title = "VEYRO: Bağlantı sorunu";
    private const string Text = "Discord bağlantısında 1 dakikadır sorun algılanıyor. Ayrıntılar için VEYRO'yu açın.";

    private readonly App _app;
    private readonly AlertGate _gate = new();
    private readonly Stopwatch _clock = Stopwatch.StartNew();
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromSeconds(5) };
    private Forms.NotifyIcon? _tempIcon;
    private DispatcherTimer? _tempIconTimer;

    public ConnectionAlerts(App app)
    {
        _app = app;
        _timer.Tick += (_, _) => Check();
        _timer.Start();
    }

    /// <summary>Same rule as the window's red "Sorun var" look (yellow/warning is never critical).</summary>
    private bool IsCritical()
    {
        var st = _app.ProtectionWanted ? _app.Service?.GetStatus() : null;
        if (st == null) return false;
        if (!st.Active) return st.WinDivert == "açılamıyor" || st.WinDivert == "bekliyor";
        return st.Health == HealthLevel.Kritik;
    }

    private void Check()
    {
        long now = _clock.ElapsedMilliseconds;
        bool critical;
        try { critical = IsCritical(); } catch { return; }
        switch (_gate.Update(critical, now))
        {
            case AlertEvent.CriticalStarted:
                Health.HealthLog.Event("BILDIRIM kritik durum basladi (esik 60 sn izleniyor)");
                break;
            case AlertEvent.Notify:
                Log.Warn("Bağlantı sorunu 1 dakikadır sürüyor; Windows bildirimi gösterildi.");
                Health.HealthLog.Event("BILDIRIM kritik durum esigi asildi, kullaniciya bildirim gonderildi");
                Show();
                break;
            case AlertEvent.NotifySuppressed:
                Health.HealthLog.Event("BILDIRIM kritik durum esigi asildi, bildirim gonderilmedi (son 10 dk icinde gonderildi)");
                break;
            case AlertEvent.RecoveredAfterAlert:
                Log.Ok("Bağlantı normale döndü.");
                Health.HealthLog.Event("BILDIRIM baglanti normale dondu");
                break;
            case AlertEvent.RecoveredQuietly:
                Health.HealthLog.Event("BILDIRIM kritik durum esik dolmadan duzeldi (bildirim yok)");
                break;
        }
    }

    private void Show()
    {
        try
        {
            if (_app.Tray != null) { _app.Tray.ShowBalloon(Title, Text); return; }
            // No tray icon (default): a temporary one carries the notification and is removed again.
            DisposeTemp();
            _tempIcon = new Forms.NotifyIcon
            {
                Icon = System.Drawing.Icon.ExtractAssociatedIcon(Forms.Application.ExecutablePath),
                Text = "VEYRO", Visible = true,
            };
            _tempIcon.BalloonTipClicked += (_, _) => _app.ShowMain();
            _tempIcon.ShowBalloonTip(10_000, Title, Text, Forms.ToolTipIcon.Warning);
            _tempIconTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(20) };
            _tempIconTimer.Tick += (_, _) => DisposeTemp();
            _tempIconTimer.Start();
        }
        catch (Exception ex) { Log.Warn("Windows bildirimi gösterilemedi: " + ex.Message); }
    }

    private void DisposeTemp()
    {
        _tempIconTimer?.Stop(); _tempIconTimer = null;
        if (_tempIcon != null) { _tempIcon.Visible = false; _tempIcon.Dispose(); _tempIcon = null; }
    }

    public void Dispose()
    {
        _timer.Stop();
        DisposeTemp();
    }
}
