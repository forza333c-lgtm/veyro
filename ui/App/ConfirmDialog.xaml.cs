using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace Veyro;

/// <summary>Dark, rounded question box in VEYRO's look. <c>cancelText == null</c> shows a single button.</summary>
public partial class ConfirmDialog : Window
{
    private ConfirmDialog() => InitializeComponent();

    /// <param name="destructive">Final actions (e.g. "Tamamen kapat"): a calm, deep tone instead of the bright accent.</param>
    public static bool Ask(Window? owner, string title, string message, string okText, string? cancelText, bool destructive = false)
    {
        var d = new ConfirmDialog();
        d.TitleText.Text = title;
        d.MessageText.Text = message;
        d.OkButton.Content = okText;
        if (destructive)
        {
            d.OkButton.Background = new SolidColorBrush(Color.FromRgb(0x5E, 0x27, 0x34));
            d.OkButton.Foreground = new SolidColorBrush(Color.FromRgb(0xF2, 0xE6, 0xE9));
        }
        if (cancelText == null) d.CancelButton.Visibility = Visibility.Collapsed;
        else d.CancelButton.Content = cancelText;
        if (owner != null && owner.IsVisible) d.Owner = owner;
        else d.WindowStartupLocation = WindowStartupLocation.CenterScreen;
        d.Loaded += (_, _) =>
        {
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            d.Card.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(180)));
            d.CardScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.94, 1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
            d.CardScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.94, 1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
        };
        return d.ShowDialog() == true;
    }

    private void Ok_Click(object sender, RoutedEventArgs e) => DialogResult = true;
    private void Cancel_Click(object sender, RoutedEventArgs e) => DialogResult = false;
}
