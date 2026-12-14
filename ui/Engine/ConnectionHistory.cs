using Veyro.Engine;

namespace Veyro;

/// <summary>
/// Last 30 minutes of Discord connections, one bucket per minute, for the chart. READ-ONLY: every 15 s it reads the
/// counters the engine already keeps (the same status the window shows) and remembers the differences. It never asks the
/// engine to do anything, adds no packet work and runs even while the window is closed, so the chart is full when opened.
/// </summary>
internal static class ConnectionHistory
{
    public const int Minutes = 30;
    private static readonly object Gate = new();
    private static readonly Dictionary<long, (int Ok, int Retried)> Buckets = new();
    private static long _answered = -1, _failed = -1;
    private static Timer? _timer;

    public static void Start() => _timer ??= new Timer(_ => { try { Sample(); } catch { } }, null, TimeSpan.FromSeconds(2), TimeSpan.FromSeconds(15));

    private static long MinuteOf(DateTime t) => t.Ticks / TimeSpan.TicksPerMinute;

    private static void Sample()
    {
        var kv = RustEngine.Status();
        long Get(string k) => long.TryParse(kv.FirstOrDefault(p => p.Key == k).Value, out long v) ? v : 0;
        bool running = kv.Any(p => p.Key == "answered");
        long answered = Get("answered"), failed = Get("resets") + Get("unanswered");
        Add(DateTime.Now, running, answered, failed);
    }

    /// <summary>Separate from <see cref="Sample"/> so the arithmetic can be checked without the engine.</summary>
    internal static void Add(DateTime now, bool running, long answered, long failed)
    {
        lock (Gate)
        {
            if (!running) { _answered = _failed = -1; return; }   // paused: a new engine starts counting from 0
            // First reading, or the engine was restarted (counters went back): only remember where we are.
            if (_answered < 0 || answered < _answered || failed < _failed) { _answered = answered; _failed = failed; return; }
            int ok = (int)(answered - _answered), bad = (int)(failed - _failed);
            _answered = answered; _failed = failed;
            if (ok == 0 && bad == 0) return;
            long m = MinuteOf(now);
            Buckets.TryGetValue(m, out var b);
            Buckets[m] = (b.Ok + ok, b.Retried + bad);
            foreach (long old in Buckets.Keys.Where(k => k <= m - Minutes - 1).ToList()) Buckets.Remove(old);
        }
    }

    /// <summary>Per minute, oldest first; the last entry is the current minute.</summary>
    public static (int Ok, int Retried)[] Last(DateTime now)
    {
        lock (Gate)
        {
            long m = MinuteOf(now);
            return Enumerable.Range(0, Minutes + 1).Select(i => Buckets.TryGetValue(m - Minutes + i, out var b) ? b : (0, 0)).ToArray();
        }
    }
}
