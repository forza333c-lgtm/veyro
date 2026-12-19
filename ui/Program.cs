using System.Windows;
using Veyro.Engine;

namespace Veyro;

// Opens the original VEYRO window on top of the Rust engine (veyro_engine.dll). Command line, single instance, administrator
// rights, conflict checks and every network decision live in the engine (engine/crates/veyro-engine/src/startup.rs).
internal static class Program
{
    /// <summary>Author's signature (also in the file properties). Name only, nothing else.</summary>
    internal const string Signature = "© 2026 Shadow";

    private const string ShowEventName = @"Local\VEYRO-RS.Show";
    private const string ExitEventName = @"Global\VEYRO-RS.Exit";

    [STAThread]
    private static int Main(string[] args)
    {
        try { RustEngine.CheckVersion(); }
        catch (Exception ex)
        {
            if (args.Contains("--background"))
            {
                Diagnose.RecordLoadFailure();
                return 1;
            }
            MessageBox.Show("VEYRO motoru (veyro_engine.dll) yüklenemedi. VEYRO'yu yeniden kurun.\n\n" + ex.GetBaseException().Message,
                            "VEYRO", MessageBoxButton.OK, MessageBoxImage.Warning);
            return 1;
        }

        if (args.Contains("--demo-splash")) // plays only the opening animation (no admin, no network change)
        {
            var demo = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            demo.Startup += (_, _) => { var s = new SplashWindow(); s.Show(); s.FinishWhen(() => true, () => demo.Shutdown()); };
            return demo.Run();
        }
        if (args.Contains("--demo")) // window only: the engine is never started (no admin, no driver, no settings written)
        {
            using var none1 = new EventWaitHandle(false, EventResetMode.AutoReset);
            using var none2 = new EventWaitHandle(false, EventResetMode.AutoReset);
            return new App(new Options(), false, none1, none2).Run();
        }

        int rc = RustEngine.Main(args);
        if (rc != RustEngine.OpenUi) return rc;

        // The engine is already starting; it created these events and keeps them alive for the life of the process.
        using var showEvent = EventWaitHandle.OpenExisting(ShowEventName);
        using var exitEvent = EventWaitHandle.OpenExisting(ExitEventName);
        bool background = args.Contains("--background");
        var app = new App(new Options(), background, showEvent, exitEvent);
        Notices.Start(app);
        ConnectionHistory.Start(); // chart data: reads the status counters only
        InternetWatch.Start();     // "İnternet yok" status + notification: reads Windows' own internet state only
        if (background) StartupNotice.Start(app); // started with Windows: say once that VEYRO is running
        Updater.Start(app);        // signed updates from the official GitHub releases; installs only after the user says yes
        int code = app.Run();
        SystemIntegration.AutoStart.Finish();
        return code;
    }
}
