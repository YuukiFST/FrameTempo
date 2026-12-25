using System;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Threading;

namespace FrameTempo;

/// <summary>
/// Mantém a menor latência do jogo em primeiro plano, sem ação do usuário. Fora de foco o jogo muda de ritmo,
/// então a medição para, e o que ela aprendeu é gravado ali.
/// </summary>
internal sealed class AutoTuner
{
    private static readonly TimeSpan IdleInterval = TimeSpan.FromSeconds(1), SamplingInterval = TimeSpan.FromMilliseconds(15);
    private const double DecisionSeconds = 0.5;
    /// <summary>Um quadro assim é um carregamento, e a troca do corte some dentro dele.</summary>
    private const double LoadingMs = 100;

    private readonly DispatcherTimer _timer = new(DispatcherPriority.Background) { Interval = IdleInterval };
    private readonly Stopwatch _clock = Stopwatch.StartNew();
    private readonly Func<string, LimitSettings?> _settingsOf;
    private readonly Action<string, int> _apply;
    private LatencyTuning _tuning = new();
    private FrameWorkProbe? _probe;
    private LiveGame? _game;
    private double _nextDecision;

    /// <param name="settingsOf">Os ajustes de um jogo da lista; null para os que não estão nela.</param>
    /// <param name="apply">Grava o novo corte do jogo.</param>
    public AutoTuner(Func<string, LimitSettings?> settingsOf, Action<string, int> apply)
    {
        _settingsOf = settingsOf;
        _apply = apply;
        _timer.Tick += (_, _) => Tick();
    }

    public void Start() => _timer.Start();

    private void Tick()
    {
        if (_game is null)
        {
            Attach();
            return;
        }

        var now = _clock.Elapsed.TotalSeconds;
        var workMs = _probe!.ReadNewFrameMs();
        if (workMs is { } work) _tuning.Observe(now, work);
        var isLoading = workMs > LoadingMs;
        if (now < _nextDecision && !isLoading) return;
        _nextDecision = now + DecisionSeconds;

        var isPlaying = ForegroundProcessId() == _game.ProcessId;
        if (_settingsOf(_game.Executable) is { CanCutLatency: true } settings)
        {
            var cut = isPlaying && !isLoading
                ? _tuning.DecideWhilePlaying(now, settings.TargetMs, settings.LatencyCut)
                : _tuning.DecideUnnoticed(now, settings.TargetMs, settings.LatencyCut);
            if (cut is { } chosen) _apply(_game.Executable, chosen);
        }
        else isPlaying = false;
        if (!isPlaying) Detach();
    }

    private void Attach()
    {
        var foreground = ForegroundProcessId();
        var game = RtssLiveStats.Read().FirstOrDefault(live => live.ProcessId == foreground);
        if (game is null || _settingsOf(game.Executable) is not { CanCutLatency: true }) return;
        _probe = new FrameWorkProbe(game);
        _game = game;
        _tuning = new LatencyTuning();
        _timer.Interval = SamplingInterval;
    }

    private void Detach()
    {
        _probe?.Dispose();
        _probe = null;
        _game = null;
        _timer.Interval = IdleInterval;
    }

    private static uint ForegroundProcessId()
    {
        GetWindowThreadProcessId(GetForegroundWindow(), out var processId);
        return processId;
    }

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
}
