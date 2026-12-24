using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Threading;
using Microsoft.Win32;

namespace FrameTempo;

public partial class MainWindow : Window
{
    private const double MinimumFps = 1, MaximumFps = 1000;
    private const string RtssDownloadPage = "https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/";

    private static readonly (LimiterMode Mode, string Label, string Description)[] ModeOptions =
    {
        (LimiterMode.FrontEdgeSync, "Precise", "Every frame leaves exactly on time. Best choice for most games."),
        (LimiterMode.Async, "Async", "Lowest latency, but frames leave at uneven times. RTSS default."),
        (LimiterMode.BackEdgeSync, "Back edge sync", "Similar to Async. Try it when Precise does not work well in a game."),
        (LimiterMode.Reflex, "NVIDIA Reflex", "Limits through Reflex. Requires an NVIDIA card and a supported game."),
    };

    private readonly RememberedLimits _remembered = new();
    private static readonly TimeSpan LiveInterval = TimeSpan.FromMilliseconds(200), WaitingInterval = TimeSpan.FromSeconds(1);
    private readonly DispatcherTimer _liveTimer = new() { Interval = WaitingInterval };
    private readonly DispatcherTimer _latencyCommit = new() { Interval = TimeSpan.FromMilliseconds(300) };
    private readonly double _refreshRate = ReadRefreshRate();
    private Action? _restoreAfterTuning;
    private RtssProfiles? _profiles;
    private Action? _noticeAction;

    public MainWindow()
    {
        InitializeComponent();
        BuildPresets();
        BuildModes();
        SourceInitialized += (_, _) => UseDarkTitleBar();
        Loaded += (_, _) => Connect();
        Activated += (_, _) => ReloadGames();
        _liveTimer.Tick += (_, _) => ShowLiveStats();
        _latencyCommit.Tick += (_, _) => CommitLatencyCut();
        StateChanged += (_, _) => _liveTimer.IsEnabled = _profiles is not null && WindowState != WindowState.Minimized;
        Closing += (_, _) =>
        {
            CommitLatencyCut();
            _restoreAfterTuning?.Invoke();
        };
    }

    private GameListItem? Selected => Games.SelectedItem as GameListItem;

    private void Connect()
    {
        var installation = RtssInstallation.Find();
        if (installation is null)
        {
            Editor.Visibility = Visibility.Hidden;
            AddGame.IsEnabled = AddRunning.IsEnabled = Filter.IsEnabled = false;
            ShowNotice("Install RivaTuner Statistics Server, then reopen FrameTempo. It does the actual limiting.",
                "Download RTSS", () => Process.Start(RtssDownloadPage)?.Dispose());
            return;
        }

        _profiles = new RtssProfiles(installation);
        ReloadGames();
        Games.SelectedIndex = 0;
        if (!RtssInstallation.IsRunning()) installation.Start();
        WarnAboutFramepacer();
        _liveTimer.Start();
    }

    private void WarnAboutFramepacer()
    {
        var running = Process.GetProcessesByName("framepacer");
        foreach (var process in running) process.Dispose();
        if (running.Length > 0)
            ShowNotice("Close framepacer. Two limiters in the same game interfere with each other.", "Got it", HideNotice);
    }

    /// <summary>Relê os perfis do disco, já que o próprio RTSS também pode alterá-los.</summary>
    private void ReloadGames(string? select = null)
    {
        if (_profiles is null || _restoreAfterTuning is not null) return;
        CommitLatencyCut();
        select ??= Selected?.Game;
        var items = new[] { RtssProfiles.Global }.Concat(_profiles.ListGames())
            .Select(game => new GameListItem(game, _profiles.Read(game)))
            .ToList();
        Games.ItemsSource = items;
        CollectionViewSource.GetDefaultView(items).Filter = MatchesFilter;
        Games.SelectedItem = items.FirstOrDefault(i => SameGame(i.Game, select)) ?? items[0];
    }

    private bool MatchesFilter(object item) =>
        ((GameListItem)item).Title.IndexOf(Filter.Text.Trim(), StringComparison.CurrentCultureIgnoreCase) >= 0;

    private void OnFilterChanged(object sender, TextChangedEventArgs e)
    {
        if (Games.ItemsSource is not null) CollectionViewSource.GetDefaultView(Games.ItemsSource).Refresh();
    }

