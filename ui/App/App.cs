using System.Windows;
using System.Windows.Threading;
using Veyro.SystemIntegration;

namespace Veyro;

/// <summary>
/// Application shell. Protection runs independently of the window: closing the window only hides it,
/// VEYRO keeps protecting in the background (invisible unless the tray icon option is on).
/// A second start (shortcut, Start menu) brings the window back; "Tamamen kapat" ends VEYRO.
/// </summary>
internal sealed class App : Application
{
    private readonly Options _opt;
    private readonly bool _background;
    private readonly EventWaitHandle _showEvent, _exitEvent;
    private readonly object _serviceGate = new();
    private ProtectionService? _service;
    private MainWindow? _window;
    private TrayIcon? _tray;
    private SplashWindow? _splash;
    private ConnectionAlerts? _alerts;
    private volatile bool _exiting;

    public bool ProtectionWanted { get; private set; } = true;
    public ProtectionService? Service => _service;
    internal TrayIcon? Tray => _tray;
    public static new App Current => (App)Application.Current;

    public App(Options opt, bool background, EventWaitHandle showEvent, EventWaitHandle exitEvent)
    {
        _opt = opt; _background = background; _showEvent = showEvent; _exitEvent = exitEvent;
        ShutdownMode = ShutdownMode.OnExplicitShutdown;
        DispatcherUnhandledException += (_, e) => { Log.Error("Arayüz hatası: " + e.Exception.GetBaseException().Message); e.Handled = true; };
        AppDomain.CurrentDomain.UnhandledException += (_, _) => { try { _service?.Stop(); } catch { } };
        SessionEnding += (_, _) => StopService("Windows oturumu kapaniyor");   // logoff / shutdown: leave the system clean
    }

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        StartService();
        new Thread(WaitForShowRequests) { IsBackground = true, Name = "VX-Show" }.Start();
        UpdateTray();
        _alerts = new ConnectionAlerts(this); // read-only status watcher (Windows notification on lasting problems)
        if (!_background)
        {
            // Opening animation while the network driver starts; the main window follows it.
            _splash = new SplashWindow();
            _splash.Show();
            _splash.FinishWhen(() => _service?.IsActive == true, () => { _splash = null; ShowMain(); });
        }
    }

    private void WaitForShowRequests()
    {
        while (!_exiting)
        {
            try
            {
                int i = WaitHandle.WaitAny(new WaitHandle[] { _showEvent, _exitEvent }, 1000);
                if (_exiting) return;
                if (i == 0) Dispatcher.BeginInvoke(new Action(ShowMain));
                else if (i == 1) Dispatcher.BeginInvoke(new Action(ExitApp));
            }
            catch { return; }
        }
    }

    public void ShowMain()
    {
        if (_exiting) return;
        if (_splash != null) return; // the splash opens the window when it finishes
        _window ??= new MainWindow();
        if (!_window.IsVisible) _window.Show();
        if (_window.WindowState == WindowState.Minimized) _window.WindowState = WindowState.Normal;
        _window.Activate();
        _window.Topmost = true; _window.Topmost = false; // bring to front even when started from the background
    }

    // ---- protection ----

    public void StartService()
    {
        ProtectionWanted = true;
        Task.Run(() =>
        {
            lock (_serviceGate)
            {
                if (_service != null || _exiting) return;
                var s = new ProtectionService(_opt);
                _service = s;
                try { s.Start(); }
                catch (Exception ex) { Log.Error("Başlatılamadı: " + ex.GetBaseException().Message); }
            }
        });
    }

    public void StopService() => StopService("bilinmeyen");

    public void StopService(string reason)
    {
        ProtectionWanted = false;
        if (_service != null) Health.HealthLog.Event($"Duraklatılıyor: {reason}");
        lock (_serviceGate)
        {
            var s = _service;
            _service = null;
            try { s?.Stop(); } catch (Exception ex) { Log.Error("Durdurma hatası: " + ex.Message); }
        }
    }

    /// <summary>
    /// Help → "Bağlantıyı yenile": exactly pause + start (the same calls as the Duraklat/Başlat button) with a
    /// Windows DNS cache flush in between. The connection method itself is not changed.
    /// </summary>
    public Task RefreshConnection() => Task.Run(() =>
    {
        Log.Info("Bağlantı yenileniyor (Yardım → Bağlantıyı yenile).");
        StopService("baglanti yenileme");
        Veyro.Native.Win32.FlushDns();
        StartService();
    });

    public void ToggleProtection()
    {
        if (ProtectionWanted) Task.Run(() => StopService("kullanici dugmesi"));
        else StartService();
    }

    // ---- tray / exit ----

    public void UpdateTray()
    {
        if (Settings.TrayIcon && _tray == null) _tray = new TrayIcon(this);
        else if (!Settings.TrayIcon && _tray != null) { _tray.Dispose(); _tray = null; }
    }

    public void ExitApp()
    {
        if (_exiting) return;
        _exiting = true;
        _window?.Hide();
        _alerts?.Dispose();
        Task.Run(() => StopService("tamamen kapat")).Wait(TimeSpan.FromSeconds(6));
        _tray?.Dispose();
        Log.Close();
        Shutdown();
    }
}
