<p align="center">
  <img src="docs/images/logo.svg" width="64" alt="VEYRO logosu">
</p>

<h1 align="center">VEYRO</h1>

<p align="center">
  <b>Discord’u her zamanki gibi açın.</b><br>
  VEYRO, Windows 10 ve 11’de Discord’a bağlanmanıza yardımcı olan ücretsiz bir araçtır.<br>
  Arka planda çalışır. VEYRO için hesap açmanız veya elle ayar yapmanız gerekmez.
</p>

<p align="center">
  <a href="https://github.com/forza333c-lgtm/veyro/releases/latest"><img src="https://img.shields.io/badge/%C4%B0ndir-Windows%2010%20%2F%2011-5B5BF6?style=for-the-badge&logo=windows&logoColor=white" alt="İndir"></a>
</p>

<p align="center">
  <a href="https://github.com/forza333c-lgtm/veyro/releases/latest"><img src="https://img.shields.io/github/v/release/forza333c-lgtm/veyro?label=s%C3%BCr%C3%BCm&color=7C5CFF" alt="Son sürüm"></a>
  <a href="https://github.com/forza333c-lgtm/veyro/releases"><img src="https://img.shields.io/github/downloads/forza333c-lgtm/veyro/total?label=indirme&color=22D3EE" alt="İndirme sayısı"></a>
  <img src="https://img.shields.io/badge/Windows-64%20bit-2D68F6" alt="Windows 64 bit">
</p>

<p align="center">
  <b>VEYRO üzerinde aktif olarak çalışıyoruz. Uygulama düzenli güncellemeler almaya devam edecek.</b><br>
  <a href="https://github.com/forza333c-lgtm/veyro/issues/new">Hata bildir veya öneri yaz</a> · <a href="https://github.com/forza333c-lgtm/veyro/issues">Bildirimlere göz at</a>
</p>

<p align="center">
  <img src="docs/images/ekran-ana.png" width="720" alt="VEYRO ana penceresi">
</p>

---

## VEYRO’yu birlikte geliştirelim

