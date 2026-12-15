using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using Veyro.Core.Health;

namespace Veyro;

/// <summary>
/// In-app help: short, step-by-step answers for connection problems people actually ran into
/// (Discord stuck on loading, leftovers of other DPI/VPN tools, driver blocked, flaky internet, games).
/// The topic that matches VEYRO's current state is suggested first.
/// </summary>
public partial class MainWindow
{
    private sealed record HelpTopic(string Id, string Title, string Intro, string[] Steps, string Note);

    private static readonly HelpTopic[] Topics =
    {
        new("discord", "Discord açılmıyor veya yükleme ekranında kalıyor",
            "VEYRO'da \"Bağlantı hazır\" yazıyorsa sorun büyük ihtimalle Discord uygulamasındadır.",
            new[]
            {
                "Saatin yanındaki Discord simgesine sağ tıklayıp \"Discord'dan çık\" deyin. Pencereyi X ile kapatmak yetmez.",
                "VEYRO'da \"Bağlantı hazır\" yazısını görün, sonra Discord'u yeniden açın. Sıra önemlidir: önce VEYRO, sonra Discord.",
                "Olmazsa Yardım'ın sol altındaki \"Yenile\" düğmesine basıp Discord'u bir kez daha açın.",
                "Yine olmazsa Discord'u kapatın, Win+R'ye basıp %appdata%\\discord yazın; Cache, Code Cache ve GPUCache klasörlerini silin.",
                "Hâlâ açılmıyorsa Discord'u kaldırıp discord.com adresinden yeniden kurun.",
            },
            "İpucu: Tarayıcıda discord.com/app açılıyorsa VEYRO büyük ihtimalle çalışıyordur; sorunu Discord uygulamasında arayın."),

        new("voice", "Sesli odaya geç bağlanıyorum",
            "Sesli odaya giriş normalde yarım saniyeden kısa sürer. Arada bir, özellikle Discord yeni açıldığında, 1-4 saniye sürebilir; Discord ilk isteği kendisi yineler.",
            new[]
            {
                "Discord'u yeni açtıysanız yarım dakika bekleyip odaya yeniden girin.",
                "Discord VEYRO'dan önce açıldıysa Discord'dan tamamen çıkıp yeniden açın.",
                "Her girişte uzun sürüyorsa soldaki \"Yenile\" düğmesine basın.",
                "Kayıtlar'da \"Ses sunucusu ... çözülemedi\" yazıyorsa internetiniz güvenli DNS'e ulaşamıyor demektir; modemi yeniden başlatın.",
            },
            "VEYRO konuşma sesinin paketlerine dokunmaz. Ses kesiliyor veya robot gibi geliyorsa Wi-Fi'yi ve internetinizi denetleyin."),

        new("method", "Bağlantı yöntemi nedir, değiştirmeli miyim?",
            "VEYRO'nun Discord'a bağlanmak için 11 yöntemi var. \"Otomatik\" seçiliyken internetinizde çalışanı kendisi bulur; çalışan yöntem bozulursa başkasına geçer. Çoğu kişi bu ayara hiç dokunmaz.",
            new[]
            {
                "Ana ekrandaki \"Bağlantı yöntemi\" kutusunda \"Değiştir\"e basınca açılır.",
                "\"Hepsini sına\" her yöntemi kısaca dener ve yanına \"Çalışıyor\", \"Kararsız\" veya \"Çalışmıyor\" yazar. Kullandığınız yöntemi değiştirmez.",
                "Elle bir yöntem seçerseniz VEYRO onu kendiliğinden değiştirmez; bağlantı bozulursa yeniden \"Otomatik\"i seçin.",
            },
            "Yöntemlerin sonucu internet sağlayıcısına göre değişir. Arkadaşınızda çalışan yöntem sizde çalışmayabilir."),

        new("problem", "Halka kırmızı veya \"Sorun var\" yazıyor",
            "VEYRO ağ sürücüsünü açamıyor ya da Discord bağlantıları kesiliyor olabilir.",
            new[]
            {
                "\"Sorun var\" yazısının altındaki mesajı okuyun; ayrıntısı Kayıtlar bölümündedir.",
                "Başka bir benzer program (GoodbyeDPI, eski VEYRO, VANTIX, UPT) açıksa kapatın.",
                "Soldaki \"Yenile\" düğmesine basın ve yarım dakika bekleyin. Bağlantı yöntemi \"Otomatik\" ise VEYRO bu sırada başka yöntemleri de dener.",
                "Bilgisayarı yeniden başlatın: başka bir programdan kalan ağ sürücüsü ancak böyle kalkabilir.",
                "Antivirüs programınız uyarı verdiyse ne yazdığını not edin; sürücüyü engellemiş olabilir.",
            },
            "Sorun sürerse Kayıtlar'a girip \"Masaüstüne kaydet\"e basın ve masaüstüne gelen VEYRO-kayitlar dosyasını gönderin. Dosya, kullanıcı adınızı, bilgisayar adınızı ve IP adresinizi içermeyecek şekilde hazırlanır; göndermeden önce açıp bakabilirsiniz."),

        new("internet", "İnternetim kopup duruyor",
            "İnternet kesilince VEYRO uyarı gösterir. Bağlantı geri gelince, ağ değişince veya bilgisayar uykudan uyanınca kendiliğinden tazelenir; bir şey yapmanız gerekmez.",
            new[]
            {
                "Başka sitelere de girilemiyorsa sorun VEYRO'da değil; hatta veya modemdedir.",
                "Modemi kapatın, 30 saniye bekleyip yeniden açın.",
                "Wi-Fi kullanıyorsanız modeme yaklaşın veya kabloyla deneyin. Modeminizde varsa 5 GHz ağı genellikle daha hızlıdır; 2,4 GHz kalabalık yerlerde yavaşlar.",
                "Sık sık kopuyorsa internet sağlayıcınızı arayın.",
            },
            ""),

        new("media", "Resimler veya mesajlar geç yükleniyor",
            "VEYRO yalnızca bağlantı kurulurken ilk pakete dokunur. Bağlantı açıldıktan sonra resim, video ve mesajlar ona uğramadan geçer.",
            new[]
            {
                "Discord küçük resimleri kendi sunucusunda hazırlar; ilk açılışta kısa bir bekleme olağandır.",
                "Yalnızca Discord yavaşsa discordstatus.com adresinde bir arıza olup olmadığına bakın.",
                "Her şey yavaşsa indirme veya güncelleme yapan programları durdurun ve Wi-Fi'nizi denetleyin.",
            },
            ""),

        new("games", "VEYRO oyunları etkiler mi?",
            "VEYRO oyunların trafiğini değiştirmez. Yalnızca yeni kurulan güvenli bağlantıların ilk paketine ve ad sorgularına bakar, sadece Discord'unkileri düzenler. Oyun sırasında akan veri ona uğramadan geçer.",
            new[]
            {
                "Oyun içi gecikme (ping) yüksekse önce Wi-Fi'yi, sonra arka planda indirme yapan programları denetleyin.",
                "Emin olmak için VEYRO'da \"Tamamen kapat\" deyip aynı oyunu deneyin. Fark yoksa neden VEYRO değildir.",
                "Hile korumalı oyunlar (ör. Valorant) ağ sürücülerine duyarlı olabilir. Oyun VEYRO açıkken hata veriyorsa VEYRO'yu tamamen kapatın, bilgisayarı yeniden başlatıp öyle deneyin.",
                "Oyundayken VEYRO penceresini X ile kapatın: arka planda çalışmaya devam eder ve ekran çizimi durur.",
            },
            ""),

        new("autostart", "\"Windows açılınca başlat\" çalışmıyor",
            "Bu ayar açıkken VEYRO, oturum açtıktan kısa süre sonra görünmeden başlar.",
            new[]
            {
                "Başlayıp başlamadığını anlamak için VEYRO kısayoluna tıklayın: pencere hemen geliyorsa zaten çalışıyordur.",
                "Ayarı kapatıp yeniden açın. Windows izin vermezse nedeni ekranda yazar.",
                "VEYRO'yu kuran Windows hesabı yönetici olmalıdır; başka bir yöneticinin parolasıyla kurulduysa kendi hesabınızda başlamaz.",
            },
            "Discord da Windows ile açılıyorsa ilk saniyelerde VEYRO'dan önce başlayabilir. Bağlanmazsa Discord'u kapatıp yeniden açın."),

        new("other", "Önceden başka bir program kurmuştum (GoodbyeDPI, VPN, proxy…)",
            "Bu tür programlar silindikten sonra bile ayar bırakabilir ve Discord'un açılmasını engelleyebilir.",
            new[]
            {
                "O programı tamamen kaldırın ve bilgisayarı yeniden başlatın. Aynı anda iki benzer program çalışamaz.",
                "Ayarlar → Ağ ve İnternet → Proxy: \"Proxy sunucusu kullan\" kapalı olmalı.",
                "Ayarlar → Ağ ve İnternet → bağlı ağ → DNS sunucusu ataması: \"Otomatik (DHCP)\" olmalı.",
                "Denetim Masası → Ağ Bağlantıları: kalmış TAP, Wintun, WireGuard gibi sanal bağdaştırıcıları devre dışı bırakın.",
                "Not Defteri'ni yönetici olarak açın; C:\\Windows\\System32\\drivers\\etc\\hosts dosyasında \"discord\" geçen satırları silip kaydedin.",
                "Hiçbiri işe yaramazsa: Ayarlar → Ağ ve İnternet → Gelişmiş ağ ayarları → Ağ sıfırlama, ardından yeniden başlatma.",
            },
            "Not: Ağ sıfırlama kayıtlı Wi-Fi şifrelerini silebilir; şifrenizi hazır tutun."),

        new("browser", "Discord'a hemen girmem lazım",
            "Masaüstü uygulaması açılmıyorsa tarayıcıdan girebilirsiniz.",
            new[]
            {
                "VEYRO açıkken ve \"Bağlantı hazır\" yazarken Chrome, Edge veya Firefox'u açın.",
                "Adres çubuğuna discord.com/app yazın ve hesabınızla giriş yapın.",
                "Sesli odalar tarayıcıda da çalışır; tarayıcı sorarsa mikrofon iznini verin.",
            },
            ""),
    };

