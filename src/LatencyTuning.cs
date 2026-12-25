using System;
using System.Collections.Generic;
using System.Linq;

namespace FrameTempo;

/// <summary>
/// Decide quanto da espera pode vir antes do input, a partir do trabalho real de cada quadro.
/// Aplicar uma mudança custa um quadro de uns 40 ms, porque o RTSS relê o perfil dentro do jogo. Por isso só a primeira
/// escolha e uma cena que já atrasa os quadros mudam o corte durante a partida; o resto espera um momento despercebido.
/// </summary>
internal sealed class LatencyTuning
{
    private const double HistorySeconds = 300, RecentSeconds = 3, FirstDecisionSeconds = 4;
    private const double SafetyMs = 0.1;
    /// <summary>Poucos segundos têm poucos quadros, e um pico isolado cairia no p99: percentil menor, com mais margem.</summary>
    private const double RecentPercentile = 0.97, RecentMargin = 1.1, HistoryPercentile = 0.99, HistoryMargin = 1.03;
    private const double LateShare = 0.04;
    private const int SmallestUsefulChange = 4, MinimumRecent = 60, MinimumHistory = 3000;

    private readonly Queue<(double At, double WorkMs)> _history = new(), _recent = new();
    private double _firstAt = double.NaN, _changedAt = double.NegativeInfinity;

    public void Observe(double now, double workMs)
    {
        if (double.IsNaN(_firstAt)) _firstAt = now;
        Keep(_history, now, workMs, HistorySeconds);
        Keep(_recent, now, workMs, RecentSeconds);
    }

    private static void Keep(Queue<(double At, double WorkMs)> samples, double now, double workMs, double seconds)
    {
        samples.Enqueue((now, workMs));
        while (samples.Peek().At < now - seconds) samples.Dequeue();
    }

    /// <returns>O corte que vale a pena aplicar com o jogo em uso, ou null.</returns>
    public int? DecideWhilePlaying(double now, double targetMs, int current)
    {
        if (now - _firstAt < FirstDecisionSeconds || now - _changedAt < RecentSeconds) return null;
        var recent = _recent.Select(sample => sample.WorkMs).ToArray();
        if (recent.Length < MinimumRecent) return null;

        var isFirstChoice = current == 0 && double.IsNegativeInfinity(_changedAt);
        var budgetMs = targetMs * (1 - current / 100.0);
        var isLate = current > 0 && recent.Count(work => work > budgetMs) >= recent.Length * LateShare;
        if (!isFirstChoice && !isLate) return null;

        var wanted = CutFor(recent, RecentPercentile, RecentMargin, targetMs);
        if (isLate) wanted = Math.Min(current - 1, wanted);
        else if (wanted < SmallestUsefulChange) return null;
        _changedAt = now;
        return wanted;
    }

    /// <returns>O corte ideal para tudo que foi jogado, quando o jogador não veria a troca; null para manter.</returns>
    public int? DecideUnnoticed(double now, double targetMs, int current)
    {
        if (_history.Count < MinimumHistory || now - _changedAt < RecentSeconds) return null;
        var wanted = CutFor(_history.Select(sample => sample.WorkMs), HistoryPercentile, HistoryMargin, targetMs);
        if (Math.Abs(wanted - current) < SmallestUsefulChange) return null;
        _changedAt = now;
        return wanted;
    }

    private static int CutFor(IEnumerable<double> workMs, double percentile, double margin, double targetMs)
    {
        var sorted = workMs.OrderBy(work => work).ToArray();
        var slowMs = sorted[(int)(sorted.Length * percentile)] * margin + SafetyMs;
        var spare = (int)Math.Floor(100 * (1 - slowMs / targetMs));
        return Math.Max(0, Math.Min(LimitSettings.MaximumLatencyCut, spare));
    }
}