Deneyiminizi [yeni bir bildirim açarak](https://github.com/forza333c-lgtm/veyro/issues/new) veya [mevcut bir konuya yorum ekleyerek](https://github.com/forza333c-lgtm/veyro/issues) paylaşabilirsiniz. Hangi adımda zorlandığınızı veya neyin işinizi kolaylaştırdığını anlatmanız, sıradaki iyileştirmeleri seçmemize yardımcı oluyor.

## Neler yapar?

| | |
|---|---|
| 🔌 **Tek tık** | VEYRO'yu açın, "Yol açık, bağlantı hazır" yazısını görün, Discord'u her zamanki gibi açın. |
| 🎙️ **Mesaj ve ses** | Discord’da mesajlaşma, görseller ve sesli odalar için gereken bağlantıları destekler. |
| 🧭 **Kendini ayarlar** | İnternetinizde çalışan bağlantı yöntemini kendisi bulur ve gerekirse değiştirir. |
| 🌙 **Arka planda çalışır** | Pencereyi kapattığınızda çalışmaya devam eder. İsterseniz Windows ile otomatik başlar. |
| 📶 **Bağlantı uyarıları** | İnternet veya Discord bağlantısında sorun algıladığında durumu gösterir. |
| 📊 **Son 30 dakika** | Ayrıntılar sayfasında kurulan bağlantılar dakika dakika görünür. |
| 🩺 **Kendini denetler** | Kayıtlar → "Sorun kontrolü": otomatik başlatma, dosyalar, antivirüs ve benzer programlar tek ekranda. Sonuç yalnızca sizin ekranınızda görünür. |
| 🔄 **Güncellemeler** | Yeni sürümü otomatik indirip doğrular. Kurulum için onayınızı bekler. |

## Kurulum

1. **[Son sürümü indirin](https://github.com/forza333c-lgtm/veyro/releases/latest)** (`VEYRO-Kurulum-….exe`).
2. Kurulumu çalıştırın. Ağ sürücüsünü yüklemek için Windows yönetici izni ister.
3. Masaüstündeki **VEYRO** simgesine tıklayın, sonra Discord'u açın.

> 64 bit Windows 10 veya 11 gerekir. VEYRO 2.5.0 ve üzeri sürümler yeni güncellemeleri otomatik denetler. Daha eski bir sürüm kullanıyorsanız son sürümü bir kez elle kurun.

## Ne yapar, neye dokunur?

**Hesap ve veriler**
- Discord hesabınıza giriş yapmaz, şifre ya da token istemez.
- Mesajlarınızı ve hesap verilerinizi okumaz. Bağlantıyı yönlendirmek için Discord alan adlarını kullanır.
- VEYRO'nun geliştiricisine veya herhangi bir istatistik/analiz hizmetine veri göndermez.

**Ağ trafiği**
- Bilgisayardaki programların şifreli bağlantılarının (HTTPS) ilk paketi ve DNS sorguları VEYRO'dan geçer. VEYRO bunlardan yalnızca Discord'a ait olanları değiştirir; diğerlerini değiştirmeden iletir ve kaydetmez. Ayrıca Discord'un sesli bağlantı kurulum paketleri ve Discord sunucularına giden QUIC paketleri işlenir. Bunların dışındaki trafik (ör. oyun trafiği) VEYRO'dan geçmez.
- Discord adları, doğru adreslere ulaşmak için şifreli DNS ile (Cloudflare 1.1.1.1 / 1.0.0.1, Google 8.8.8.8) çözülür. Bu sunuculara yalnızca Discord alan adları sorulur; her DNS sorgusunda olduğu gibi sorguyu yapan IP adresini görürler.
- Çalışan bağlantı yöntemini bulmak için zaman zaman discord.com'a deneme bağlantıları açar.
- **Güncelleme denetimi** açılışta ve uygulama açıkken 12 saatte bir yapılır. VEYRO, [GitHub’daki son sürümün](https://github.com/forza333c-lgtm/veyro/releases/latest) imzalı bilgilerini kontrol eder. Daha yeni bir sürüm bulursa kurulum dosyasını indirir, boyutunu ve SHA-256 özetini doğrular. GitHub bu sırada IP adresinizi ve güncelleme isteğini görür. GitHub hesabı gerekmez.
- Ağ sürücüsü olarak [WinDivert](https://reqrypt.org/windivert.html) kullanılır; paketler yalnızca VEYRO çalışırken işlenir. Sürücü kullandığı için bazı antivirüsler uyarı gösterebilir.

**Kayıtlar**
- "Sorun kontrolü" yalnızca bu bilgisayarda okur ve ekranda gösterir: otomatik başlatma görevinin son çalışması, VEYRO dosyalarının sağlamlığı, Windows Defender'ın VEYRO'ya ait bir dosyayı yakalayıp yakalamadığı (yalnızca dosya adı) ve benzer programlar. Hiçbir yere gönderilmez.
- VEYRO'nun durumu, saatler ve Discord sunucu adlarını içeren kayıtlar, ayarlar ve Discord adres önbelleği `%LOCALAPPDATA%\VEYRO-RS` klasöründe tutulur. Discord dışındaki sitelerin adları kaydedilmez.

**Sistem**
- Hosts dosyasına, güvenlik duvarına, DNS ayarlarına veya ağ bağdaştırıcısı ayarlarına yazmaz.
- Çalışırken WinDivert sürücüsü Windows'a bir sürücü hizmeti olarak yüklenir. "Windows açılınca başlat" ve kurulumdaki "her seferinde izin sorma" seçenekleri Görev Zamanlayıcı'ya görev ekler.
- Kaldırınca VEYRO'nun görevleri silinir, DNS önbelleği temizlenir, WinDivert sürücü kaydı kaldırılır (başka bir program WinDivert'i kullanıyorsa ona dokunulmaz) ve kaldıran kullanıcının `%LOCALAPPDATA%\VEYRO-RS` klasörü silinir. Kullanımdaki sürücü dosyası yeniden başlatınca silinir.

Ayrıntılar, kurulum sırasında gösterilen [BILGI.txt](installer/BILGI.txt) dosyasındadır.

## ⚠️ Yalnızca resmî sürümü kullanın

VEYRO yalnızca bu sayfanın **[Releases](https://github.com/forza333c-lgtm/veyro/releases)** bölümünden dağıtılır. Başka sitelerden, gruplardan veya kişilerden gelen kopyalar değiştirilmiş olabilir ve zararlı kod içerebilir.

- İndirdiğiniz dosyanın SHA256 özetini, aynı sürümün `SHA256.txt` dosyasıyla karşılaştırın. PowerShell'de: `Get-FileHash .\VEYRO-Kurulum-….exe`
- Değiştirilmiş veya kaynak koddan derlenip dağıtılan sürümler resmî değildir; lisans da bunlara izin vermez.
- Resmî olmayan bir VEYRO kopyası görürseniz [Issues](https://github.com/forza333c-lgtm/veyro/issues) sayfasından bildirin.

## Sık sorulanlar

<details>
<summary><b>Discord açılmıyor ya da "bağlanıyor"da kalıyor</b></summary>

Discord VEYRO'dan önce açıldıysa Discord'u saatin yanındaki simgesinden tamamen kapatıp yeniden açın. Discord bağlantısını değiştiren başka bir program, eski "Universal Packet Tool" ya da VPN açıksa kapatın.
</details>

<details>
<summary><b>"İnternet yok" yazıyor</b></summary>

Önce başka bir siteyi açmayı deneyin. Diğer sitelere de ulaşamıyorsanız internet bağlantınızı, modeminizi veya Wi-Fi ağınızı kontrol edin.
</details>

<details>
<summary><b>Bilgisayar açılınca VEYRO açılmadı mı?</b></summary>

"Windows açılınca başlat" açıksa VEYRO pencere açmadan başlar; bağlantı hazır olunca "VEYRO çalışıyor" bildirimi gelir. Pencereyi görmek için bildirime ya da masaüstündeki VEYRO simgesine tıklayın; isterseniz "Bildirim alanında simge" seçeneğini açın.
</details>

<details>
<summary><b>Yeni sürümü nasıl yüklerim?</b></summary>

Ana pencerede <b>Güncelleme hazır</b> yazısına tıklayın. <b>Yükle</b> ile kurulumu başlatabilir veya <b>Sonra</b> ile erteleyebilirsiniz. Kurulum sırasında VEYRO yeniden başlar ve bağlantınız kısa süreliğine kesilebilir. Sesli görüşmedeyseniz görüşme sonunu bekleyebilirsiniz.
</details>

<details>
<summary><b>Hata veya öneri iletirken ne yazmalıyım?</b></summary>

<a href="https://github.com/forza333c-lgtm/veyro/issues">Mevcut bildirimlere</a> bakın. Aynı konu varsa yorum ekleyin. Yoksa <a href="https://github.com/forza333c-lgtm/veyro/issues/new">yeni bir bildirim açın</a>. Hata bildirirken Windows ve VEYRO sürümünüzü, hangi adımda ne beklediğinizi ve ne olduğunu kısaca yazmanız yeterli. Önerileriniz için de aynı sayfayı kullanabilirsiniz.

<b>Bildirimler herkese açıktır.</b> Kayıt dosyası eklemeniz gerekmez. Dosya veya ekran görüntüsü ekleyecekseniz önce içeriğini kontrol edin ve kişisel bilgilerinizi gizleyin.
</details>

## Geliştiriciler için

Derleme ve klasörler: [docs/GELISTIRME.md](docs/GELISTIRME.md). Kaynak kodu inceleme ve öğrenme amacıyla açıktır; kullanım ve dağıtım koşulları [LISANS.txt](LISANS.txt) dosyasındadır.

## Lisans ve yasal bilgilendirme

- **Lisans:** VEYRO ücretsizdir ve reklam içermez. Telif hakları saklıdır. Resmî sürümü kişisel ve ticari olmayan amaçlarla kullanabilir, değiştirmeden ve ücretsiz olarak paylaşabilirsiniz. Değiştirilmiş sürümlerin dağıtılması ve satılması lisansa aykırıdır. Ayrıntılar: [LISANS.txt](LISANS.txt).
- **Amaç:** VEYRO, ağ teknolojileri üzerine eğitim ve araştırma amacıyla geliştirilmiş, ticari amaç gütmeyen bağımsız bir projedir.
- **Bağımsızlık:** Discord Inc. ile bağlantısı yoktur; Discord tarafından onaylanmamış veya desteklenmemiştir. "Discord" adı yalnızca programın hangi hizmetle çalıştığını belirtmek için kullanılır.
- **Garanti:** Yazılım "olduğu gibi" sunulur; çalışacağına, kesintisiz olacağına veya belirli bir amaca uygun olduğuna dair garanti verilmez.
- **Kullanıcının sorumluluğu:** Yazılım kullanımına ilişkin kurallar ülkeden ülkeye değişir. Programı kullanmanın bulunduğunuz yerdeki mevzuata uygun olup olmadığını değerlendirmek kullanıcının sorumluluğundadır.
- **Üçüncü taraf bileşenleri:** [WinDivert](https://github.com/basil00/WinDivert) 2.2.2, GNU LGPL v3 lisansıyla dağıtılır. Değiştirilmemiş kaynak kodu kurulum klasöründe (`lisanslar\WinDivert-2.2.2-kaynak.zip`), bu depoda ([third_party](third_party)) ve her sürümün Releases sayfasında sunulur; kurulum klasöründeki `WinDivert.dll` dosyasını değiştirme hakkınız saklıdır. Rust kütüphaneleri ve diğer bileşenlerin bildirimleri: [installer/UCUNCU-TARAF-LISANSLARI.txt](installer/UCUNCU-TARAF-LISANSLARI.txt).

---

<p align="center">
  <sub>© 2026 Shadow · Tüm hakları saklıdır · Discord Inc. ile bir ilişkisi yoktur</sub>
</p>