    private void OnGameSelected(object sender, SelectionChangedEventArgs e)
    {
        Editor.Visibility = Selected is null ? Visibility.Hidden : Visibility.Visible;
        _latencyCommit.Stop();
        if (Selected is not { } item) return;
        GameTitle.Text = item.Title;
        GlobalHint.Visibility = item.IsGlobal ? Visibility.Visible : Visibility.Collapsed;
        RemoveGame.Visibility = item.IsGlobal ? Visibility.Collapsed : Visibility.Visible;
        ShowSettings(item);
        ShowLiveStats();
    }

    private void ShowSettings(GameListItem item)
    {
        var isLimited = item.Settings.Fps > 0;
        LimitEnabled.IsChecked = isLimited;
        FpsInput.IsEnabled = Presets.IsEnabled = isLimited;
        FpsInput.Text = FormatFps(isLimited ? item.Settings.Fps : LastLimitOf(item.Game));
        FpsError.Visibility = Visibility.Collapsed;
        foreach (RadioButton option in Modes.Children)
            option.IsChecked = (LimiterMode)option.Tag == item.Settings.Mode;
        ModeDescription.Text = ModeOptions.FirstOrDefault(o => o.Mode == item.Settings.Mode).Description;
        LatencyRow.Visibility = isLimited && item.Settings.Mode == LimiterMode.FrontEdgeSync ? Visibility.Visible : Visibility.Collapsed;
        LatencyCut.Value = item.Settings.LatencyCut;
        DescribeLatency(item.Settings);
    }

    private double LastLimitOf(string game) => _remembered.Find(game) ?? _refreshRate;

    private void Apply(GameListItem item, LimitSettings settings)
    {
        if (settings != item.Settings)
        {
            _profiles!.Write(item.Game, settings);
            item.Update(settings);
        }
        if (settings.Fps > 0) _remembered.Remember(item.Game, settings.Fps);
        ShowSettings(item);
    }

    private int ChosenLatencyCut => (int)Math.Round(LatencyCut.Value);

    private void DescribeLatency(LimitSettings settings)
    {
        LatencyValue.Text = $"{ChosenLatencyCut}%";
        if (settings.Fps <= 0) return;
        var remaining = 1 - ChosenLatencyCut / 100.0;
        LatencyDescription.Text = ChosenLatencyCut == 0
            ? $"About {settings.TargetMs:0.0} ms from input to frame. Open the game and use Auto-tune to lower it."
            : $"About {settings.TargetMs * remaining:0.0} ms from input to frame. The game must be able to reach {settings.Fps / remaining:0} FPS without a limit.";
    }

    private void OnLatencyCutMoved(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (Selected is not { } item) return;
        DescribeLatency(item.Settings);
        _latencyCommit.Stop();
        if (ChosenLatencyCut != item.Settings.LatencyCut) _latencyCommit.Start();
    }

    /// <summary>Grava só quando o controle para, porque cada gravação faz o RTSS recarregar o perfil dentro do jogo.</summary>
    private void CommitLatencyCut()
    {
        if (!_latencyCommit.IsEnabled) return;
        _latencyCommit.Stop();
        if (Selected is { } item) Apply(item, item.Settings with { LatencyCut = ChosenLatencyCut });
    }

    private async void OnAutoTune(object sender, RoutedEventArgs e)
    {
        if (Selected is not { IsGlobal: false } item) return;
        _latencyCommit.Stop();
        var original = item.Settings;
        var tuned = original;
        _restoreAfterTuning = () => _profiles!.Write(item.Game, tuned);
        IsEnabled = false;
        ShowNotice("Measuring with the limit off for 5 seconds. Keep playing.", "", HideNotice);
        try
        {
            _profiles!.Write(item.Game, original with { Fps = 0 });
            await Task.Delay(LatencyTuning.Duration);
            var live = RtssLiveStats.Read().FirstOrDefault(game => SameGame(game.Executable, item.Game));
            if (live is not null) tuned = original with { LatencyCut = LatencyTuning.Choose(live.FrametimesMs, original.TargetMs) };
            ShowNotice(live is null ? "The game closed before the measurement ended. Nothing changed."
                : tuned.LatencyCut == 0 ? $"The game has no spare speed above {FormatFps(original.Fps)} FPS here. Lower the FPS limit to lower latency."
                : $"Latency cut set to {tuned.LatencyCut}%. Run Auto-tune in a heavy scene for the safest value.", "Got it", HideNotice);
        }
        finally
        {
            _restoreAfterTuning();
            _restoreAfterTuning = null;
            item.Update(tuned);
            IsEnabled = true;
            if (Selected == item) ShowSettings(item);
        }
    }

