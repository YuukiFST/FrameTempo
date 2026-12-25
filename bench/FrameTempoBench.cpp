// Synthetic game to compare limiters: reads the "input", simulates work, draws the readings panel and presents.
// Usage: FrameTempoBench.exe [--fullscreen] [--seconds N --out frames.csv]
//      [--scenario uniform|drift|gpu|step|saturated] [--seed N] [--warmup N]      The keys are listed at the bottom of the window.
#define NOMINMAX
#include "PresentTrace.h"
#include "FrameStats.h"
#include "Screen.h"
#include "Workload.h"
#include <cstdio>
#include <cwchar>
#include <dwmapi.h>
#include <intrin.h>
#pragma comment(lib, "dwmapi.lib")
#pragma comment(lib, "user32.lib")
#pragma comment(lib, "shell32.lib")

static bool resized, toggleFullscreen, restart;
static Scenario scenario = Scenario::Uniform;

static LRESULT CALLBACK WndProc(HWND window, UINT message, WPARAM w, LPARAM l) {
    switch (message) {
    case WM_DESTROY: PostQuitMessage(0); return 0;
    case WM_SIZE: if (w != SIZE_MINIMIZED) resized = true; return 0;
    case WM_KEYDOWN:
        if (w == VK_ESCAPE) DestroyWindow(window);
        if (w == VK_F11) toggleFullscreen = true;
        if (w >= '1' && w <= '5') { scenario = static_cast<Scenario>(w - '1'); restart = true; }
        if (w == 'R') restart = true;
        return 0;
    }
    return DefWindowProcW(window, message, w, l);
}

static void SetFullscreen(HWND window, bool full) {
    SetWindowLongPtrW(window, GWL_STYLE, WS_VISIBLE | (full ? WS_POPUP : WS_OVERLAPPEDWINDOW));
    MONITORINFO monitor{ sizeof(monitor) }; GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &monitor);
    const RECT& r = monitor.rcMonitor;
    if (full) SetWindowPos(window, nullptr, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOZORDER);
    else SetWindowPos(window, nullptr, r.left + 80, r.top + 80, 1100, 680, SWP_FRAMECHANGED | SWP_NOZORDER);
}

static double CpuSeconds() {
    FILETIME created, exited, kernel, user; GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user);
    auto seconds = [](FILETIME t) { return ((unsigned long long)t.dwHighDateTime << 32 | t.dwLowDateTime) / 1e7; };
    return seconds(kernel) + seconds(user);
}

// The Windows CPU clock counts in 15.6 ms ticks and is off by dozens of points on a periodic load; cycles are exact.
static unsigned long long CpuCycles() { ULONG64 cycles = 0; QueryProcessCycleTime(GetCurrentProcess(), &cycles); return cycles; }

extern "C" BOOL WINAPI K32GetProcessMemoryInfo(HANDLE, void*, DWORD);
static double PrivateMb() {
    struct { DWORD size, faults; SIZE_T peakWorking, working, a, b, c, d, pagefile, peakPagefile, privateUsage; } counters{ sizeof(counters) };
    K32GetProcessMemoryInfo(GetCurrentProcess(), &counters, sizeof(counters));
    return counters.privateUsage / 1048576.0;
}

// RTSS gets into every game, even without limiting, so framepacer takes precedence when present.
static const wchar_t* LimiterName() {
    if (GetModuleHandleW(L"framepacer.dll")) return L"framepacer";
    if (GetModuleHandleW(L"FrameTempoEngine64.dll")) return L"FrameTempo engine";
    if (!GetModuleHandleW(L"RTSSHooks64.dll")) return L"None detected";
    return FindWindowW(nullptr, L"FrameTempo") ? L"FrameTempo on RTSS" : L"RTSS";
}

static const wchar_t* LoadName() {
    static const wchar_t* const names[] = { L"Random", L"Drifting", L"GPU", L"Menu, then heavy", L"GPU at its limit" };
    return names[static_cast<int>(scenario)];
}

static int RefreshRate(HWND window) {
    MONITORINFOEXW monitor{}; monitor.cbSize = sizeof(monitor);
    GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &monitor);
    DEVMODEW mode{}; mode.dmSize = sizeof(mode);
    return EnumDisplaySettingsW(monitor.szDevice, ENUM_CURRENT_SETTINGS, &mode) ? static_cast<int>(mode.dmDisplayFrequency) : 0;
}

