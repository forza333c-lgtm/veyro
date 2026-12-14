# VEYRO — geliştirici notu

VEYRO iki parçadan oluşur: Windows penceresi (WPF) ve ağ motoru (`veyro_engine.dll`, Rust).

| Klasör | İçerik |
|---|---|
| `engine/` | Ağ motoru. |
| `ui/` | Pencere ve motorla bağlantısı. |
| `native/` | WinDivert 2.2.2 x64 (resmî paket). |
| `installer/`, `build/` | Kurulum paketi ve derleme. |
| `third_party/` | WinDivert kaynak kodu ve lisans bildirimleri. |

## Derleme
```
powershell -ExecutionPolicy Bypass -File build\build.ps1       # derleme
powershell -ExecutionPolicy Bypass -File build\installer.ps1   # + kurulum paketi
```
Araçlar: Rust `stable-x86_64-pc-windows-gnu`, .NET SDK 8, Inno Setup 6.

Kendi derlediğiniz sürümler resmî değildir ve dağıtılamaz; ayrıntılar [LISANS.txt](../LISANS.txt) dosyasındadır.
