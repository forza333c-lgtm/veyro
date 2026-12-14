using System.Windows;

namespace Veyro;

/// <summary>
/// "Güncelleme hazır" link in the footer: visible only when Updater has downloaded a newer, signature-checked installer.
/// Nothing is installed without the user's yes.
/// </summary>
public partial class MainWindow
{
    private bool _updateHooked;

    private void UpdateButton_Loaded(object sender, RoutedEventArgs e)
    {
        if (!_updateHooked)
        {
            _updateHooked = true;
            Updater.Changed += ShowUpdate;
        }
        ShowUpdate();
    }

    private void ShowUpdate()
    {
        var r = Updater.Available;
        UpdateButton.Visibility = r == null ? Visibility.Collapsed : Visibility.Visible;
        if (r != null) UpdateText.Text = $"Güncelleme hazır ({r.Version})";
    }

    private void Update_Click(object sender, RoutedEventArgs e)
    {
        var r = Updater.Available;
        if (r == null) return;
        if (!ConfirmDialog.Ask(this, $"VEYRO {r.Version} yüklensin mi?",
                "Kurulum açılır. Yükleme sırasında VEYRO birkaç saniyeliğine kapanır; Discord bağlantısı bu sırada kısa bir süre kesilebilir. " +
                "Ayarlarınız ve \"Windows açılınca başlat\" seçeneği korunur.",
                "Yükle", "Sonra"))
            return;
        if (!Updater.Install(r, out var error))
            ConfirmDialog.Ask(this, "Güncelleme yüklenemedi", error ?? "Bilinmeyen hata.", "Tamam", null);
    }
}
