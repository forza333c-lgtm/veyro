using Forms = System.Windows.Forms;

namespace Veyro;

/// <summary>Optional notification-area icon (off by default: VEYRO then runs fully invisible).</summary>
internal sealed class TrayIcon : IDisposable
{
    private readonly Forms.NotifyIcon _icon;

    public TrayIcon(App app)
    {
        var menu = new Forms.ContextMenuStrip();
        menu.Items.Add("VEYRO'yu aç", null, (_, _) => app.ShowMain());
        var toggle = new Forms.ToolStripMenuItem();
        menu.Items.Add(toggle);
        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Tamamen kapat", null, (_, _) => app.ExitApp());
        menu.Opening += (_, _) =>
        {
            toggle.Text = app.ProtectionWanted ? "Duraklat" : "Başlat";
        };
        toggle.Click += (_, _) => app.ToggleProtection();

        _icon = new Forms.NotifyIcon
        {
            Icon = System.Drawing.Icon.ExtractAssociatedIcon(Forms.Application.ExecutablePath),
            Text = "VEYRO",
            ContextMenuStrip = menu,
            Visible = true,
        };
        _icon.BalloonTipClicked += (_, _) => app.ShowMain();
        _icon.MouseClick += (_, e) => { if (e.Button == Forms.MouseButtons.Left) app.ShowMain(); };
    }

    public void ShowBalloon(string title, string text) => _icon.ShowBalloonTip(10_000, title, text, Forms.ToolTipIcon.Warning);

    public void Dispose()
    {
        _icon.Visible = false;
        _icon.Dispose();
    }
}
