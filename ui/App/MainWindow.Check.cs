using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using Veyro.Engine;

namespace Veyro;

/// <summary>
/// Main window: the "Sorun kontrolü" page (Kayıtlar → Sorun kontrolü), the GoodbyeDPI question and the one-time note
/// when Windows did not start VEYRO. Display only: the checks are in Engine/Diagnose.cs and read-only.
/// </summary>
public partial class MainWindow
{
    private bool _startNoted, _startChecking, _goodbyeAsked;
    private string? _pendingStartNote;

    /// <summary>From AfterRefresh, once a second while the window is visible.</summary>
    private void WatchStartAndConflict()
    {
        if (!IsVisible) return;
        if (RustEngine.Conflict == 2 && App.Current.ProtectionWanted)
        {
            SetLook(Look.Warning, "GoodbyeDPI açık", "VEYRO bekliyor; GoodbyeDPI kapanınca kendiliğinden başlar.");
            if (!_goodbyeAsked && RustEngine.GoodbyeChoice == 0)
            {
                _goodbyeAsked = true;
                Dispatcher.BeginInvoke(new Action(() => AskGoodbye()));
            }
        }
        if (_pendingStartNote is { } pending)
        {
            _pendingStartNote = null;
            _startNoted = true;
            Dispatcher.BeginInvoke(new Action(() =>
            {
                if (ConfirmDialog.Ask(this, "VEYRO Windows ile başlamadı", pending, "Sorun kontrolü", "Tamam")) OpenCheck();
            }));
        }
        else if (!_startNoted && !_startChecking)
        {
            _startChecking = true;
            // Read off the window's thread, answer back on it (Dispatcher, not await: never depends on the caller's context).
            Task.Run(() =>
            {
                string? note = null;
                try { note = Diagnose.StartNote(); } catch { }
                Dispatcher.BeginInvoke(new Action(() =>
                {
                    _startChecking = false;
                    if (note == null) { _startNoted = true; return; }
                    // Hidden meanwhile: shown the next time the window is visible (StartNote remembers per boot, so keep the text).
                    if (!IsVisible) { _pendingStartNote = note; return; }
                    _startNoted = true;
                    if (ConfirmDialog.Ask(this, "VEYRO Windows ile başlamadı", note, "Sorun kontrolü", "Tamam")) OpenCheck();
                }));
            });
        }
    }

    /// <summary>Asked once; the answer is kept (engine settings) and can be changed on the check page.</summary>
    private void AskGoodbye(string title = "GoodbyeDPI açık")
    {
        // The closing X / Esc means "Bekle": the safe choice.
        bool together = ConfirmDialog.Ask(this, title,
            "VEYRO ile GoodbyeDPI aynı anda Discord bağlantısına dokunursa bağlantı bozulabilir. VEYRO, GoodbyeDPI kapanınca kendiliğinden başlayabilir.\n\n" +
            "Seçiminiz hatırlanır, bir daha sorulmaz. Kayıtlar → Sorun kontrolü'nden değiştirebilirsiniz.",
            "Birlikte çalıştır", "Bekle (önerilir)", destructive: true);
        RustEngine.GoodbyeChoice = together ? 2 : 1;
        Log.Info(together ? "GoodbyeDPI açıkken birlikte çalıştırma seçildi." : "GoodbyeDPI açıkken bekleme seçildi.");
        GoodbyeText.Text = GoodbyeLabel();
    }

    private static string GoodbyeLabel() => "Benzer program açıkken: " + RustEngine.GoodbyeChoice switch { 2 => "birlikte çalış", 1 => "bekle", _ => "bana sor" };

    // ---- the page ----

    private void CheckOpen_Click(object sender, RoutedEventArgs e)
    {
        SlideOut(LogsPanel, LogsShift);
        OpenCheck();
    }

    private void OpenCheck()
    {
        GoodbyeText.Text = GoodbyeLabel();
        SlideIn(CheckPanel, CheckShift);
        RunChecks();
    }

    private void CheckBack_Click(object sender, RoutedEventArgs e) => SlideOut(CheckPanel, CheckShift);
    private void CheckAgain_Click(object sender, RoutedEventArgs e) => RunChecks();

    private void Goodbye_Click(object sender, RoutedEventArgs e)
    {
        AskGoodbye("Benzer program açıkken"); // from the button: GoodbyeDPI may not be running
        RunChecks();
    }

    private void RunChecks()
    {
        CheckAgain.IsEnabled = false;
        CheckList.Items.Clear();
        CheckList.Items.Add(new TextBlock { Text = "Denetleniyor…", Foreground = Brush("#8A93B2"), Margin = new Thickness(0, 8, 0, 0) });
        // The checks read files, WMI and Task Scheduler: off the window's thread; the rows are drawn back on it.
        Task.Run(() =>
        {
            List<CheckItem> items;
            try { items = Diagnose.Run(); }
            catch (Exception) { items = new() { new(CheckLevel.Info, "Sorun kontrolü", "Kontrol tamamlanamadı.") }; }
            Dispatcher.BeginInvoke(new Action(() =>
            {
                CheckList.Items.Clear();
                foreach (var i in items) CheckList.Items.Add(CheckRow(i));
                CheckScroll.ScrollToTop();
                CheckAgain.IsEnabled = true;
            }));
        });
    }

    private UIElement CheckRow(CheckItem i)
    {
        var row = new Grid { Margin = new Thickness(0, 6, 0, 6) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(22) });
        row.ColumnDefinitions.Add(new ColumnDefinition());
        var dot = new Ellipse
        {
            Width = 9, Height = 9, VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 5, 0, 0),
            Fill = Brush(i.Level switch { CheckLevel.Ok => "#34D399", CheckLevel.Warn => "#FBBF24", CheckLevel.Problem => "#F87171", _ => "#5E6788" }),
        };
        var words = new StackPanel();
        words.Children.Add(new TextBlock { Text = i.Title, FontWeight = FontWeights.SemiBold, Foreground = Brush("#E8ECF8") });
        words.Children.Add(new TextBlock { Text = i.Text, TextWrapping = TextWrapping.Wrap, FontSize = 12.5, Foreground = Brush("#A0AAC8"), Margin = new Thickness(0, 2, 0, 0) });
        Grid.SetColumn(words, 1);
        row.Children.Add(dot); row.Children.Add(words);
        return row;
    }
}
