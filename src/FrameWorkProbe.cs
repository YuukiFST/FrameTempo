using System;
using System.IO.MemoryMappedFiles;

namespace FrameTempo;

/// <summary>
/// Lê do RTSS quanto o jogo trabalhou no último quadro, do início da simulação até o Present, sem a espera do limitador.
/// O RTSS obtém esses marcadores do driver da NVIDIA; em outras placas os campos ficam zerados, e antes do formato v2.21 não existem.
/// </summary>
internal sealed class FrameWorkProbe : IDisposable
{
    private const int VersionOffset = 4;
    private const uint MinimumVersion = 0x00020015;
    private const int SimulationStartOffset = 0x2418, PresentStartOffset = 0x2438;

    private readonly MemoryMappedFile _mapping = MemoryMappedFile.OpenExisting("RTSSSharedMemoryV2", MemoryMappedFileRights.Read);
    private readonly MemoryMappedViewAccessor _view;
    private readonly long _entry;
    private readonly uint _processId;
    private ulong _lastStart;

    public FrameWorkProbe(LiveGame game)
    {
        _view = _mapping.CreateViewAccessor(0, 0, MemoryMappedFileAccess.Read);
        _entry = game.EntryOffset;
        _processId = game.ProcessId;
    }

    /// <returns>null quando ainda não há um quadro novo.</returns>
    public double? ReadNewFrameMs()
    {
        if (_view.ReadUInt32(VersionOffset) < MinimumVersion) return null;
        var start = _view.ReadUInt64(_entry + SimulationStartOffset);
        if (start == _lastStart || _view.ReadUInt32(_entry) != _processId) return null;
        _lastStart = start;
        return ReadWorkMs(_view, _entry);
    }

    public static double? ReadWorkMs(MemoryMappedViewAccessor view, long entry)
    {
        if (view.ReadUInt32(VersionOffset) < MinimumVersion) return null;
        var start = view.ReadUInt64(entry + SimulationStartOffset);
        var present = view.ReadUInt64(entry + PresentStartOffset);
        var isTorn = start != view.ReadUInt64(entry + SimulationStartOffset);
        return isTorn || start == 0 || present <= start ? null : (present - start) / 1000.0;
    }

    public void Dispose()
    {
        _view.Dispose();
        _mapping.Dispose();
    }
}