int APIENTRY wWinMain(HINSTANCE instance, HINSTANCE, LPWSTR, int) {
    double seconds = 0, warmup = 0; unsigned seed = 42; const wchar_t* output = nullptr; bool full = false;
    for (int i = 1; i < __argc; i++) {
        if (!wcscmp(__wargv[i], L"--fullscreen")) full = true;
        else if (!wcscmp(__wargv[i], L"--seconds") && i + 1 < __argc) seconds = _wtof(__wargv[++i]);
        else if (!wcscmp(__wargv[i], L"--out") && i + 1 < __argc) output = __wargv[++i];
        else if (!wcscmp(__wargv[i], L"--warmup") && i + 1 < __argc) warmup = _wtof(__wargv[++i]);
        else if (!wcscmp(__wargv[i], L"--seed") && i + 1 < __argc) seed = static_cast<unsigned>(_wtoi(__wargv[++i]));
        else if (!wcscmp(__wargv[i], L"--scenario") && i + 1 < __argc) {
            const wchar_t* name = __wargv[++i];
            if (!wcscmp(name, L"drift")) scenario = Scenario::Drift;
            else if (!wcscmp(name, L"gpu")) scenario = Scenario::Gpu;
            else if (!wcscmp(name, L"step")) scenario = Scenario::Step;
            else if (!wcscmp(name, L"saturated")) scenario = Scenario::Saturated;
            else if (wcscmp(name, L"uniform")) { MessageBoxW(nullptr, L"Unknown scenario. Use uniform, drift, gpu, step or saturated.", L"FrameTempo Bench", MB_ICONERROR); return 1; }
        }
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    WNDCLASSW wc{}; wc.lpfnWndProc = WndProc; wc.hInstance = instance; wc.lpszClassName = L"FrameTempoBench"; wc.hIcon = LoadIconW(instance, MAKEINTRESOURCEW(1)); wc.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
    RegisterClassW(&wc);
    HWND window = CreateWindowExW(0, wc.lpszClassName, L"FrameTempo Bench", WS_OVERLAPPEDWINDOW, 80, 80, 1100, 680, nullptr, nullptr, instance, nullptr);
    const BOOL dark = TRUE; DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, sizeof(dark));
    SetFullscreen(window, full);
    SetForegroundWindow(window);
    // Windows refuses the request when another program just received input; restoring the window always brings it to the front.
    if (GetForegroundWindow() != window) { ShowWindow(window, SW_MINIMIZE); ShowWindow(window, SW_RESTORE); }

    PresentTrace trace;
    if (!trace.Start()) { MessageBoxW(nullptr, L"Run FrameTempo Bench as administrator. Windows only shows real frame timing to administrators.", L"FrameTempo Bench", MB_ICONERROR); return 1; }
    Screen screen; screen.Create(window);
    resized = false;

    FrameHistory history;
    Workload workload(scenario, seed);
    const long long start = Now(), end = seconds > 0 ? start + static_cast<long long>(seconds * Frequency) : LLONG_MAX;
    long long nextUpdate = 0; double lastCpu = CpuSeconds(); long long lastCpuAt = start; double cpuPercent = 0;
    size_t count = 0, runFrames = 0, unfocused = 0; long long runStart = start; RunInfo run;
    // CPU of the measured part only: device creation and warmup are not the limiter's.
    const long long measureFrom = start + static_cast<long long>(warmup * Frequency);
    unsigned long long measuredCycles = 0, measuredTsc = 0;
    for (bool running = true; running && Now() < end; count++) {
        Frame f{}; f.input = Now();
        for (MSG m; PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE);) {
            if (m.message == WM_QUIT) running = false;
            TranslateMessage(&m); DispatchMessageW(&m);
        }
        if (!running) break;
        if (!measuredTsc && f.input >= measureFrom) { measuredCycles = CpuCycles(); measuredTsc = __rdtsc(); }
        if (toggleFullscreen) { toggleFullscreen = false; full = !full; SetFullscreen(window, full); }
        if (resized) { resized = false; screen.Resize(); }
        if (restart) {
            restart = false; history.Clear(); workload = Workload(scenario, seed); runStart = f.input; runFrames = 0; nextUpdate = 0;
        }
        if (f.input >= nextUpdate) {
            nextUpdate = f.input + Frequency / 5;
            unfocused += GetForegroundWindow() != window;
            history.Match(trace.TakePresents());
            if (f.input - lastCpuAt > Frequency) {
                const double cpu = CpuSeconds();
                cpuPercent = 100 * (cpu - lastCpu) / (Ms(f.input - lastCpuAt) / 1000);
                lastCpu = cpu; lastCpuAt = f.input;
            }
            run = { LimiterName(), LoadName(), Ms(f.input - runStart) / 1000, cpuPercent, PrivateMb(), runFrames, RefreshRate(window) };
            screen.Update(history.Summarize(5), run);
        }
        screen.Draw(Workload::Layers(scenario));
        // The wait completes the drawn amount of work counting the drawing above, so the chart does not change the load.
        const double workMs = workload.NextMs(Ms(f.input - runStart) / 1000);
        for (const long long until = f.input + static_cast<long long>(workMs * Frequency / 1000); Now() < until;) YieldProcessor();
        f.presentCall = Now();
        screen.Present();
        f.presentReturn = Now();
        history.Add(f);
        runFrames++;
    }
    const double cpuShare = CpuSeconds() / (Ms(Now() - start) / 1000) * 100;
    const double measuredShare = measuredTsc ? 100.0 * (CpuCycles() - measuredCycles) / (__rdtsc() - measuredTsc) : 0;
    Sleep(200);
    trace.Stop();
    history.Match(trace.TakePresents());

    if (!output) return 0;
    FILE* file; if (_wfopen_s(&file, output, L"w")) return 1;
    fprintf(file, "# freq=%lld cpu_percent=%.1f start=%lld rendered=%zu measured_cpu=%.1f unmatched=%zu unfocused=%zu\n", Frequency, cpuShare, start, count, measuredShare, history.Unmatched(), unfocused);
    for (const Frame& f : history.Done()) fprintf(file, "%lld,%lld,%lld,%lld\n", f.input, f.presentCall, f.presentReturn, f.handoff);
    fclose(file);
    return 0;
}
