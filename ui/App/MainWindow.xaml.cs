using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Veyro.Core.Health;
using Veyro.SystemIntegration;

namespace Veyro;

/// <summary>
/// Status window. Reads the service counters once a second, and only while visible: when hidden the
/// timer stops, so the window costs nothing while VEYRO runs in the background.
/// </summary>
public partial class MainWindow : Window
{
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromSeconds(1) };
    private readonly DoubleAnimation _spin = new(0, 360, TimeSpan.FromSeconds(1.4)) { RepeatBehavior = RepeatBehavior.Forever };
    private bool _spinning;
    private enum Look { Starting, Active, Warning, Problem, Stopped }

    public MainWindow()
    {
        InitializeComponent();
        _timer.Tick += (_, _) => Refresh();
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible) { LoadSwitches(); Refresh(); _timer.Start(); PlayEntrance(); }
            else { _timer.Stop(); StopBreathing(); _look = (Look)(-1); }
        };
        SourceInitialized += (_, _) => RoundCorners();
    }

    /// <summary>Window fades in while the content glides up a little.</summary>
    private void PlayEntrance()
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(320)) { EasingFunction = ease });
        EnterShift.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(18, 0, TimeSpan.FromMilliseconds(420)) { EasingFunction = ease });
        LogoScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.7, 1, TimeSpan.FromMilliseconds(520)) { EasingFunction = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.4 } });
        LogoScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.7, 1, TimeSpan.FromMilliseconds(520)) { EasingFunction = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.4 } });
    }

    /// <summary>Slow glow "breathing" while connected (GPU-composited, stops when hidden).</summary>
    private void StartBreathing()
        => Glow.BeginAnimation(OpacityProperty, new DoubleAnimation(0.35, 0.7, TimeSpan.FromSeconds(2.4))
            { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut } });

    private void StopBreathing() => Glow.BeginAnimation(OpacityProperty, null);

    private void LoadSwitches()
    {
        TraySwitch.IsChecked = Settings.TrayIcon;
        AutoStartSwitch.IsChecked = AutoStart.IsEnabled();
    }

    private void Refresh()
    {
        var app = App.Current;
        var st = app.Service?.GetStatus();
        if (!app.ProtectionWanted || st == null)
        {
            SetLook(app.ProtectionWanted ? Look.Starting : Look.Stopped,
                    app.ProtectionWanted ? "Hazırlanıyor…" : "Duraklatıldı",
                    app.ProtectionWanted ? "Ağ sürücüsü açılıyor" : "VEYRO şu an Discord bağlantısına yardım etmiyor. Devam etmek için Başlat'a basın.");
        }
        else if (!st.Active)
        {
            bool failing = st.WinDivert == "açılamıyor" || st.WinDivert == "bekliyor";
            SetLook(failing ? Look.Problem : Look.Starting, failing ? "Sorun var" : "Hazırlanıyor…",
                    failing ? (st.LastError ?? "Ağ sürücüsü açılamıyor; tekrar deneniyor.") : "Ağ sürücüsü açılıyor");
        }
        // RUST:begin internet (Windows says there is no internet: the modem or Wi-Fi, not VEYRO)
        else if (InternetWatch.Offline)
            SetLook(Look.Warning, "İnternet yok", "Modem veya Wi-Fi bağlantısı kopmuş; VEYRO kaynaklı değil. İnternet gelince Discord kendiliğinden bağlanır.");
        // RUST:end
        else if (st.Health == HealthLevel.Kritik)
            SetLook(Look.Problem, "Sorun var", st.Findings.FirstOrDefault().Message ?? "Ayrıntılar aşağıda");
        else if (st.Health == HealthLevel.Uyari)
            SetLook(Look.Warning, "Bağlantı hazır", st.Findings.FirstOrDefault().Message ?? "Küçük bir uyarı var");
        else
            SetLook(Look.Active, "Bağlantı hazır", "Discord'u her zamanki gibi açabilirsiniz");

        ToggleText.Text = app.ProtectionWanted ? "Duraklat" : "Başlat";
        ToggleGlyph.Text = app.ProtectionWanted ? "" : "";

        if (st == null)
        {
            ConnValue.Text = "—"; ConnHint.Text = "duraklatıldı";
            DnsValue.Text = "—"; DnsHint.Text = "";
            UptimeValue.Text = "—"; UptimeHint.Text = "";
            HealthValue.Text = "—"; HealthHint.Text = ""; HealthDot.Fill = Brush("#5E6788");
            StrategyValue.Text = DriverValue.Text = FailValue.Text = RecoveryValue.Text = "—";
        }
        else
        {
            long decided = st.Answered + st.Resets + st.Unanswered;
            if (st.Protected == 0) { ConnValue.Text = "—"; ConnHint.Text = "henüz Discord bağlantısı yok"; }
            else
            {
                ConnValue.Text = $"{st.Answered}/{decided}";
                ConnHint.Text = decided < st.Protected ? $"{st.Protected} bağlantı, {st.Protected - decided} sonuç bekliyor" : "sunucu yanıtladı";
            }
            DnsValue.Text = st.Dns == "aktif" ? "Aktif" : Cap(st.Dns);
            DnsHint.Text = st.Dns == "aktif"
                ? (st.DnsAnswers == 0 ? "henüz sorgu yok" : $"{st.DnsAnswers} yanıt · {(st.DohFallbacks > 0 && st.DohAnswers == 0 ? "yedek tablo" : "DoH")}")
                : "";
            UptimeValue.Text = st.Uptime.TotalHours >= 1 ? $"{(int)st.Uptime.TotalHours} sa {st.Uptime.Minutes} dk" : $"{st.Uptime.Minutes} dk {st.Uptime.Seconds} sn";
            UptimeHint.Text = "bu oturum";
            HealthValue.Text = st.Health switch { HealthLevel.Iyi => "İYİ", HealthLevel.Uyari => "UYARI", _ => "KRİTİK" };
            HealthDot.Fill = Brush(st.Health switch { HealthLevel.Iyi => "#34D399", HealthLevel.Uyari => "#FBBF24", _ => "#F87171" });
            HealthHint.Text = st.Findings.Count == 0 ? (st.Problems == 0 ? "sorun yok" : $"{st.Problems} sorun giderildi") : $"{st.Findings.Count} etkin uyarı";
            StrategyValue.Text = st.Strategy;
            DriverValue.Text = $"WinDivert 2.2 · {st.WinDivert}";
            FailValue.Text = decided == 0 ? "test edilmedi (bağlantı yok)" : $"RST {st.Resets} · yanıtsız {st.Unanswered} / {decided}";
            RecoveryValue.Text = st.RecoveriesTried == 0 ? "gerekmedi" : $"{st.RecoveriesOk}/{st.RecoveriesTried} başarılı · {st.LastRecovery}";
            LastCheck.Text = st.LastCheck == "-" ? "" : "son kontrol " + st.LastCheck;
        }
        var last = Log.Snapshot().LastOrDefault();
        LastEvent.Text = last == null ? "—" : $"{last.Time:HH:mm:ss}  {last.Text}";
        LastEvent.Foreground = Brush(last?.Level switch { LogLevel.Error => "#F87171", LogLevel.Warn => "#FBBF24", _ => "#C9CFE3" });
    }

    private Look _look = (Look)(-1);

    private void SetLook(Look look, string title, string text)
    {
        StatusTitle.Text = title;
        StatusText.Text = text;
        if (look == _look) return;
        _look = look;
        // Ring colours: VEYRO violet->cyan when connected (not a "security green"), amber / red / grey otherwise.
        (string a, string b, string? glyph) = look switch
        {
            Look.Active => ("#7C5CFF", "#22D3EE", null),
            Look.Warning => ("#FBBF24", "#F59E0B", ""),   // warning
            Look.Problem => ("#F87171", "#EF4444", ""),   // cross
            Look.Stopped => ("#5E6788", "#3B4466", null),   // pause
            _ => ("#7C5CFF", "#22D3EE", null),
        };
        RingA.Color = Color(a); RingB.Color = Color(b);
        GlowColor.Color = Color("#66" + a.Substring(1));
        Badge.Visibility = glyph == null ? Visibility.Collapsed : Visibility.Visible;
        if (glyph != null) { StatusGlyph.Text = glyph; BadgeFill.Background = Brush(look == Look.Stopped ? "#8A93B2" : a); }
        // Power symbol colour follows the state; dim and without glow while paused.
        bool paused = look == Look.Stopped;
        PowerA.Color = Color(paused ? "#5E6788" : look == Look.Active || look == Look.Starting ? "#A78BFA" : a);
        PowerB.Color = Color(paused ? "#3B4466" : look == Look.Active || look == Look.Starting ? "#22D3EE" : b);
        PowerGlow.Color = Color(paused ? "#000000" : a);
        PowerGlow.Opacity = paused ? 0 : 0.7;
        if (look == Look.Active) StartBreathing(); else { StopBreathing(); Glow.Opacity = look == Look.Stopped ? 0.25 : 0.55; }
        Ring.StrokeDashArray = look == Look.Starting ? new DoubleCollection { 18, 8 } : null;
        bool spin = look == Look.Starting;
        if (spin != _spinning)
        {
            _spinning = spin;
            RingRotate.BeginAnimation(System.Windows.Media.RotateTransform.AngleProperty, spin ? _spin : null);
        }
        ToggleButton.Background = look == Look.Stopped ? (Brush)FindResource("Accent") : Brush("#232C4A");
    }

    // ---- events ----

    private void Toggle_Click(object sender, RoutedEventArgs e) { App.Current.ToggleProtection(); Refresh(); }
    private void Power_Click(object sender, System.Windows.Input.MouseButtonEventArgs e) { App.Current.ToggleProtection(); Refresh(); }

    private void AutoStart_Click(object sender, RoutedEventArgs e)
    {
        bool want = AutoStartSwitch.IsChecked == true;
        string? err = null;
        bool ok = want ? AutoStart.Enable(Process.GetCurrentProcess().MainModule!.FileName, out err) : AutoStart.Disable();
        if (ok) Log.Info(want ? "Windows açılınca otomatik başlatma açıldı." : "Otomatik başlatma kapatıldı.");
        else ConfirmDialog.Ask(this, "Ayar değiştirilemedi", err ?? "Windows açılınca başlatma ayarı değiştirilemedi.", "Tamam", null);
        AutoStartSwitch.IsChecked = AutoStart.IsEnabled();
    }

    private void Tray_Click(object sender, RoutedEventArgs e)
    {
        Settings.TrayIcon = TraySwitch.IsChecked == true;
        Settings.Save();
        App.Current.UpdateTray();
    }

    // ---- logs panel ----

    private sealed record LogRow(string Time, string Text, Brush Dot);

    private void Logs_Click(object sender, RoutedEventArgs e)
    {
        var rows = Log.Snapshot().Reverse().Select(l => new LogRow(l.Time.ToString("HH:mm:ss"), l.Text, Brush(l.Level switch
        {
            LogLevel.Error => "#F87171", LogLevel.Warn => "#FBBF24", LogLevel.Ok => "#22D3EE", _ => "#5E6788",
        }))).ToList();
        LogsList.ItemsSource = rows;
        LogsHint.Text = rows.Count == 0 ? "Bu oturumda henüz olay yok." : "Bu oturumun olayları (en yenisi üstte). Kayıtlarda VEYRO'nun durumu ve Discord sunucu adları bulunur; diğer sitelerin adları kaydedilmez.";
        LogsScroll.ScrollToTop();
        SlideIn(LogsPanel, LogsShift);
    }

    private void LogsBack_Click(object sender, RoutedEventArgs e) => SlideOut(LogsPanel, LogsShift);

    private void Exit_Click(object sender, RoutedEventArgs e)
    {
        if (ConfirmDialog.Ask(this, "VEYRO tamamen kapatılsın mı?", "Discord bağlantısına artık yardım etmez. Yeniden açmak için masaüstündeki VEYRO simgesine tıklayın.",
                              "Tamamen kapat", "Vazgeç", destructive: true))
            App.Current.ExitApp();
    }

    private void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    private void Close_Click(object sender, RoutedEventArgs e) => Hide();

    protected override void OnClosing(System.ComponentModel.CancelEventArgs e)
    {
        // Alt+F4 / taskbar close: hide only, protection keeps running.
        e.Cancel = true;
        Hide();
    }

    // ---- helpers ----

    private static string Cap(string s) => s.Length == 0 ? s : char.ToUpper(s[0]) + s.Substring(1);
    private static Color Color(string hex) => (Color)ColorConverter.ConvertFromString(hex);
    private static SolidColorBrush Brush(string hex) => new(Color(hex));

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int value, int size);

    private void RoundCorners()
    {
        try
        {
            IntPtr h = new WindowInteropHelper(this).Handle;
            int round = 2; DwmSetWindowAttribute(h, 33, ref round, sizeof(int));   // Windows 11 rounded corners
            int dark = 1; DwmSetWindowAttribute(h, 20, ref dark, sizeof(int));     // dark frame
        }
        catch { }
    }
}