    private void OnLimitToggled(object sender, RoutedEventArgs e)
    {
        var isLimited = LimitEnabled.IsChecked == true;
        if (Selected is not { } item || isLimited == item.Settings.Fps > 0) return;
        Apply(item, item.Settings with { Fps = isLimited ? LastLimitOf(item.Game) : 0 });
    }

    private void OnFpsKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter) CommitFps();
    }

    private void OnFpsCommitted(object sender, KeyboardFocusChangedEventArgs e) => CommitFps();

    private void CommitFps()
    {
        if (Selected is not { Settings.Fps: > 0 } item) return;
        if (ParseFps(FpsInput.Text) is not { } fps)
        {
            FpsError.Text = $"Enter a number from {MinimumFps} to {MaximumFps}. The limit is still {FormatFps(item.Settings.Fps)} FPS.";
            FpsError.Visibility = Visibility.Visible;
            return;
        }
        Apply(item, item.Settings with { Fps = fps });
    }

    private static double? ParseFps(string text)
    {
        var normalized = text.Trim().Replace(',', '.');
        if (!double.TryParse(normalized, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out var fps)) return null;
        return fps is >= MinimumFps and <= MaximumFps ? Math.Round(fps, 3) : null;
    }

    private static string FormatFps(double fps) => fps.ToString("0.###", CultureInfo.CurrentCulture);

    private void BuildPresets()
    {
        foreach (var fps in new[] { 30, 60, 120, _refreshRate }.Distinct().OrderBy(fps => fps))
        {
            var preset = new Button { Content = FormatFps(fps), Margin = new Thickness(8, 0, 0, 0) };
            AutomationProperties.SetName(preset, $"Limit to {FormatFps(fps)} FPS");
            if (fps == _refreshRate) preset.ToolTip = "Your monitor's refresh rate";
            preset.Click += (_, _) =>
            {
                if (Selected is { } item) Apply(item, item.Settings with { Fps = fps });
            };
            Presets.Children.Add(preset);
        }
    }

    private void BuildModes()
    {
        foreach (var (mode, label, _) in ModeOptions)
        {
            var option = new RadioButton { Content = label, Tag = mode, GroupName = "Mode", Style = (Style)FindResource("ModeOption") };
            option.Checked += (_, _) =>
            {
                if (Selected is { } item && item.Settings.Mode != mode) Apply(item, item.Settings with { Mode = mode });
            };
            Modes.Children.Add(option);
        }
    }

    private void OnAddGame(object sender, RoutedEventArgs e)
    {
        var dialog = new OpenFileDialog { Title = "Choose the game executable", Filter = "Games (*.exe)|*.exe" };
        if (dialog.ShowDialog(this) == true) AddToList(Path.GetFileName(dialog.FileName));
    }

    private void OnAddRunning(object sender, RoutedEventArgs e)
    {
        var listed = Games.ItemsSource.Cast<GameListItem>().Select(item => item.Game);
        var candidates = RtssLiveStats.Read().Select(game => game.Executable)
            .Except(listed, StringComparer.OrdinalIgnoreCase)
            .ToList();
        var menu = new ContextMenu { PlacementTarget = AddRunning };
        foreach (var executable in candidates)
        {
            var entry = new MenuItem { Header = new TextBlock { Text = executable } };
            entry.Click += (_, _) => AddToList(executable);
            menu.Items.Add(entry);
        }
        if (candidates.Count == 0)
            menu.Items.Add(new MenuItem { Header = "No new games running. Start the game and try again.", IsEnabled = false });
        menu.IsOpen = true;
    }

    private void AddToList(string game)
    {
        Filter.Clear();
        var isListed = Games.ItemsSource.Cast<GameListItem>().Any(item => SameGame(item.Game, game));
        if (!isListed)
        {
            var current = _profiles!.Read(game);
            _profiles.Write(game, new LimitSettings(current.Fps > 0 ? current.Fps : LastLimitOf(game), LimiterMode.FrontEdgeSync, 0));
        }
        ReloadGames(game);
        Games.ScrollIntoView(Games.SelectedItem);
    }

    private void OnRemoveGame(object sender, RoutedEventArgs e)
    {
        if (Selected is not { IsGlobal: false } item) return;
        var backup = _profiles!.Delete(item.Game);
        ReloadGames(RtssProfiles.Global);
        ShowNotice($"{item.Title} was removed and now follows the “All games” limit.", "Undo", () =>
        {
            _profiles.Restore(item.Game, backup);
            ReloadGames(item.Game);
            HideNotice();
        });
    }

    private void ShowLiveStats()
    {
        if (Selected is not { } item) return;
        // Programas de desktop também aparecem no RTSS, a poucos FPS; o jogo é o que mais desenha.
        var running = RtssLiveStats.Read().OrderByDescending(game => game.Fps);
        var live = running.FirstOrDefault(game => item.IsGlobal ? !IsListed(game) : SameGame(game.Executable, item.Game));
        AutoTune.IsEnabled = !item.IsGlobal && live is not null;
        AutoTune.ToolTip = item.IsGlobal ? "Auto-tune works on one game at a time. Add the game to the list." : live is null ? "Start the game first." : null;
        _liveTimer.Interval = live is null ? WaitingInterval : LiveInterval;
        if (live is null)
        {
            LiveFps.Text = item.IsGlobal ? "No other game running" : "Game not running";
            LiveDetails.Text = "";
            Graph.Show(Array.Empty<double>(), 0);
            return;
        }
        LiveFps.Text = $"{live.Fps:0} FPS";
        LiveDetails.Text = live.FrametimesMs.Length == 0 ? "" : $"{live.FrametimesMs.Last():0.0} ms per frame";
        var isBehind = item.Settings.LatencyCut > 0 && item.Settings.Fps > 0 && live.Fps < item.Settings.Fps * 0.97;
        if (isBehind) LiveDetails.Text = "Below the limit. Lower the latency cut.";
        LiveDetails.Foreground = (System.Windows.Media.Brush)FindResource(isBehind ? "Warning" : "Muted");
        if (item.IsGlobal) LiveDetails.Text = $"{live.Executable}  {LiveDetails.Text}";
        Graph.Show(live.FrametimesMs, item.Settings.TargetMs);
    }

    private bool IsListed(LiveGame game) =>
        Games.ItemsSource.Cast<GameListItem>().Any(item => SameGame(item.Game, game.Executable));

    private static bool SameGame(string? left, string? right) => string.Equals(left, right, StringComparison.OrdinalIgnoreCase);

    private void ShowNotice(string text, string action, Action onAction)
    {
        NoticeText.Text = text;
        NoticeAction.Content = action;
        NoticeAction.Visibility = action.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        _noticeAction = onAction;
        Notice.Visibility = Visibility.Visible;
    }

    private void HideNotice() => Notice.Visibility = Visibility.Collapsed;

    private void OnNoticeAction(object sender, RoutedEventArgs e) => _noticeAction?.Invoke();

    private static double ReadRefreshRate()
    {
        var mode = new DisplayMode { Size = (ushort)Marshal.SizeOf<DisplayMode>() };
        const int currentSettings = -1;
        return EnumDisplaySettingsW(null, currentSettings, ref mode) && mode.Frequency > 1 ? mode.Frequency : 60;
    }

    private void UseDarkTitleBar()
    {
        const int useImmersiveDarkMode = 20;
        var enabled = 1;
        DwmSetWindowAttribute(new WindowInteropHelper(this).Handle, useImmersiveDarkMode, ref enabled, sizeof(int));
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool EnumDisplaySettingsW(string? device, int mode, ref DisplayMode settings);

    /// <summary>DEVMODEW, com só os campos usados nomeados.</summary>
    [StructLayout(LayoutKind.Explicit, Size = 220)]
    private struct DisplayMode
    {
        [FieldOffset(68)] public ushort Size;
        [FieldOffset(184)] public uint Frequency;
    }
}
