using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;
using C = System.Windows.Media.Color;

namespace Veyro;

/// <summary>
/// Main window: the "last 30 minutes" chart and the details page. Only draws what ConnectionHistory read from the engine's
/// counters; it never talks to the engine itself.
/// Smoothness: the chart is drawn against the clock (it glides left continuously instead of jumping once a minute), new
/// values and a new scale ease in over a fraction of a second, and the mouse shows the value of each minute. Redraws once a
/// second, ~30 times a second only while something is easing, and not at all while the chart is hidden or minimised.
/// </summary>
public partial class MainWindow
{
    private DispatcherTimer? _chartTimer;
    private bool _chartIntro = true;
    private readonly Dictionary<DateTime, double> _shown = new();   // eased value per minute
    private double _shownMax;
    private Point? _mouse;

    private static readonly TimeSpan Idle = TimeSpan.FromSeconds(1), Frame = TimeSpan.FromMilliseconds(33);
    private static readonly Brush ChartGrid = Frozen(new SolidColorBrush(C.FromRgb(0x20, 0x29, 0x4A)));
    private static readonly Brush ChartText = Frozen(new SolidColorBrush(C.FromRgb(0x7F, 0x89, 0xA8)));
    private static readonly Brush Amber = Frozen(new SolidColorBrush(C.FromRgb(0xFB, 0xBF, 0x24)));
    private static readonly Brush TipFill = Frozen(new SolidColorBrush(C.FromRgb(0x0E, 0x14, 0x26)));
    private static readonly Brush TipLine = Frozen(new SolidColorBrush(C.FromRgb(0x2A, 0x35, 0x60)));

    private static T Frozen<T>(T f) where T : Freezable { f.Freeze(); return f; }