    private string? _suggested;

    /// <summary>Which topic fits what VEYRO sees right now (null = no specific suggestion).</summary>
    private string? SuggestTopic()
    {
        var app = App.Current;
        var st = app.Service?.GetStatus();
        if (!app.ProtectionWanted || st == null) return null;
        if (!st.Active && (st.WinDivert == "açılamıyor" || st.WinDivert == "bekliyor")) return "problem";
        if (st.Findings.Any(f => f.Kind == FaultKind.NetworkDown)) return "internet";
        if (st.Health == HealthLevel.Kritik) return "problem";
        return null;
    }

    private void Help_Click(object sender, RoutedEventArgs e)
    {
        _suggested = SuggestTopic();
        BuildTopicList();
        ShowTopic(Topics.FirstOrDefault(t => t.Id == _suggested) ?? Topics[0]);
        SlideIn(HelpPanel, HelpShift);
    }

    private void HelpBack_Click(object sender, RoutedEventArgs e) => SlideOut(HelpPanel, HelpShift);

    private void BuildTopicList()
    {
        TopicList.Items.Clear();
        foreach (var t in Topics)
        {
            var text = new StackPanel();
            text.Children.Add(new TextBlock { Text = t.Title, TextWrapping = TextWrapping.Wrap, FontSize = 12.5 });
            if (t.Id == _suggested)
                text.Children.Add(new TextBlock { Text = "Önerilen · şu anki duruma göre", FontSize = 11, Margin = new Thickness(0, 3, 0, 0),
                                                  Foreground = (Brush)FindResource("Accent") });
            var b = new Button { Content = text, Style = (Style)FindResource("TopicButton"), Tag = t, Margin = new Thickness(0, 0, 6, 4) };
            b.Click += (_, _) => ShowTopic((HelpTopic)b.Tag);
            TopicList.Items.Add(b);
        }
    }

