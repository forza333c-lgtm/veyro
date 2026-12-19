using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using Veyro.Core.Health;
using C = System.Windows.Media.Color;
using Path = System.Windows.Shapes.Path;

namespace Veyro;

/// <summary>
/// Main window (2.4.0): the "Bilgisayarınız -> VEYRO -> Discord" bridge. Three thin lines on each side take the colour of
/// the state ring; small dots run along them while the way is open. Only looks: it reads the same status the window already
/// shows and never talks to the engine. The dots run only while the window is visible (WPF stops drawing when it is
/// minimised), at 30 frames a second.
/// Also words the state the way the design shows it ("Yol açık, bağlantı hazır", "23 bağlantı geçti, 1'i yeniden
/// denendi", "İyi" in the health colour). It runs right after the shared Refresh() of MainWindow.xaml.cs, which stays
/// byte-for-byte the original.
/// </summary>
public partial class MainWindow
{
    private static readonly string[] LeftCurves = { "M155,108 C195,66 280,66 320,108", "M155,108 L320,108", "M155,108 C195,150 280,150 320,108" };
    private static readonly string[] RightCurves = { "M436,108 C476,66 561,66 601,108", "M436,108 L601,108", "M436,108 C476,150 561,150 601,108" };
    private readonly List<Path> _lines = new();
    private readonly List<(Ellipse Dot, PathGeometry Way, bool Right, double Seconds, double Delay)> _dots = new();
    private bool _bridgeReady;
    private (bool Left, bool Right)? _running;
    private bool _calmBreath;

    private void Bridge_Loaded(object sender, RoutedEventArgs e)
    {
        if (_bridgeReady) return;
        _bridgeReady = true;
        double[] seconds = { 3.2, 2.6, 3.6 }, delays = { 0.0, 1.1, 2.0 };
        for (int side = 0; side < 2; side++)
        {
            var curves = side == 0 ? LeftCurves : RightCurves;
            for (int i = 0; i < 3; i++)
            {
                var way = PathGeometry.CreateFromGeometry(Geometry.Parse(curves[i]));
                way.Freeze();
                var line = new Path { Data = way, StrokeThickness = i == 1 ? 1.6 : 1.4, Opacity = i == 1 ? 0.95 : 0.8 };
                _lines.Add(line);
                BridgeLines.Children.Add(line);
                var dot = new Ellipse { Width = 7, Height = 7, Fill = new SolidColorBrush(C.FromRgb(0xE8, 0xEE, 0xFF)), Opacity = 0, RenderTransform = new TranslateTransform() };
                Canvas.SetLeft(dot, -3.5); Canvas.SetTop(dot, -3.5);   // centre of the dot on the line
                BridgeLines.Children.Add(dot);
                _dots.Add((dot, way, side == 1, seconds[i], delays[i] + side * 0.45));
            }
        }
        // Run right after the original Refresh (handlers registered later run later).
        _timer.Tick += (_, _) => AfterRefresh();
        IsVisibleChanged += (_, _) => AfterRefresh();
        ToggleButton.Click += (_, _) => AfterRefresh();
        PowerButton.MouseLeftButtonUp += (_, _) => AfterRefresh();
        AfterRefresh();
    }

    private void AfterRefresh()
    {
        if (DetailsPanel.IsVisible) ShowEvents(true);   // MainWindow.Pages.cs
        if (!_bridgeReady) return;
        WatchStartAndConflict();                         // MainWindow.Check.cs
        var st = App.Current.ProtectionWanted ? App.Current.Service?.GetStatus() : null;

        if (_look == Look.Warning && st?.Health == HealthLevel.Uyari && !InternetWatch.Offline && StatusTitle.Text == "Bağlantı hazır")
            StatusTitle.Text = "Bağlantı uyarısı";
        // ---- words, as in the design
        if (_look == Look.Active && st != null)
        {
            long failed = st.Resets + st.Unanswered;
            StatusTitle.Text = st.Dns != "aktif" ? "DNS bekleniyor" : st.Answered == 0 ? "Discord yanıtı bekleniyor" : "Discord yanıt verdi";
            StatusText.Text = st.Dns != "aktif" ? "Ağ sürücüsü açık. DNS henüz etkin değil."
                : st.Answered + failed == 0 ? "VEYRO çalışıyor. Discord'u açabilirsiniz."
                : $"Bu oturumda {st.Answered} bağlantı yanıtlandı, {failed} bağlantı yanıtlanmadı.";
        }
        if (st != null)
        {
            HealthValue.Text = st.Health switch { HealthLevel.Iyi => "İyi", HealthLevel.Uyari => "Uyarı", _ => "Kritik" };
            HealthValue.Foreground = HealthDot.Fill;
        }
        else HealthValue.ClearValue(TextBlock.ForegroundProperty);

        // ---- the glow "breathing" of the original window at 24 frames a second instead of 60 (same look, less work)
        if (_look == Look.Active && !_calmBreath)
        {
            _calmBreath = true;
            Glow.BeginAnimation(OpacityProperty, Smooth(new DoubleAnimation(0.35, 0.7, TimeSpan.FromSeconds(2.4))
                { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut } }, 24));
        }
        else if (_look != Look.Active) _calmBreath = false;

