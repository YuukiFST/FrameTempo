using System;
using System.Collections.Generic;
using System.Linq;

namespace FrameTempo;

/// <summary>
/// Escolhe quanto da espera pode vir antes do input. Sem limite, o tempo de quadro é o trabalho real do jogo;
/// o que sobra até o alvo é a folga.
/// </summary>
internal static class LatencyTuning
{
    public static readonly TimeSpan Duration = TimeSpan.FromSeconds(5);
    private static readonly double MeasuredMs = Duration.TotalMilliseconds - 1000;
    private const double SafetyMargin = 1.05;

    public static int Choose(IReadOnlyList<double> frametimesMs, double targetMs)
    {
        // O histórico ainda pode conter quadros de quando o limite estava ligado, no início.
        double total = 0;
        var unlimited = frametimesMs.Reverse().TakeWhile(ms => (total += ms) < MeasuredMs).OrderBy(ms => ms).ToArray();
        if (unlimited.Length == 0) return 0;
        var slowMs = unlimited[(int)(unlimited.Length * 0.99)] * SafetyMargin;
        var spare = (int)Math.Floor(100 * (1 - slowMs / targetMs));
        return Math.Max(0, Math.Min(LimitSettings.MaximumLatencyCut, spare));
    }
}
