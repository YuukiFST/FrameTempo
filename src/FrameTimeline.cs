using System;
using System.Globalization;
using System.Windows;
using System.Windows.Media;

namespace FrameTempo;

/// <summary>Um quadro do começo ao fim: a espera, a leitura do input, o trabalho do jogo e a folga até a entrega.</summary>
internal sealed class FrameTimeline : FrameworkElement
{
    private const double BarTop = 24, BarHeight = 20, LabelTop = 50, Gap = 2, WorkSmoothing = 0.2;
    private static readonly Typeface Font = new("Segoe UI");

    private LimitSettings? _settings;
    private double? _workMs;

    /// <param name="workMs">null quando o jogo não está aberto ou não informa o próprio trabalho.</param>
    public void Show(LimitSettings settings, double? workMs)
    {
        _workMs = workMs is { } now && _workMs is { } before ? before + (now - before) * WorkSmoothing : workMs;
        _settings = settings;
        InvalidateVisual();
    }

    protected override Size MeasureOverride(Size available) => new(0, LabelTop + 18);

    protected override void OnRender(DrawingContext drawing)
    {
        if (_settings is not { CanCutLatency: true } settings || ActualWidth <= 0) return;
        var frameMs = settings.TargetMs;
        var waitMs = frameMs * settings.LatencyCut / 100;
        var workMs = Math.Min(_workMs ?? 0, frameMs - waitMs);
        double X(double ms) => ms / frameMs * ActualWidth;

        Segment(drawing, "Waits", 0, X(waitMs), waitMs, "Border", "Muted");
        Segment(drawing, "Game works", X(waitMs), X(waitMs + workMs), workMs, "Accent", "Foreground");
        Segment(drawing, _workMs is null ? "Game works, then holds the frame" : "Holds", X(waitMs + workMs), ActualWidth, frameMs - waitMs - workMs, "Border", "Muted");

        // O input é lido onde a espera termina: é dali que a latência conta.
        var input = Math.Max(1, X(waitMs));
        drawing.DrawRectangle(Brush("Foreground"), null, new Rect(input - 1, BarTop - 6, 2, BarHeight + 12));
        var reads = Text("Reads your input", "Foreground");
        drawing.DrawText(reads, new Point(Math.Max(0, Math.Min(input - 1, ActualWidth - reads.Width - 110)), 0));
        var shown = Text("Frame out", "Foreground");
        drawing.DrawText(shown, new Point(ActualWidth - shown.Width, 0));
    }

    private void Segment(DrawingContext drawing, string name, double from, double to, double ms, string fill, string ink)
    {
        var width = to - from - Gap;
        if (width <= 0) return;
        drawing.DrawRoundedRectangle(Brush(fill), null, new Rect(from, BarTop, width, BarHeight), 3, 3);
        var label = Text($"{name} {ms:0.0} ms", ink);
        if (label.Width > width) label = Text($"{ms:0.0} ms", ink);
        if (label.Width <= width) drawing.DrawText(label, new Point(from, LabelTop));
    }

    private Brush Brush(string key) => (Brush)FindResource(key);

    private FormattedText Text(string text, string ink) =>
        new(text, CultureInfo.CurrentCulture, FlowDirection.LeftToRight, Font, 13, Brush(ink), VisualTreeHelper.GetDpi(this).PixelsPerDip);
}
