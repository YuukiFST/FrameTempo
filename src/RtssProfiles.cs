using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;

namespace FrameTempo;

/// <summary>Valores na ordem do seletor "Framerate limiter mode" do RTSS.</summary>
internal enum LimiterMode { Async = 0, FrontEdgeSync = 1, BackEdgeSync = 2, Reflex = 3 }

/// <param name="Fps">0 significa sem limite.</param>
/// <param name="LatencyCut">
/// Porcentagem do quadro esperada antes de o jogo ler o input, em vez de depois. Só vale em <see cref="LimiterMode.FrontEdgeSync"/>.
/// </param>
internal sealed record LimitSettings(double Fps, LimiterMode Mode, int LatencyCut)
{
    public const int MaximumLatencyCut = 90;
    public double TargetMs => Fps > 0 ? 1000 / Fps : 0;
    public bool CanCutLatency => Fps > 0 && Mode == LimiterMode.FrontEdgeSync;

    /// <summary>Troca o limite mantendo o tempo que o jogo tem para montar o quadro.</summary>
    public LimitSettings WithFps(double fps)
    {
        if (Fps <= 0 || fps <= 0) return this with { Fps = fps };
        var cut = (int)Math.Floor(100 - (100 - LatencyCut) * fps / Fps);
        return this with { Fps = fps, LatencyCut = LatencyCut == 0 ? 0 : Math.Max(0, Math.Min(MaximumLatencyCut, cut)) };
    }
}

/// <summary>
/// Lê e grava limites pela API de perfis exportada por RTSSHooks64.dll.
/// Um jogo é o nome do executável; o perfil global é a string vazia.
/// </summary>
internal sealed class RtssProfiles
{
    public const string Global = "";
    private const uint FractionalDenominator = 1000;
    private const uint UpdateSettingsMessage = 0x8000 + 100;

    private const string FramerateSection = "Framerate";
    private const string LatencyCutKey = "PreemptiveWaitThreshold";

    /// <summary>
    /// Espera do limitador medida em .perf: dorme até 500 us antes do alvo e só então gira a CPU.
    /// O padrão do RTSS gira por até 2000 us, com a mesma precisão.
    /// </summary>
    private static readonly (string Key, int Value)[] PreciseWait =
        { ("PassiveWaitLimit", 250), ("ActiveWaitLimit", 500), ("PassiveWaitThreshold", 100) };

    private static readonly HashSet<string> EncoderSettings =
        new(StringComparer.OrdinalIgnoreCase) { "SaveMedia", "QSV", "VCE", "NVENC", "VCEAMF" };

    private readonly string _directory;
    private readonly ProfileCall _load, _save, _delete;
    private readonly PropertyCall _get, _set;
    private readonly UpdateCall _update;