    private void Chart_VisibleChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_chartTimer == null)
        {
            _chartTimer = new DispatcherTimer(DispatcherPriority.Render) { Interval = Idle };
            _chartTimer.Tick += (_, _) => { if (WindowState != WindowState.Minimized) DrawChart(false); };
            Chart.Background = Brushes.Transparent; // the whole area answers the mouse
            Chart.MouseMove += (_, a) => { _mouse = a.GetPosition(Chart); DrawChart(false); };
            Chart.MouseLeave += (_, _) => { _mouse = null; DrawChart(false); };
        }
        if (Chart.IsVisible) { _chartIntro = true; DrawChart(true); _chartTimer.Start(); }
        else _chartTimer.Stop();
    }

    private void Chart_SizeChanged(object sender, SizeChangedEventArgs e) => DrawChart(false);

    /// <summary>Latest events: show only whole rows (22 px each), never a row cut in half at the bottom.</summary>
    private void DetailsEvents_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        double room = ((Grid)DetailsEvents.Parent).RowDefinitions[3].ActualHeight;   // the "*" row the list sits in
        double fit = Math.Max(0, Math.Floor(room / 22) * 22);
        if (Math.Abs(DetailsEvents.MaxHeight - fit) > 0.5) DetailsEvents.MaxHeight = fit;
    }

    private void DrawChart(bool animate)
    {
        double w = Chart.ActualWidth, h = Chart.ActualHeight;
        if (w < 50 || h < 40) return;
        var now = DateTime.Now;
        var data = ConnectionHistory.Last(now);
        int n = data.Length;
        int total = data.Sum(d => d.Ok + d.Retried), retried = data.Sum(d => d.Retried);
        bool on = App.Current.ProtectionWanted;
        ChartSummary.Text = total == 0 ? "" : retried == 0 ? $"{total} bağlantı, hepsi ilk denemede" : $"{total} bağlantı, {Of(total - retried)} ilk denemede";

        // ---- easing: values and scale move a quarter of the way each frame
        var minute0 = new DateTime(now.Year, now.Month, now.Day, now.Hour, now.Minute, 0, now.Kind);
        var keys = Enumerable.Range(0, n).Select(i => minute0.AddMinutes(i - (n - 1))).ToArray();
        bool moving = false;
        double Ease(double from, double to)
        {
            double v = from + (to - from) * 0.25;
            if (Math.Abs(to - v) < 0.02) return to;
            moving = true;
            return v;
        }
        var vals = new double[n];
        for (int i = 0; i < n; i++)
        {
            double target = data[i].Ok + data[i].Retried;
            vals[i] = _shown[keys[i]] = _shown.TryGetValue(keys[i], out var s) ? Ease(s, target) : target;
        }
        foreach (var old in _shown.Keys.Where(k => k < keys[0]).ToList()) _shown.Remove(old);
        int maxTarget = Math.Max(4, data.Max(d => d.Ok + d.Retried));
        maxTarget = (maxTarget + 3) / 4 * 4;                                 // round grid: 4, 8, 12 …
        _shownMax = _shownMax <= 0 ? maxTarget : Ease(_shownMax, maxTarget);
        if (_chartTimer != null) _chartTimer.Interval = moving ? Frame : Idle;

        // ---- geometry against the clock: a finished minute sits at its middle, the current one at "now"
        const double left = 24, right = 24, top = 12, axis = 24;
        double baseY = h - axis, plotH = baseY - top, plotW = w - left - right, span = (n - 1) * 60.0;
        double X(DateTime t) => w - right - (now - t).TotalSeconds / span * plotW;
        var pts = new Point[n + 1];
        for (int i = 0; i < n; i++)
        {
            var t = i == n - 1 ? now : keys[i].AddSeconds(30);
            pts[i + 1] = new Point(X(t), baseY - vals[i] * plotH / _shownMax);
        }
        pts[0] = new Point(left - 8, pts[1].Y);                             // the curve enters from the left edge

        Chart.Children.Clear();
        for (int g = 0; g <= 2; g++)
        {
            double y = Math.Round(baseY - g * plotH / 2) + 0.5;
            Chart.Children.Add(new Line { X1 = left, X2 = w - right, Y1 = y, Y2 = y, Stroke = ChartGrid, StrokeThickness = 1,
                                          StrokeDashArray = g == 0 ? null : new DoubleCollection { 2, 6 } });
        }

        // time marks glide with the chart: every full ten minutes, plus "şimdi"
        var mark = new DateTime(now.Year, now.Month, now.Day, now.Hour, now.Minute / 10 * 10, 0, now.Kind);
        for (; X(mark) > left + 14; mark = mark.AddMinutes(-10))
            if (X(mark) < w - right - 54) AddLabel(mark.ToString("HH:mm"), X(mark), h - 18, 0.5);
        AddLabel("şimdi", w - right, h - 18, 1);

        if (total == 0 && vals.All(v => v == 0))
        {
            var empty = new TextBlock
            {
                Text = on ? "Discord'u açtığınızda kurulan bağlantılar burada dakika dakika görünür." : "VEYRO duraklatıldı.",
                FontSize = 12.5, Foreground = ChartText, TextAlignment = TextAlignment.Center, Width = w,
            };
            Canvas.SetTop(empty, Math.Round(top + plotH / 2 - 10));
            Chart.Children.Add(empty);
            Chart.Children.Add(Dot(new Point(w - right, baseY), 3.5, on ? C.FromRgb(0x4F, 0x8C, 0xFF) : C.FromRgb(0x5E, 0x67, 0x88), null));
            return;
        }

        Geometry line = Smooth(pts);
        var area = new PathGeometry();
        var fig = new PathFigure { StartPoint = new Point(pts[0].X, baseY), IsClosed = true };
        fig.Segments.Add(new LineSegment(pts[0], false));
        foreach (var f in ((PathGeometry)line).Figures) foreach (var s in f.Segments) fig.Segments.Add(s.Clone());
        fig.Segments.Add(new LineSegment(new Point(pts[n].X, baseY), false));
        area.Figures.Add(fig);

        var color = on ? C.FromRgb(0x4F, 0x7B, 0xFF) : C.FromRgb(0x5E, 0x67, 0x88);
        var fill = new LinearGradientBrush(new GradientStopCollection
        {
            new(C.FromArgb(0x6A, color.R, color.G, color.B), 0), new(C.FromArgb(0x14, color.R, color.G, color.B), 0.7),
            new(C.FromArgb(0, color.R, color.G, color.B), 1),
        }, 90);
        var stroke = on
            ? new LinearGradientBrush(new GradientStopCollection { new(C.FromRgb(0x8B, 0x6C, 0xFF), 0), new(C.FromRgb(0x4F, 0x8C, 0xFF), 0.55), new(C.FromRgb(0x2B, 0xD0, 0xF0), 1) }, 0)
            : (Brush)new SolidColorBrush(color);
        var plot = new Canvas { Width = w, Height = h };
        // soft fade at the left edge, where minutes leave the chart
        plot.OpacityMask = new LinearGradientBrush(new GradientStopCollection
            { new(Colors.Transparent, 0), new(Colors.Black, (left + 22) / w), new(Colors.Black, 1) }, 0);
        plot.Children.Add(new System.Windows.Shapes.Path { Data = area, Fill = fill });
        plot.Children.Add(new System.Windows.Shapes.Path { Data = line, Stroke = stroke, StrokeThickness = 2.6, StrokeLineJoin = PenLineJoin.Round,
                                     StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round });
        for (int i = 0; i < n; i++)
        {
            if (data[i].Retried == 0) continue;
            plot.Children.Add(Dot(pts[i + 1], 9, C.FromArgb(0x2E, 0xFB, 0xBF, 0x24), null));
            plot.Children.Add(Dot(pts[i + 1], 4.5, C.FromRgb(0xFB, 0xBF, 0x24), C.FromRgb(0x13, 0x1A, 0x2F)));
        }
        plot.Children.Add(Dot(pts[n], 4.5, on ? Colors.White : C.FromRgb(0x8A, 0x93, 0xB2), null));
        Chart.Children.Add(plot);

        int hover = -1;
        if (_mouse is Point m && m.X >= left - 4 && m.X <= w - right + 4)
            hover = Enumerable.Range(0, n).OrderBy(i => Math.Abs(pts[i + 1].X - m.X)).First();
        if (hover >= 0) Tip(pts[hover + 1], hover == n - 1 ? "şimdi" : keys[hover].ToString("HH:mm"), data[hover], top, baseY, w);
        else if (retried > 0)
        {
            int last = Array.FindLastIndex(data, d => d.Retried > 0);
            AddLabel("yeniden denendi", Math.Min(pts[last + 1].X + 12, w - right - 92), Math.Max(pts[last + 1].Y - 24, 0), 0, Amber);
        }

        if (animate && _chartIntro)
        {
            // The line draws itself from left to right once when the window opens.
            _chartIntro = false;
            var clip = new RectangleGeometry(new Rect(0, 0, 0, h));
            plot.Clip = clip;
            clip.BeginAnimation(RectangleGeometry.RectProperty, new RectAnimation(new Rect(0, 0, 0, h), new Rect(0, 0, w, h), TimeSpan.FromMilliseconds(700))
                { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
        }
    }

    /// <summary>Mouse over the chart: a guide line, the minute's point and a small card with its numbers.</summary>
    private void Tip(Point p, string when, (int Ok, int Retried) d, double top, double baseY, double w)
    {
        double x = Math.Round(p.X) + 0.5;
        Chart.Children.Add(new Line { X1 = x, X2 = x, Y1 = top, Y2 = baseY, Stroke = TipLine, StrokeThickness = 1, StrokeDashArray = new DoubleCollection { 3, 3 } });
        Chart.Children.Add(Dot(p, 5, Colors.White, C.FromRgb(0x4F, 0x8C, 0xFF)));
        int all = d.Ok + d.Retried;
        var text = new TextBlock { FontSize = 12, Foreground = Brushes.White };
        text.Inlines.Add(new System.Windows.Documents.Run(when) { Foreground = ChartText });
        text.Inlines.Add(new System.Windows.Documents.Run(all == 0 ? "   bağlantı yok" : $"   {all} bağlantı"));
        if (d.Retried > 0) text.Inlines.Add(new System.Windows.Documents.Run($" · {d.Retried} yeniden denendi") { Foreground = Amber });
        var card = new Border { Child = text, Background = TipFill, BorderBrush = TipLine, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(8), Padding = new Thickness(10, 5, 10, 6) };
        card.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        double cx = Math.Max(4, Math.Min(p.X - card.DesiredSize.Width / 2, w - card.DesiredSize.Width - 4));
        double cy = p.Y - card.DesiredSize.Height - 12;
        if (cy < 0) cy = p.Y + 12;
        Canvas.SetLeft(card, Math.Round(cx));
        Canvas.SetTop(card, Math.Round(cy));
        Chart.Children.Add(card);
    }

    private void AddLabel(string text, double x, double y, double align, Brush? brush = null)
    {
        var t = new TextBlock { Text = text, FontSize = 11.5, Foreground = brush ?? ChartText };
        t.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        Canvas.SetLeft(t, Math.Round(x - t.DesiredSize.Width * align));
        Canvas.SetTop(t, Math.Round(y));
        Chart.Children.Add(t);
    }

    private static Ellipse Dot(Point p, double r, C fill, C? ring)
    {
        var e = new Ellipse { Width = 2 * r, Height = 2 * r, Fill = new SolidColorBrush(fill) };
        if (ring is C c) { e.Stroke = new SolidColorBrush(c); e.StrokeThickness = 2; }
        Canvas.SetLeft(e, p.X - r);
        Canvas.SetTop(e, p.Y - r);
        return e;
    }

    /// <summary>
    /// Soft line through every point that never swings above or below its neighbours (monotone cubic, Fritsch-Carlson):
    /// a quiet minute stays on the floor instead of dipping below zero. Works with uneven spacing.
    /// </summary>
    private static Geometry Smooth(Point[] p)
    {
        int n = p.Length;
        var d = new double[n - 1];
        for (int i = 0; i < n - 1; i++) d[i] = (p[i + 1].Y - p[i].Y) / Math.Max(1e-6, p[i + 1].X - p[i].X);
        var m = new double[n];
        m[0] = d[0]; m[n - 1] = d[n - 2];
        for (int i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : (d[i - 1] + d[i]) / 2;
        for (int i = 0; i < n - 1; i++)
        {
            if (d[i] == 0) { m[i] = m[i + 1] = 0; continue; }
            double a = m[i] / d[i], b = m[i + 1] / d[i], s = a * a + b * b;
            if (s > 9) { double t = 3 / Math.Sqrt(s); m[i] = t * a * d[i]; m[i + 1] = t * b * d[i]; }
        }
        var fig = new PathFigure { StartPoint = p[0] };
        for (int i = 0; i < n - 1; i++)
        {
            double hx = (p[i + 1].X - p[i].X) / 3;
            fig.Segments.Add(new BezierSegment(new Point(p[i].X + hx, p[i].Y + m[i] * hx), new Point(p[i + 1].X - hx, p[i + 1].Y - m[i + 1] * hx), p[i + 1], true));
        }
        var g = new PathGeometry();
        g.Figures.Add(fig);
        return g;
    }

    // ---- details page ----

    private void Details_Click(object sender, RoutedEventArgs e)
    {
        // The space under the technical lines shows the latest events (the same lines as the Logs page, newest first).
        var rows = Log.Snapshot().Reverse().Take(7).Select(l => new LogRow(l.Time.ToString("HH:mm:ss"), l.Text, Brush(l.Level switch
        {
            LogLevel.Error => "#F87171", LogLevel.Warn => "#FBBF24", LogLevel.Ok => "#22D3EE", _ => "#5E6788",
        }))).ToList();
        DetailsEvents.ItemsSource = rows;
        DetailsEventsEmpty.Visibility = rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        var v = typeof(MainWindow).Assembly.GetName().Version;
        // LGPLv3 4(c): where VEYRO shows its copyright, WinDivert's notice and the place of its license are shown too.
        DetailsVersion.Text = $"VEYRO {v.Major}.{v.Minor}.{v.Build} · {Program.Signature}\nWinDivert © basil00 · LGPLv3 · lisanslar klasörü";
        SlideIn(DetailsPanel, DetailsShift);
    }

    private void DetailsBack_Click(object sender, RoutedEventArgs e) => SlideOut(DetailsPanel, DetailsShift);

    private void DetailsAllLogs_Click(object sender, RoutedEventArgs e)
    {
        SlideOut(DetailsPanel, DetailsShift);
        Logs_Click(sender, e);
    }
}
