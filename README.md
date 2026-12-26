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

> **İndirmeden önce**  
> Bazı bilgisayarlarda Microsoft Defender veya başka bir antivirüs VEYRO’yu karantinaya alabilir. Böyle bir uyarı görürseniz kurulumu durdurun ve korumayı açık tutun. Defender’ın hangi dosyayı işaretlediğini **Windows Güvenliği → Virüs ve tehdit koruması → Koruma geçmişi** bölümünden görebilirsiniz. [Uyarının adını bize iletebilirsiniz](https://github.com/forza333c-lgtm/veyro/issues/new). Kişisel dosya yollarını paylaşmayın.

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

## Bağlantı ve gizlilik

VEYRO, Discord’a bağlanmanıza yardımcı olmak için ağ trafiğinin belirli bölümlerini işler. Discord hesabınıza giriş yapmaz, mesajlarınızı okumaz ve geliştiriciye kullanım istatistiği göndermez.

Kurulumda [WinDivert](https://reqrypt.org/windivert.html) ağ sürücüsü için yönetici izni gerekir. VEYRO, Windows’un DNS ve güvenlik duvarı ayarlarını değiştirmez.

<details>
<summary><b>Ağ trafiği, yerel kayıtlar ve Windows’ta yapılan işlemler</b></summary>

- **Bağlantılar.** VEYRO, diğer uygulamaların bazı bağlantı paketlerini ve DNS sorgularını da inceler. Discord’a ait olmayan HTTPS ve DNS trafiğini değiştirmeden iletir. Discord bağlantıları için sesli oda kurulum paketlerini ve belirli QUIC paketlerini de işler.
- **Alan adları.** Discord adreslerini çözmek için Cloudflare ve Google’ın şifreli DNS hizmetlerini kullanır. Bu hizmetler sorguyu yapan IP adresini görür. VEYRO, bağlantı yöntemini kontrol etmek için zaman zaman discord.com’a bağlanır.
- **Güncellemeler.** VEYRO açılışta ve çalışırken 12 saatte bir GitHub’daki sürüm bilgisini denetler. GitHub, IP adresinizi ve güncelleme isteğini görür. VEYRO, imzalı sürüm bilgisini ve indirilen dosyanın bütünlüğünü doğrular. Kurulum için onayınızı bekler.
- **Kayıtlar.** Uygulama durumu, saatler, Discord sunucu adları ve ayarlar `%LOCALAPPDATA%\VEYRO-RS` klasöründe tutulur. Sorun kontrolü sonuçları yerel olarak gösterilir.
- **Windows.** WinDivert sürücü hizmeti olarak yüklenir. Otomatik başlatma ve her açılışta izin sormama seçenekleri Windows Görev Zamanlayıcı’yı kullanır. Kaldırma işlemi ve sürücüyle ilgili ayrıntılar [kurulum bilgilendirmesinde](installer/BILGI.txt) yer alır.

</details>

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
