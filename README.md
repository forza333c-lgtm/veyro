<p align="center">
  <img src="docs/images/logo.svg" width="64" alt="VEYRO logosu">
</p>

<h1 align="center">VEYRO</h1>

<p align="center">
  <b>Discord'u her zamanki gibi, sorunsuz açın.</b><br>
  Tek tıkla açın, Discord'u kendi uygulamasından kullanın. Hesap, şifre ya da ayar gerekmez.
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
  <img src="docs/images/ekran-ana.png" width="720" alt="VEYRO ana penceresi">
</p>

---

## Neler yapar?

| | |
|---|---|
| 🔌 **Tek tık** | VEYRO'yu açın, "Yol açık, bağlantı hazır" yazısını görün, Discord'u her zamanki gibi açın. |
| 🎙️ **Mesaj ve ses** | Sunucular, mesajlar, görseller ve sesli odalar çalışır. |
| 🧭 **Kendini ayarlar** | İnternetinizde çalışan bağlantı yöntemini kendisi bulur ve gerekirse değiştirir. |
| 🌙 **Görünmeden çalışır** | "Windows açılınca başlat" ile bilgisayar açılınca kendiliğinden başlar; pencereyi kapatınca arka planda devam eder. |
| 📶 **Sorunu söyler** | İnternet koparsa ya da Discord'a bağlanılamazsa pencerede ve Windows bildiriminde açıkça yazar. |
| 📊 **Son 30 dakika** | Ayrıntılar sayfasında kurulan bağlantılar dakika dakika görünür. |
| 🩺 **Kendini denetler** | Kayıtlar → "Sorun kontrolü": otomatik başlatma, dosyalar, antivirüs ve benzer programlar tek ekranda. Sonuç yalnızca sizin ekranınızda görünür. |
| 🔄 **Güncel kalır** | Yeni sürümü kendisi indirir ve imzasını doğrular; siz onaylayınca kurulur. |

## Kurulum

1. **[Son sürümü indirin](https://github.com/forza333c-lgtm/veyro/releases/latest)** (`VEYRO-Kurulum-….exe`).
2. Kurulumu çalıştırın. Ağ sürücüsü için yönetici izni istenir; kurulumdaki "her seferinde izin sorma" seçeneği açık kalırsa bir daha sorulmaz.
3. Masaüstündeki **VEYRO** simgesine tıklayın, sonra Discord'u açın.

> 64 bit Windows 10 veya 11 gerekir. Eski VEYRO kuruluysa kurulum onu kaldırıp yerine geçer.

## Ne yapar, neye dokunur?

**Hesap ve veriler**
- Discord hesabınıza giriş yapmaz, şifre ya da token istemez.
- Mesajlarınızı ve hesap verilerinizi okumaz. Discord trafiği şifrelidir; VEYRO yalnızca bağlantının hangi Discord sunucusuna gittiğini (alan adını) görür.
- VEYRO'nun geliştiricisine veya herhangi bir istatistik/analiz hizmetine veri göndermez.

**Ağ trafiği**
- Bilgisayardaki programların şifreli bağlantılarının (HTTPS) ilk paketi ve DNS sorguları VEYRO'dan geçer. VEYRO bunlardan yalnızca Discord'a ait olanları değiştirir; diğerlerini değiştirmeden iletir ve kaydetmez. Ayrıca Discord'un sesli bağlantı kurulum paketleri ve Discord sunucularına giden QUIC paketleri işlenir. Bunların dışındaki trafik (ör. oyun trafiği) VEYRO'dan geçmez.
- Discord adları, doğru adreslere ulaşmak için şifreli DNS ile (Cloudflare 1.1.1.1 / 1.0.0.1, Google 8.8.8.8) çözülür. Bu sunuculara yalnızca Discord alan adları sorulur; her DNS sorgusunda olduğu gibi sorguyu yapan IP adresini görürler.
- Çalışan bağlantı yöntemini bulmak için zaman zaman discord.com'a deneme bağlantıları açar.
- **Güncellemeler:** Açılıştan 30 saniye sonra ve 12 saatte bir bu sayfanın Releases bölümünden küçük bir sürüm bilgisi dosyası indirir. Yeni sürüm varsa kurulum dosyasını indirir ve geliştiricinin imzasıyla (RSA-3072) doğrular; imzası tutmayan veya daha eski bir sürüm kurulmaz. Kurulum yalnızca siz onaylarsanız yapılır. GitHub bu sırada, her sitede olduğu gibi, IP adresinizi görür; başka bilgi gönderilmez.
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

Sorun modem ya da Wi-Fi bağlantısındadır, VEYRO'da değil. İnternet gelince Discord kendiliğinden bağlanır; 1 dakikadan uzun sürerse ve geri gelince Windows bildirimi gelir.
</details>

<details>
<summary><b>Bilgisayar açılınca VEYRO açılmadı mı?</b></summary>

"Windows açılınca başlat" açıksa VEYRO pencere açmadan başlar; bağlantı hazır olunca "VEYRO çalışıyor" bildirimi gelir. Pencereyi görmek için bildirime ya da masaüstündeki VEYRO simgesine tıklayın; isterseniz "Bildirim alanında simge" seçeneğini açın.
</details>

<details>
<summary><b>Sorun nasıl bildirilir?</b></summary>

VEYRO'da <b>Kayıtlar → Masaüstüne kaydet</b>'e basın; masaüstüne gelen <code>VEYRO-kayitlar-….zip</code> dosyasını <a href="https://github.com/forza333c-lgtm/veyro/issues">Issues</a> sayfasında yeni bir kayıt açıp ekleyin. Paket; Windows sürümünü, VEYRO'nun durumunu, kayıtları ve ayarları içerir ve kullanıcı adınızı, bilgisayar adınızı ve IP adresinizi içermeyecek şekilde hazırlanır. Göndermeden önce açıp içine bakabilirsiniz. Issues sayfası herkese açıktır: oraya eklenen dosyayı herkes görebilir.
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
