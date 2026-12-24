using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;

namespace FrameTempo;

/// <summary>
/// Guarda o último FPS de cada jogo, porque no RTSS desligar o limite é gravar 0 e o número se perde.
/// </summary>
internal sealed class RememberedLimits
{
    private readonly string _path = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "FrameTempo", "limits.txt");
    private readonly Dictionary<string, double> _limits = new(StringComparer.OrdinalIgnoreCase);

    public RememberedLimits()
    {
        if (!File.Exists(_path)) return;
        foreach (var line in File.ReadAllLines(_path))
        {
            var separator = line.LastIndexOf('=');
            if (separator < 0) continue;
            if (double.TryParse(line.Substring(separator + 1), NumberStyles.Float, CultureInfo.InvariantCulture, out var fps))
                _limits[line.Substring(0, separator)] = fps;
        }
    }

    public double? Find(string game) => _limits.TryGetValue(game, out var fps) ? fps : null;

    public void Remember(string game, double fps)
    {
        if (Find(game) == fps) return;
        _limits[game] = fps;
        Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
        File.WriteAllLines(_path, _limits.Select(l => $"{l.Key}={l.Value.ToString(CultureInfo.InvariantCulture)}"));
    }
}
