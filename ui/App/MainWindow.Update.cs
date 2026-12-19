using System.Windows;

namespace Veyro;

/// <summary>
/// Manual check, download status and verified installation in the footer.
/// Nothing is installed without the user's yes.
/// </summary>
public partial class MainWindow
{
    private bool _updateHooked, _installClicked;   // _installClicked: confirm dialog / start in progress, no second click

    private void UpdateButton_Loaded(object sender, RoutedEventArgs e)
    {
        if (!_updateHooked)
        {
            _updateHooked = true;
            Updater.Changed += ShowUpdate;
            IsVisibleChanged += (_, _) => { if (IsVisible) Updater.WindowOpened(); };
            Updater.WindowOpened();
        }
        ShowUpdate();
    }

    private void ShowUpdate()
    {
        var s = Updater.State;
        UpdateButton.Visibility = s.Phase == Updater.Stage.Disabled ? Visibility.Collapsed : Visibility.Visible;
        UpdateButton.IsEnabled = !_installClicked && !Updater.Installing && s.Phase is not (Updater.Stage.Checking or Updater.Stage.Downloading);
        UpdateText.Text = s.Phase switch
        {
            Updater.Stage.Checking => "Güncelleme aranıyor…",
            Updater.Stage.Downloading => $"Yeni sürüm {s.Latest} · %{s.Percent}",
            Updater.Stage.Ready => $"Güncelleme hazır ({s.Latest})",
            Updater.Stage.Current => "Güncel · Denetle",
            Updater.Stage.Error => "Kontrol başarısız · Tekrar dene",
            _ => "Güncellemeleri denetle"
        };
        string checkedAt = s.CheckedAt is DateTime at ? $"\nSon kontrol {at:dd.MM HH:mm:ss}" : "";
        UpdateButton.ToolTip = $"Kurulu sürüm {Updater.Current}" +
            (s.Latest == null ? "" : $" · GitHub {s.Latest}") + checkedAt + "\n" + s.Message;
    }

    private async void Update_Click(object sender, RoutedEventArgs e)
    {
        var r = Updater.Available;
        if (_installClicked || Updater.Installing) return;
        if (r == null || Updater.State.Phase != Updater.Stage.Ready) { Updater.Manual(); return; }
        _installClicked = true;
        Updater.Hold = true;
        ShowUpdate();
        bool launched = false;
        string? error = null;
        try
        {
            if (!ConfirmDialog.Ask(this, $"VEYRO {r.Version} yüklensin mi?",
                    "Kurulum açılır. Yükleme sırasında VEYRO birkaç saniyeliğine kapanır; Discord bağlantısı bu sırada kısa bir süre kesilebilir. " +
                    "Ayarlarınız ve \"Windows açılınca başlat\" seçeneği korunur.",
                    "Yükle", "Sonra"))
                return;
            launched = await Task.Run(() => Updater.Install(r, out error));
        }
        finally
        {
            _installClicked = false;
            Updater.Hold = false;
            ShowUpdate();
        }
        if (!launched &&
            ConfirmDialog.Ask(this, "Güncelleme yüklenemedi", error ?? "Bilinmeyen hata.", "Yeniden denetle", "Kapat"))
            Updater.Manual();
    }
}
