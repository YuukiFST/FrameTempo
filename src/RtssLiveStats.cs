using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Text;

namespace FrameTempo;

/// <param name="EntryOffset">Posição do jogo na memória compartilhada.</param>
/// <param name="WorkMs">Trabalho do jogo no último quadro; null quando o driver não informa.</param>
/// <param name="FrametimesMs">Do quadro mais antigo ao mais recente.</param>
internal sealed record LiveGame(string Executable, uint ProcessId, long EntryOffset, double Fps, double? WorkMs, double[] FrametimesMs);

/// <summary>Lê a memória compartilhada do RTSS (RTSSSharedMemory.h do SDK, formato v2.5 em diante).</summary>
internal static class RtssLiveStats
{
    private const uint Signature = 0x52545353; // 'RTSS'
    private const uint MinimumVersion = 0x00020005;
    private const int NameOffset = 4, NameLength = 260;
    private const int Time0Offset = 268, Time1Offset = 272, FramesOffset = 276;
    private const int FrametimesOffset = 924, FrametimeCount = 1024, FrametimePositionOffset = 5020;
    private const int StaleAfterMs = 2500;
    private static MemoryMappedViewAccessor? _view;
    private static readonly uint OwnProcessId = (uint)Process.GetCurrentProcess().Id;

    /// <returns>Os programas 3D que apresentaram quadros há pouco; vazio com o RTSS fechado.</returns>
    public static IReadOnlyList<LiveGame> Read()
    {
        var games = new List<LiveGame>();
        try
        {
            // Mapear de novo a cada leitura custaria uma falta de página por programa.
            _view ??= MemoryMappedFile.OpenExisting("RTSSSharedMemoryV2", MemoryMappedFileRights.Read)
                .CreateViewAccessor(0, 0, MemoryMappedFileAccess.Read);
            var view = _view;
            if (view.ReadUInt32(0) != Signature || view.ReadUInt32(4) < MinimumVersion) return games;
            var entrySize = view.ReadUInt32(8);
            var firstEntry = view.ReadUInt32(12);
            var entryCount = view.ReadUInt32(16);
            for (uint i = 0; i < entryCount; i++)
                if (ReadEntry(view, firstEntry + (long)i * entrySize) is { } game && game.ProcessId != OwnProcessId) games.Add(game);
        }
        catch (FileNotFoundException)
        {
            // O mapeamento só existe enquanto o RTSS está aberto.
        }
        return games;
    }

    private static LiveGame? ReadEntry(MemoryMappedViewAccessor view, long entry)
    {
        var processId = view.ReadUInt32(entry);
        var start = view.ReadUInt32(entry + Time0Offset);
        var end = view.ReadUInt32(entry + Time1Offset);
        var elapsed = unchecked(end - start);
        var age = unchecked(Environment.TickCount - (int)end);
        if (processId == 0 || start == 0 || elapsed == 0 || age > StaleAfterMs) return null;

        var name = new byte[NameLength];
        view.ReadArray(entry + NameOffset, name, 0, name.Length);
        var path = Encoding.Default.GetString(name, 0, Math.Max(0, Array.IndexOf(name, (byte)0)));

        var ring = new uint[FrametimeCount];
        view.ReadArray(entry + FrametimesOffset, ring, 0, ring.Length);
        var oldest = view.ReadUInt32(entry + FrametimePositionOffset);
        var frametimes = new List<double>(FrametimeCount);
        for (uint i = 0; i < FrametimeCount; i++)
        {
            var microseconds = ring[(oldest + i) % FrametimeCount];
            if (microseconds != 0) frametimes.Add(microseconds / 1000.0);
        }

        var fps = 1000.0 * view.ReadUInt32(entry + FramesOffset) / elapsed;
        return new LiveGame(Path.GetFileName(path), processId, entry, fps, FrameWorkProbe.ReadWorkMs(view, entry), frametimes.ToArray());
    }
}
