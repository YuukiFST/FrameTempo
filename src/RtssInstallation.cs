using System.Diagnostics;
using System.IO;
using Microsoft.Win32;

namespace FrameTempo;

/// <summary>Localiza o RivaTuner Statistics Server instalado e o mantém aberto.</summary>
internal sealed class RtssInstallation
{
    private RtssInstallation(string directory) => Directory = directory;

    public string Directory { get; }
    public string HooksLibrary => Path.Combine(Directory, "RTSSHooks64.dll");
    public string ProfilesDirectory => Path.Combine(Directory, "Profiles");
    private string Executable => Path.Combine(Directory, "RTSS.exe");

    public static RtssInstallation? Find()
    {
        using var machine = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry32);
        using var key = machine.OpenSubKey(@"SOFTWARE\Unwinder\RTSS");
        if (key?.GetValue("InstallDir") is not string directory) return null;
        var installation = new RtssInstallation(directory);
        return File.Exists(installation.Executable) && File.Exists(installation.HooksLibrary) ? installation : null;
    }

    public static bool IsRunning()
    {
        var processes = Process.GetProcessesByName("RTSS");
        foreach (var process in processes) process.Dispose();
        return processes.Length > 0;
    }

    public void Start() =>
        Process.Start(new ProcessStartInfo(Executable) { WorkingDirectory = Directory, UseShellExecute = true })?.Dispose();
}