    private void ShowTopic(HelpTopic t)
    {
        foreach (Button b in TopicList.Items)
            b.Background = ReferenceEquals(b.Tag, t) ? Brush("#1B2442") : Brushes.Transparent;
        HelpTitle.Text = t.Title;
        HelpIntro.Text = t.Intro;
        HelpSteps.Items.Clear();
        for (int i = 0; i < t.Steps.Length; i++)
        {
            var row = new Grid { Margin = new Thickness(0, 8, 0, 0) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(30) });
            row.ColumnDefinitions.Add(new ColumnDefinition());
            var num = new Border
            {
                // Muted step badge: readable on the dark card, without the bright accent gradient.
                Width = 22, Height = 22, CornerRadius = new CornerRadius(11), Background = Brush("#1A2140"),
                BorderBrush = Brush("#2E3860"), BorderThickness = new Thickness(1),
                VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left,
                Child = new TextBlock { Text = (i + 1).ToString(), FontSize = 11.5, FontWeight = FontWeights.SemiBold, Foreground = Brush("#B4BCD8"),
                                        HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center },
            };
            var step = new TextBlock { Text = t.Steps[i], TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 2, 0, 0) };
            Grid.SetColumn(step, 1);
            row.Children.Add(num); row.Children.Add(step);
            HelpSteps.Items.Add(row);
        }
        HelpNote.Text = t.Note;
        HelpNote.Visibility = t.Note.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        HelpScroll.ScrollToTop();
    }

    /// <summary>Same as pause + start (plus a DNS cache flush); the connection method itself is not touched.</summary>
    private async void Refresh_Click(object sender, RoutedEventArgs e)
    {
        RefreshButton.IsEnabled = false;
        RefreshText.Text = "Yenileniyor…";
        await App.Current.RefreshConnection();
        await Task.Delay(1500);
        RefreshText.Text = "Yenilendi";
        await Task.Delay(1500);
        RefreshText.Text = "Yenile";
        RefreshButton.IsEnabled = true;
    }

    // ---- shared slide-over animation for the help and logs panels ----

    private void SlideIn(FrameworkElement panel, TranslateTransform shift)
    {
        panel.Visibility = Visibility.Visible;
        shift.BeginAnimation(TranslateTransform.XProperty,
            new DoubleAnimation(ActualWidth, 0, TimeSpan.FromMilliseconds(280)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
    }

    private void SlideOut(FrameworkElement panel, TranslateTransform shift)
    {
        var a = new DoubleAnimation(0, ActualWidth, TimeSpan.FromMilliseconds(220)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseIn } };
        a.Completed += (_, _) => { panel.Visibility = Visibility.Collapsed; shift.BeginAnimation(TranslateTransform.XProperty, null); };
        shift.BeginAnimation(TranslateTransform.XProperty, a);
    }
}