        // ---- line colours follow the state ring
        C a = RingA.Color, b = RingB.Color, mid = Mix(a, b);
        bool paused = _look == Look.Stopped;
        for (int i = 0; i < _lines.Count; i++)
        {
            bool right = i >= 3;
            var brush = new LinearGradientBrush(right ? mid : Fade(a, 0.55), right ? b : mid, new Point(0, 0), new Point(1, 0));
            brush.Freeze();
            _lines[i].Stroke = brush;
            _lines[i].StrokeDashArray = paused ? new DoubleCollection { 3, 4 } : null;
        }

        // ---- dots: running while the way is open; on a problem only up to VEYRO; none while paused or hidden
        bool visible = IsVisible && WindowState != WindowState.Minimized;
        bool open = _look is Look.Active or Look.Warning or Look.Starting;
        var want = (Left: visible && (open || _look == Look.Problem), Right: visible && open);
        if (_running == want) return;
        _running = want;
        foreach (var d in _dots) Run(d, d.Right ? want.Right : want.Left);
    }

    private static void Run((Ellipse Dot, PathGeometry Way, bool Right, double Seconds, double Delay) d, bool on)
    {
        var t = (TranslateTransform)d.Dot.RenderTransform;
        if (!on)
        {
            t.BeginAnimation(TranslateTransform.XProperty, null);
            t.BeginAnimation(TranslateTransform.YProperty, null);
            d.Dot.BeginAnimation(OpacityProperty, null);
            d.Dot.Opacity = 0;
            return;
        }
        var length = new Duration(TimeSpan.FromSeconds(d.Seconds));
        var begin = TimeSpan.FromSeconds(d.Delay);
        AnimationTimeline Along(PathAnimationSource src) => Smooth(new DoubleAnimationUsingPath
        {
            PathGeometry = d.Way, Source = src, Duration = length, BeginTime = begin, RepeatBehavior = RepeatBehavior.Forever,
        });
        t.BeginAnimation(TranslateTransform.XProperty, Along(PathAnimationSource.X));
        t.BeginAnimation(TranslateTransform.YProperty, Along(PathAnimationSource.Y));
        // fade in after leaving the box, fade out before reaching the circle
        var fade = new DoubleAnimationUsingKeyFrames { Duration = length, BeginTime = begin, RepeatBehavior = RepeatBehavior.Forever };
        fade.KeyFrames.Add(new LinearDoubleKeyFrame(0, KeyTime.FromPercent(0)));
        fade.KeyFrames.Add(new LinearDoubleKeyFrame(1, KeyTime.FromPercent(0.15)));
        fade.KeyFrames.Add(new LinearDoubleKeyFrame(1, KeyTime.FromPercent(0.8)));
        fade.KeyFrames.Add(new LinearDoubleKeyFrame(0, KeyTime.FromPercent(1)));
        d.Dot.BeginAnimation(OpacityProperty, Smooth(fade));
    }

    private static AnimationTimeline Smooth(AnimationTimeline a, int fps = 30)
    {
        Timeline.SetDesiredFrameRate(a, fps);
        return a;
    }

    private static C Mix(C a, C b) => C.FromArgb(255, (byte)((a.R + b.R) / 2), (byte)((a.G + b.G) / 2), (byte)((a.B + b.B) / 2));
    private static C Fade(C c, double alpha) => C.FromArgb((byte)(255 * alpha), c.R, c.G, c.B);

    /// <summary>Number with the Turkish accusative ending, as spoken: 1'i, 2'si, 3'ü, 6'sı, 10'u, 40'ı, 100'ü, 1000'i.</summary>
    internal static string Of(long n)
    {
        string end;
        long d = n % 10;
        if (n == 0) end = "ı";
        else if (d != 0) end = d switch { 1 => "i", 2 => "si", 3 => "ü", 4 => "ü", 5 => "i", 6 => "sı", 7 => "si", 8 => "i", _ => "u" };
        else if (n % 1_000_000 == 0) end = "u";        // milyon
        else if (n % 1000 == 0) end = "i";             // bin
        else if (n % 100 == 0) end = "ü";              // yüz
        else end = (n / 10 % 10) switch { 1 => "u", 2 => "si", 3 => "u", 4 => "ı", 5 => "si", 6 => "ı", 7 => "i", 8 => "i", _ => "ı" };
        return $"{n}'{end}";
    }
}
