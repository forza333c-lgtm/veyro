using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;
using Veyro.Engine;

namespace Veyro;

/// <summary>
/// The one addition of the Rust version: Settings → "Bağlantı yöntemi" and its page. Built only from the original window's
/// styles (Theme.xaml). Names, results and every decision come from the engine; this file shows them.
/// </summary>
public partial class MainWindow
{
    private sealed class MethodRow
    {
        public int Id;
        public Button Button = null!;
        public Ellipse Ring = null!, Dot = null!;
        public TextBlock Note = null!;
    }

    private static readonly string[] NoteColors = { "#22D3EE", "#34D399", "#FBBF24", "#F87171" };
    private readonly List<MethodRow> _methods = new();
    private DispatcherTimer? _methodTimer;

    /// <summary>Runs only while the settings card is on screen, like the window's own status timer.</summary>
    private void MethodSetting_VisibleChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_methodTimer == null)
        {
            _methodTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _methodTimer.Tick += (_, _) => RefreshMethod();
        }
        if (MethodSetting.IsVisible) { RefreshMethod(); _methodTimer.Start(); } else _methodTimer.Stop();
    }

    private void Method_Click(object sender, RoutedEventArgs e)
    {
        RefreshMethod();
        MethodScroll.ScrollToTop();
        SlideIn(MethodPanel, MethodShift);
    }

    private void MethodBack_Click(object sender, RoutedEventArgs e) => SlideOut(MethodPanel, MethodShift);

    private void MethodTest_Click(object sender, RoutedEventArgs e) { RustEngine.TestMethods(); RefreshMethod(); }

    private void RefreshMethod()
    {
        var kv = RustEngine.Methods();
        string V(string key) => kv.FirstOrDefault(p => p.Key == key).Value ?? "";
        bool active = V("active") == "1", testing = V("testing") == "1";
        var rows = kv.Where(p => p.Key == "method").Select(p => p.Value.Split(new[] { '|' }, 5)).Where(f => f.Length == 5).ToList();
        MethodSummary.Text = V("summary");
        if (_methods.Count == 0 && rows.Count > 0)
        {
            AddMethodRow(-1, "Otomatik (önerilir)", "Bu internette çalışan yöntemi VEYRO bulur, sorun çıkarsa kendisi değiştirir.");
            foreach (var f in rows) AddMethodRow(int.Parse(f[0]), f[1], f[2]);
        }
        foreach (var m in _methods)
        {
            bool on = V("manual") == m.Id.ToString();
            m.Button.Background = on ? Brush("#1B2442") : Brushes.Transparent;
            m.Ring.Stroke = Brush(on ? "#22D3EE" : "#8A93B2");
            m.Dot.Visibility = on ? Visibility.Visible : Visibility.Hidden;
            var f = rows.FirstOrDefault(r => r[0] == m.Id.ToString());
            m.Note.Text = f?[4] ?? "";
            m.Note.Foreground = Brush(NoteColors[f != null && int.TryParse(f[3], out int c) && c < NoteColors.Length ? c : 0]);
        }
        MethodTest.IsEnabled = active && !testing;
        MethodTest.Opacity = MethodTest.IsEnabled ? 1 : 0.5;
        MethodTest.Content = testing ? "Sınanıyor…" : "Hepsini sına";
        MethodNote.Text = !active ? "Sınamak için önce korumayı başlatın."
            : testing ? "Yöntemler sırayla deneniyor; Discord bu sırada çalışmaya devam eder."
            : "Her yöntemi kısa bağlantılarla dener. Yöntemi değiştirmez, yalnızca sonucu gösterir.";
    }

    private void AddMethodRow(int id, string name, string text)
    {
        var m = new MethodRow { Id = id };
        var mark = new Grid { Width = 16, Height = 16, Margin = new Thickness(2, 0, 14, 0), VerticalAlignment = VerticalAlignment.Center };
        m.Ring = new Ellipse { StrokeThickness = 1.5 };
        m.Dot = new Ellipse { Width = 7, Height = 7, Fill = Brush("#22D3EE") };
        mark.Children.Add(m.Ring); mark.Children.Add(m.Dot);
        var words = new StackPanel();
        words.Children.Add(new TextBlock { Text = name, FontWeight = FontWeights.SemiBold, Foreground = Brush("#E8ECF8") });
        words.Children.Add(new TextBlock { Text = text, Style = (Style)FindResource("StatHint") });
        m.Note = new TextBlock { FontSize = 12, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(12, 0, 4, 0) };
        var row = new DockPanel();
        DockPanel.SetDock(mark, Dock.Left); DockPanel.SetDock(m.Note, Dock.Right);
        row.Children.Add(mark); row.Children.Add(m.Note); row.Children.Add(words);
        m.Button = new Button { Content = row, Style = (Style)FindResource("TopicButton"), Margin = new Thickness(0, 0, 0, 4), FocusVisualStyle = null };
        m.Button.Click += (_, _) => { RustEngine.SetMethod(id); RefreshMethod(); };
        MethodList.Items.Add(m.Button);
        _methods.Add(m);
    }
}
