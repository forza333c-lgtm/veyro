using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;

namespace Veyro;

/// <summary>
/// Main window: how the inner pages sit and move. Only display code; it never talks to the engine.
///  - "Son olaylar" on the details page: always the latest three events, each in its own fixed place. A new event slides in
///    from the top, the others move down one place and the oldest fades out. Nothing above or below the list ever moves.
///  - long pages fade out softly at an edge that has more text behind it, so no line looks cut in half.
///  - the help text fades in when another topic is chosen.
/// </summary>
public partial class MainWindow
{
    private const int EventCount = 3;
    private FrameworkElement? _returnFocus;

    private void DesktopReady(object sender, EventArgs e) => FitDesktop(SystemParameters.WorkArea.Size);

    // Keep the page at its design size and shrink the whole window only if it would be clipped.
    private void FitDesktop(Size area)
    {
        double factor = Math.Min(1, Math.Min(area.Width / 800, area.Height / 612));
        if (factor <= 0) return;
        Width = Math.Floor(800 * factor);
        Height = Math.Floor(612 * factor);
        var chrome = System.Windows.Shell.WindowChrome.GetWindowChrome(this);
        if (chrome != null && !chrome.IsFrozen) chrome.CaptionHeight = 46 * factor;
    }

    private void DesktopPageChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (!IsVisible) return;
        Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, new Action(() =>
        {
            if (!IsVisible) return;
            var active = new[] { HelpPanel, CheckPanel, LogsPanel, MethodPanel, DetailsPanel }
                .FirstOrDefault(p => p.IsVisible);
            SetPageFocus(active);
        }));
    }

    private void SetPageFocus(Grid? page)
    {
        if (page == null)
        {
            MainContent.IsEnabled = true;
            if (_returnFocus != null && _returnFocus.IsEnabled)
            {
                System.Windows.Input.FocusManager.SetFocusedElement(this, _returnFocus);
                _returnFocus.Focus();
            }
            _returnFocus = null;
            return;
        }
        if (MainContent.IsEnabled)
            _returnFocus = System.Windows.Input.FocusManager.GetFocusedElement(this) as FrameworkElement;
        MainContent.IsEnabled = false;
        foreach (var panel in new[] { HelpPanel, CheckPanel, LogsPanel, MethodPanel, DetailsPanel })
            panel.IsEnabled = panel == page || panel.Visibility != Visibility.Visible;
        var back = page == HelpPanel ? HelpBack : page == CheckPanel ? CheckBack :
            page == LogsPanel ? LogsBack : page == MethodPanel ? MethodBack : DetailsBack;
        System.Windows.Input.FocusManager.SetFocusedElement(this, back);
        back.Focus();
        if (page == HelpPanel)
        {
            var selected = TopicList.Items.OfType<Button>().FirstOrDefault(b => b.Background != Brushes.Transparent);
            if (selected == null || TopicList.Items.IndexOf(selected) == 0) TopicsScroll.ScrollToTop();
            else selected.BringIntoView();
        }
    }
    private const double EventHeight = 24;
    private readonly List<(LogEntry Entry, FrameworkElement Row)> _events = new();   // newest first

    // ---- details page: the latest events ----

    /// <summary>Called when the page opens (animate = false) and once a second while it is open.</summary>
    private void ShowEvents(bool animate)
    {
        var latest = Log.Snapshot().Reverse().Take(EventCount).ToList();
        DetailsEventsEmpty.Visibility = latest.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        int fresh = _events.Count == 0 ? latest.Count : latest.TakeWhile(l => !ReferenceEquals(l, _events[0].Entry)).Count();
        if (animate && fresh == 0) return;

        if (!animate)
        {
            EventRows.Children.Clear();
            _events.Clear();
            for (int i = 0; i < latest.Count; i++) _events.Add((latest[i], AddEventRow(latest[i], i * EventHeight)));
            return;
        }

        // everything moves down by the number of new events; what leaves the list fades out on the way
        for (int i = 0; i < _events.Count; i++)
        {
            bool leaves = i + fresh >= EventCount;
            Glide(_events[i].Row, (i + fresh) * EventHeight, leaves ? 0 : 1, leaves);
        }
        if (_events.Count + fresh > EventCount) _events.RemoveRange(EventCount - fresh, _events.Count + fresh - EventCount);
        for (int i = fresh - 1; i >= 0; i--)
        {
            var row = AddEventRow(latest[i], (i - fresh) * EventHeight);
            row.Opacity = 0;
            _events.Insert(0, (latest[i], row));
            Glide(row, i * EventHeight, 1, false);
        }
    }

    private FrameworkElement AddEventRow(LogEntry l, double y)
    {
        var row = new Grid { Height = EventHeight, Width = EventRows.ActualWidth, Background = Brushes.Transparent, RenderTransform = new TranslateTransform(0, y) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(16) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(62) });
        row.ColumnDefinitions.Add(new ColumnDefinition());
        var dot = new Ellipse
        {
            Width = 7, Height = 7, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 1, 0, 0),
            Fill = Brush(l.Level switch { LogLevel.Error => "#F87171", LogLevel.Warn => "#FBBF24", LogLevel.Ok => "#22D3EE", _ => "#5E6788" }),
        };
        var time = new TextBlock { Text = l.Time.ToString("HH:mm:ss"), FontSize = 12, Foreground = Brush("#6E7798"), VerticalAlignment = VerticalAlignment.Center };
        var text = new TextBlock { Text = l.Text, FontSize = 12, Foreground = Brush("#C9CFE3"), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
        // the whole sentence, only when it does not fit on the line
        text.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        if (text.DesiredSize.Width > row.Width - 78) row.ToolTip = new TextBlock { Text = l.Text, TextWrapping = TextWrapping.Wrap, MaxWidth = 460 };
        Grid.SetColumn(time, 1); Grid.SetColumn(text, 2);
        row.Children.Add(dot); row.Children.Add(time); row.Children.Add(text);
        EventRows.Children.Add(row);
        return row;
    }

    private void Glide(FrameworkElement row, double y, double opacity, bool remove)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var length = TimeSpan.FromMilliseconds(320);
        var fade = new DoubleAnimation(opacity, remove ? TimeSpan.FromMilliseconds(200) : length) { EasingFunction = ease };
        if (remove) fade.Completed += (_, _) => EventRows.Children.Remove(row);
        row.BeginAnimation(OpacityProperty, fade);
        ((TranslateTransform)row.RenderTransform).BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(y, length) { EasingFunction = ease });
    }

    // ---- soft edges on pages that scroll ----

    private void Soft_ScrollChanged(object sender, ScrollChangedEventArgs e)
    {
        var view = (ScrollViewer)sender;
        double h = view.ActualHeight, above = view.VerticalOffset, below = view.ScrollableHeight - view.VerticalOffset;
        if (h < 80 || (above < 1 && below < 1)) { view.OpacityMask = null; return; }
        const double edge = 26;
        // an edge starts to fade with the first scrolled pixels, so it never switches on suddenly
        byte Edge(double hidden) => (byte)(255 - 255 * Math.Min(1, Math.Max(0, hidden) / edge));
        var mask = new LinearGradientBrush { MappingMode = BrushMappingMode.Absolute, StartPoint = new Point(0, 0), EndPoint = new Point(0, h) };
        mask.GradientStops.Add(new GradientStop(System.Windows.Media.Color.FromArgb(Edge(above), 0, 0, 0), 0));
        mask.GradientStops.Add(new GradientStop(Colors.Black, edge / h));
        mask.GradientStops.Add(new GradientStop(Colors.Black, 1 - edge / h));
        mask.GradientStops.Add(new GradientStop(System.Windows.Media.Color.FromArgb(Edge(below), 0, 0, 0), 1));
        mask.Freeze();
        view.OpacityMask = mask;
    }

    // ---- help page: the text of another topic fades in ----

    private void TopicList_Click(object sender, RoutedEventArgs e)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        HelpBody.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
        HelpBodyShift.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(8, 0, TimeSpan.FromMilliseconds(260)) { EasingFunction = ease });
    }
}
