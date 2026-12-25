using System;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Media;

namespace FrameTempo;

/// <summary>Linha de frametime em ms, com a escala partindo de zero e uma guia no alvo do limite.</summary>
internal sealed class FrametimeGraph : FrameworkElement
{
    private const int VisibleFrames = 300;
    private const double LabelWidth = 52;
    private static readonly Pen Line = Frozen(Color.FromRgb(0x4C, 0xC3, 0x8A), 1.5, null);
    private static readonly Pen Target = Frozen(Color.FromRgb(0x6B, 0x6F, 0x76), 1, new DashStyle(new double[] { 4, 4 }, 0));
    private static readonly Pen Axis = Frozen(Color.FromRgb(0x26, 0x28, 0x2C), 1, null);
    private static readonly Brush Text = new SolidColorBrush(Color.FromRgb(0x9A, 0x9F, 0xA8));

    private double[] _frametimes = Array.Empty<double>();
    private double _targetMs;

    public void Show(double[] frametimesMs, double targetMs)
    {
        _frametimes = frametimesMs.Skip(Math.Max(0, frametimesMs.Length - VisibleFrames)).ToArray();
        _targetMs = targetMs;
        InvalidateVisual();
    }

    protected override void OnRender(DrawingContext drawing)
    {
        var width = ActualWidth - LabelWidth;
        var height = ActualHeight - 1;
        if (width <= 0 || height <= 0) return;
        drawing.DrawLine(Axis, new Point(0, height), new Point(width, height));
        if (_frametimes.Length < 2)
        {
            Label(drawing, "Start the game to see its frames here.", -8, height / 2);
            return;
        }

        // Um engasgo isolado sai pelo topo em vez de achatar o resto da linha.
        var sorted = _frametimes.OrderBy(ms => ms).ToArray();
        var scale = Math.Max(sorted[(int)(sorted.Length * 0.98)], _targetMs) * 1.5;
        double Y(double ms) => height - Math.Min(1, ms / scale) * height;

        if (_targetMs > 0)
        {
            drawing.DrawLine(Target, new Point(0, Y(_targetMs)), new Point(width, Y(_targetMs)));
            Label(drawing, $"{_targetMs:0.0} ms", width, Y(_targetMs));
        }
        else Label(drawing, $"{scale:0.0} ms", width, 0);

        var line = new StreamGeometry();
        using (var path = line.Open())
        {
            var step = width / (VisibleFrames - 1);
            var left = width - step * (_frametimes.Length - 1);
            path.BeginFigure(new Point(left, Y(_frametimes[0])), false, false);
            for (var i = 1; i < _frametimes.Length; i++)
                path.LineTo(new Point(left + step * i, Y(_frametimes[i])), true, true);
        }
        line.Freeze();
        drawing.DrawGeometry(null, Line, line);
    }

    private void Label(DrawingContext drawing, string label, double x, double y)
    {
        var text = new FormattedText(label, CultureInfo.CurrentCulture, FlowDirection.LeftToRight,
            new Typeface("Segoe UI"), 12, Text, VisualTreeHelper.GetDpi(this).PixelsPerDip);
        drawing.DrawText(text, new Point(x + 8, Math.Max(0, y - text.Height / 2)));
    }

    private static Pen Frozen(Color color, double thickness, DashStyle? dash)
    {
        var pen = new Pen(new SolidColorBrush(color), thickness) { DashStyle = dash ?? DashStyles.Solid };
        pen.Freeze();
        return pen;
    }
}
