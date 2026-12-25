using System;
using System.ComponentModel;

namespace FrameTempo;

internal sealed class GameListItem : INotifyPropertyChanged
{
    private const string GlobalTitle = "All games";

    public GameListItem(string game, LimitSettings settings)
    {
        Game = game;
        Settings = settings;
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Game { get; }
    public LimitSettings Settings { get; private set; }
    public bool IsGlobal => Game == RtssProfiles.Global;

    public string Title =>
        IsGlobal ? GlobalTitle
        : Game.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? Game.Substring(0, Game.Length - 4)
        : Game;

    public string Summary => Settings.Fps > 0 ? $"{Settings.Fps:0.###} FPS" : "No limit";

    public bool IsRunning { get; private set; }

    public void MarkRunning(bool isRunning)
    {
        if (IsRunning == isRunning) return;
        IsRunning = isRunning;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsRunning)));
    }

    public void Update(LimitSettings settings)
    {
        Settings = settings;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Summary)));
    }
}
