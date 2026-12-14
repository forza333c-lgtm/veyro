using System.Windows.Threading;
using Forms = System.Windows.Forms;

namespace Veyro.Engine;

/// <summary>
/// Shows the engine's own notification ("paused because the original VEYRO was opened"). Same way as ConnectionAlerts:
/// through the tray icon when it is on, otherwise through a temporary one that is removed again.
/// </summary>
internal static class Notices
{
    public static void Start(App app)
    {
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        timer.Tick += (_, _) => { try { if (RustEngine.Notice() is { Length: 2 } n) Show(app, n[0], n[1]); } catch { } };
        timer.Start();
    }

    internal static void Show(App app, string title, string text)
    {
        if (app.Tray != null) { app.Tray.ShowBalloon(title, text); return; }
        var icon = new Forms.NotifyIcon { Icon = System.Drawing.Icon.ExtractAssociatedIcon(Forms.Application.ExecutablePath), Text = "VEYRO", Visible = true };
        icon.BalloonTipClicked += (_, _) => app.ShowMain();
        icon.ShowBalloonTip(10_000, title, text, Forms.ToolTipIcon.Info);
        var end = new DispatcherTimer { Interval = TimeSpan.FromSeconds(20) };
        end.Tick += (_, _) => { end.Stop(); icon.Visible = false; icon.Dispose(); };
        end.Start();
    }
}
