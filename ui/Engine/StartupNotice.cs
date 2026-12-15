using System.Windows.Threading;
using Veyro.Engine;

namespace Veyro;

/// <summary>
/// When VEYRO starts with Windows (--background) no window opens, and people thought it had not started at all. This shows
/// one Windows notification once the connection is ready ("VEYRO çalışıyor"); a click on it opens the window. Read-only:
/// it only waits for the status the window would show and never asks the engine to do anything.
/// </summary>
internal static class StartupNotice
{
    private static readonly TimeSpan GiveUp = TimeSpan.FromSeconds(90);

    public static void Start(App app)
    {
        var started = DateTime.Now;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        timer.Tick += (_, _) =>
        {
            try
            {
                if (RustEngine.Conflict == 2)
                {
                    timer.Stop();
                    Notices.Show(app, "VEYRO bekliyor", "GoodbyeDPI açık olduğu için VEYRO bekliyor. GoodbyeDPI kapanınca kendiliğinden başlar.");
                    return;
                }
                bool ready = app.Service?.IsActive == true;
                bool late = DateTime.Now - started > GiveUp;
                if (!ready && !late) return;
                timer.Stop();
                if (ready)
                    Notices.Show(app, "VEYRO çalışıyor", "Windows ile birlikte açıldı, Discord bağlantısı hazır. Pencereyi açmak için tıklayın.");
                else if (app.ProtectionWanted)
                    Notices.Show(app, "VEYRO açıldı", "Discord bağlantısı henüz hazırlanamadı. Ayrıntılar için tıklayın.");
            }
            catch { timer.Stop(); }
        };
        timer.Start();
    }
}
