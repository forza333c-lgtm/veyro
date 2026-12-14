using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace Veyro;

/// <summary>
/// Opening animation (~2.1 s, at most ~4.4): the three pieces of the VEYRO mark are drawn as fine lines, slide together and
/// fill, one light passes over them while the name appears letter by letter; the line completes when VEYRO is ready.
/// Purely visual: it only reads the readiness callback it is given and never starts, delays or changes the engine.
/// </summary>
public partial class SplashWindow : Window
{
    private const int MinShowMs = 1700, MaxShowMs = 4000;
    private readonly DateTime _shownAt = DateTime.Now;

    public SplashWindow()
    {
        InitializeComponent();
        Loaded += (_, _) => Play();
    }

    private static readonly IEasingFunction Out = new CubicEase { EasingMode = EasingMode.EaseOut };
    private static readonly IEasingFunction Settle = new QuinticEase { EasingMode = EasingMode.EaseOut };
    private static readonly IEasingFunction InOut = new SineEase { EasingMode = EasingMode.EaseInOut };

    private static DoubleAnimation A(double from, double to, int ms, int delay = 0, IEasingFunction? ease = null) =>
        new(from, to, TimeSpan.FromMilliseconds(ms)) { BeginTime = TimeSpan.FromMilliseconds(delay), EasingFunction = ease ?? Out };

    private void Play()
    {
        Root.BeginAnimation(OpacityProperty, A(0, 1, 240));
        RootScale.BeginAnimation(ScaleTransform.ScaleXProperty, A(0.975, 1, 480, 0, Settle));
        RootScale.BeginAnimation(ScaleTransform.ScaleYProperty, A(0.975, 1, 480, 0, Settle));
        LightA.BeginAnimation(OpacityProperty, A(0, 1, 900));
        LightB.BeginAnimation(OpacityProperty, A(0, 1, 900, 200));
        LightAX.BeginAnimation(TranslateTransform.XProperty, A(-30, 40, MaxShowMs, 0, InOut));
        LightBX.BeginAnimation(TranslateTransform.XProperty, A(30, -40, MaxShowMs, 0, InOut));

        // 1) outlines draw themselves   2) the pieces slide into them and fill
        Piece(LineLeft, FillLeft, LeftY, 60, 70);
        Piece(LineMiddle, FillMiddle, MiddleY, 0, -80);
        Piece(LineRight, FillRight, RightY, 120, 70);

        // 3) one light over the finished mark, the glow stays
        Glow.BeginAnimation(OpacityProperty, A(0, 0.55, 700, 620));
        Shine.BeginAnimation(OpacityProperty, A(0, 1, 120, 860));
        ShineX.BeginAnimation(TranslateTransform.XProperty, A(-260, 430, 620, 880, InOut));

        for (int i = 0; i < Letters.Children.Count; i++)
        {
            var letter = (TextBlock)Letters.Children[i];
            var y = new TranslateTransform();
            letter.RenderTransform = y;
            letter.BeginAnimation(OpacityProperty, A(0, 1, 380, 520 + i * 60));
            y.BeginAnimation(TranslateTransform.YProperty, A(12, 0, 560, 520 + i * 60, Settle));
        }
        Subtitle.BeginAnimation(OpacityProperty, A(0, 1, 420, 900));
        Line.BeginAnimation(OpacityProperty, A(0, 1, 300, 700));
        FillScale.BeginAnimation(ScaleTransform.ScaleXProperty, A(0, 0.72, 1300, 720));
    }

    private static void Piece(Shape line, Shape fill, TranslateTransform move, int delay, double from)
    {
        line.BeginAnimation(Shape.StrokeDashOffsetProperty, A(250, 0, 620, delay, InOut));
        line.BeginAnimation(OpacityProperty, A(1, 0, 320, 620 + delay));
        fill.BeginAnimation(OpacityProperty, A(0, 1, 360, 360 + delay));
        move.BeginAnimation(TranslateTransform.YProperty, A(from, 0, 640, 360 + delay, Settle));
    }

    /// <summary>
    /// Closes when <paramref name="ready"/> is true (min 1.7 s, max 4 s after showing), then calls <paramref name="done"/>.
    /// <paramref name="ready"/> is only read, never waited on.
    /// </summary>
    public void FinishWhen(Func<bool> ready, Action done)
    {
        var t = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(50) };
        t.Tick += (_, _) =>
        {
            double el = (DateTime.Now - _shownAt).TotalMilliseconds;
            if (el < MinShowMs || (!ready() && el < MaxShowMs)) return;
            t.Stop();
            FillScale.BeginAnimation(ScaleTransform.ScaleXProperty, A(FillScale.ScaleX, 1, 200));
            Glow.BeginAnimation(OpacityProperty, A(Glow.Opacity, 0.9, 200));
            var fade = A(1, 0, 220, 200, new CubicEase { EasingMode = EasingMode.EaseIn });
            fade.Completed += (_, _) => { done(); Close(); };
            Root.BeginAnimation(OpacityProperty, fade);
        };
        t.Start();
    }
}