    public RtssProfiles(RtssInstallation installation)
    {
        _directory = installation.ProfilesDirectory;
        var library = LoadLibraryW(installation.HooksLibrary);
        if (library == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        _load = Export<ProfileCall>(library, "LoadProfile");
        _save = Export<ProfileCall>(library, "SaveProfile");
        _delete = Export<ProfileCall>(library, "DeleteProfile");
        _get = Export<PropertyCall>(library, "GetProfileProperty");
        _set = Export<PropertyCall>(library, "SetProfileProperty");
        _update = Export<UpdateCall>(library, "UpdateProfiles");
    }

    public IReadOnlyList<string> ListGames() =>
        Directory.EnumerateFiles(_directory, "*.cfg")
            .Select(path => Path.GetFileNameWithoutExtension(path))
            .Where(name => !EncoderSettings.Contains(name))
            .OrderBy(name => name, StringComparer.CurrentCultureIgnoreCase)
            .ToList();

    public LimitSettings Read(string game)
    {
        _load(game);
        return new LimitSettings(
            (double)Get("FramerateLimit") / Math.Max(1, Get("FramerateLimitDenominator")),
            (LimiterMode)Get("SyncLimiter"),
            GetPrivateProfileIntW(FramerateSection, LatencyCutKey, 0, PathOf(game)));
    }

    public void Write(string game, LimitSettings settings)
    {
        _load(game);
        var isWhole = settings.Fps == Math.Floor(settings.Fps);
        var denominator = isWhole ? 1 : FractionalDenominator;
        // O RTSS recusa um limite acima de denominador * 1000, então o denominador vai primeiro.
        Set("FramerateLimitDenominator", denominator);
        Set("FramerateLimit", (uint)Math.Round(settings.Fps * denominator));
        Set("SyncLimiter", (uint)settings.Mode);
        if (game != Global && Get("AppDetectionLevel") == 0) Set("AppDetectionLevel", 1);
        _save(game);
        WriteWaitTuning(PathOf(game), settings);
        NotifyRtss();
    }

    public void WriteLatencyCut(string game, int cut)
    {
        WriteKey(PathOf(game), LatencyCutKey, cut > 0 ? cut : null);
        NotifyRtss();
    }

    /// <returns>O conteúdo do perfil apagado, para <see cref="Restore"/>.</returns>
    public byte[] Delete(string game)
    {
        var backup = File.ReadAllBytes(PathOf(game));
        _delete(game);
        NotifyRtss();
        return backup;
    }

    public void Restore(string game, byte[] backup)
    {
        File.WriteAllBytes(PathOf(game), backup);
        NotifyRtss();
    }

    /// <summary>Chaves que a API de perfis não expõe; sem elas, o RTSS volta ao próprio padrão.</summary>
    private static void WriteWaitTuning(string path, LimitSettings settings)
    {
        var isPrecise = settings.Mode == LimiterMode.FrontEdgeSync;
        foreach (var (key, value) in PreciseWait) WriteKey(path, key, isPrecise ? value : null);
        WriteKey(path, LatencyCutKey, isPrecise && settings.LatencyCut > 0 ? settings.LatencyCut : null);
    }

    private static void WriteKey(string path, string key, int? value)
    {
        if (!WritePrivateProfileStringW(FramerateSection, key, value?.ToString(CultureInfo.InvariantCulture), path))
            throw new Win32Exception(Marshal.GetLastWin32Error());
    }

    private string PathOf(string game) => Path.Combine(_directory, game == Global ? "Global" : game + ".cfg");

    private uint Get(string property)
    {
        uint value = 0;
        if (_get(property, ref value, sizeof(uint)) == 0)
            throw new InvalidOperationException($"RTSS does not recognize the property {property}.");
        return value;
    }

    private void Set(string property, uint value)
    {
        _set(property, ref value, sizeof(uint));
        if (Get(property) != value)
            throw new InvalidOperationException($"RTSS rejected {property} = {value}.");
    }

    private void NotifyRtss()
    {
        _update();
        var window = FindWindowW(null, "RTSS");
        if (window == IntPtr.Zero) window = FindWindowW(null, "RivaTuner Statistics Server");
        if (window != IntPtr.Zero) PostMessageW(window, UpdateSettingsMessage, IntPtr.Zero, IntPtr.Zero);
    }

    private static T Export<T>(IntPtr library, string name) where T : Delegate
    {
        var address = GetProcAddress(library, name);
        if (address == IntPtr.Zero) throw new EntryPointNotFoundException($"RTSSHooks64.dll does not export {name}.");
        return Marshal.GetDelegateForFunctionPointer<T>(address);
    }

    [UnmanagedFunctionPointer(CallingConvention.Cdecl, CharSet = CharSet.Ansi)]
    private delegate void ProfileCall(string profile);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl, CharSet = CharSet.Ansi)]
    private delegate int PropertyCall(string property, ref uint value, uint size);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void UpdateCall();

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadLibraryW(string path);

    [DllImport("kernel32.dll", CharSet = CharSet.Ansi, SetLastError = true)]
    private static extern IntPtr GetProcAddress(IntPtr library, string name);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetPrivateProfileIntW(string section, string key, int fallback, string path);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool WritePrivateProfileStringW(string section, string key, string? value, string path);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowW(string? className, string title);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
