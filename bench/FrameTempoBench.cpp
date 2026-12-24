// Jogo sintético para comparar limitadores: lê o "input", simula CPU, desenha FPS e gráfico, apresenta.
// Uso: FrameTempoBench.exe [--fullscreen] [--seconds N --out quadros.csv]      Esc sai, F11 alterna tela cheia.
#define NOMINMAX
#include "PresentTrace.h"
#include <d2d1.h>
#include <d3d11.h>
#include <dwrite.h>
#include <dxgi1_5.h>
#include <wrl/client.h>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cwchar>
#include <deque>
#pragma comment(lib, "d2d1.lib")
#pragma comment(lib, "d3d11.lib")
#pragma comment(lib, "dwrite.lib")
#pragma comment(lib, "user32.lib")
#pragma comment(lib, "shell32.lib")
using Microsoft::WRL::ComPtr;

struct Frame { long long input, presentCall, presentReturn, handoff; };

static long long Now() { LARGE_INTEGER t; QueryPerformanceCounter(&t); return t.QuadPart; }
static const long long Frequency = [] { LARGE_INTEGER f; QueryPerformanceFrequency(&f); return f.QuadPart; }();
static double Ms(long long ticks) { return ticks * 1000.0 / Frequency; }

static void Check(HRESULT hr, const wchar_t* what) {
    if (SUCCEEDED(hr)) return;
    wchar_t text[256]; swprintf_s(text, L"%s failed: 0x%08lx", what, hr);
    MessageBoxW(nullptr, text, L"FrameTempo Bench", MB_ICONERROR);
    ExitProcess(1);
}

// ---------- estatísticas ao vivo ----------

struct Stats { double fps = 0, low1 = 0, paceErrorMs = 0, latencyMs = 0, minFps = 0, maxFps = 0; bool ready = false; };

class FrameHistory {
public:
    void Add(const Frame& f) { pending_.push_back(f); }

    // Um evento de Present pertence ao quadro cujo intervalo [presentCall, presentReturn] o contém.
    void Match(const std::vector<long long>& presents) {
        for (const long long at : presents) {
            while (!pending_.empty() && pending_.front().presentReturn < at) pending_.pop_front();
            if (pending_.empty() || at < pending_.front().presentCall) continue;
            Frame f = pending_.front(); pending_.pop_front();
            f.handoff = at;
            done_.push_back(f);
        }
    }

    const std::vector<Frame>& Done() const { return done_; }

    // Intervalos entre entregas nos últimos `seconds`, em ms.
    std::vector<double> Intervals(double seconds) const {
        std::vector<double> out;
        if (done_.size() < 2) return out;
        const long long from = done_.back().handoff - static_cast<long long>(seconds * Frequency);
        for (size_t i = done_.size() - 1; i > 0 && done_[i].handoff > from; i--) out.push_back(Ms(done_[i].handoff - done_[i - 1].handoff));
        std::reverse(out.begin(), out.end());
        return out;
    }

    Stats Summarize(double seconds) const {
        Stats s;
        std::vector<double> intervals = Intervals(seconds);
        if (intervals.size() < 10) return s;
        double total = 0; for (double ms : intervals) total += ms;
        const double mean = total / intervals.size();
        double error = 0; for (double ms : intervals) error += std::fabs(ms - mean);
        double latency = 0;
        for (size_t i = done_.size() - intervals.size(); i < done_.size(); i++) latency += Ms(done_[i].handoff - done_[i].input);
        std::sort(intervals.begin(), intervals.end());
        const size_t slow = std::max<size_t>(1, intervals.size() / 100);
        double slowest = 0; for (size_t i = intervals.size() - slow; i < intervals.size(); i++) slowest += intervals[i];
        s = { 1000 / mean, 1000 * slow / slowest, error / intervals.size(), latency / intervals.size(), 1000 / intervals.back(), 1000 / intervals.front(), true };
        return s;
    }

private:
    std::deque<Frame> pending_;
    std::vector<Frame> done_;
};

// ---------- tela ----------

class Screen {
public:
    void Create(HWND window) {
        window_ = window;
        Check(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, &device_, nullptr, &context_), L"D3D11CreateDevice");
        ComPtr<IDXGIDevice1> dxgi; Check(device_.As(&dxgi), L"IDXGIDevice1");
        ComPtr<IDXGIAdapter> adapter; Check(dxgi->GetAdapter(&adapter), L"GetAdapter");
        ComPtr<IDXGIFactory2> factory; Check(adapter->GetParent(IID_PPV_ARGS(&factory)), L"GetParent");
        DXGI_SWAP_CHAIN_DESC1 desc{};
        desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM; desc.SampleDesc.Count = 1; desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        desc.BufferCount = 3; desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD; desc.Flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING;
        Check(factory->CreateSwapChainForHwnd(device_.Get(), window, &desc, nullptr, nullptr, &swap_), L"CreateSwapChainForHwnd");
        Check(factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER), L"MakeWindowAssociation");
        Check(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, d2d_.GetAddressOf()), L"D2D1CreateFactory");
        Check(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory), reinterpret_cast<IUnknown**>(dwrite_.GetAddressOf())), L"DWriteCreateFactory");
        big_ = Font(72); normal_ = Font(20); small_ = Font(14);
        CreateTarget();
    }

    void Resize() {
        target_.Reset(); line_.Reset();
        context_->ClearState();
        Check(swap_->ResizeBuffers(0, 0, 0, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING), L"ResizeBuffers");
        CreateTarget();
    }

    // O texto e a linha mudam a 20 Hz; redesenhar o que está pronto custa igual em todos os quadros.
    void Update(const Stats& s, const std::vector<double>& intervalsMs, double cpuPercent, double memoryMb) {
        stats_ = s;
        if (!s.ready) return;
        swprintf_s(fps_, L"%.1f FPS", s.fps);
        swprintf_s(details_, L"1%% low  %.1f FPS\nPace error  %.4f ms\nInput latency  %.2f ms\nGame CPU  %.0f%% of a core\nGame RAM  %.0f MB",
            s.low1, s.paceErrorMs, s.latencyMs, cpuPercent, memoryMb);
        // Escala simétrica em torno da média: no mínimo +-5%, para que o ruído de um limitador bom apareça como linha reta.
        const double half = std::max({ s.fps * 0.05, s.maxFps - s.fps, s.fps - s.minFps });
        low_ = std::max(0.0, s.fps - half); high_ = s.fps + half;
        swprintf_s(highText_, L"%.0f", high_); swprintf_s(lowText_, L"%.0f", low_); swprintf_s(meanText_, L"%.0f", s.fps);
        BuildLine(intervalsMs);
    }

    void Draw() {
        const D2D1_SIZE_F size = target_->GetSize();
        target_->BeginDraw();
        target_->Clear(D2D1::ColorF(0x0B0C0E));
        // Barra em movimento constante: engasgos aparecem a olho nu.
        const float x = std::fmod(static_cast<float>(Ms(Now()) * 0.6), size.width);
        target_->FillRectangle({ x, 0, x + 6, size.height }, bar_.Get());
        if (stats_.ready) {
            Text(fps_, big_.Get(), { 32, 16, size.width, 120 }, white_.Get());
            Text(details_, normal_.Get(), { 36, 116, 500, 270 }, gray_.Get());
            const D2D1_RECT_F plot = Plot();
            target_->DrawLine({ plot.left, Y(stats_.fps) }, { plot.right, Y(stats_.fps) }, grid_.Get());
            target_->DrawLine({ plot.left, plot.bottom }, { plot.right, plot.bottom }, grid_.Get());
            if (line_) target_->DrawGeometry(line_.Get(), green_.Get(), 1.5f);
            Text(highText_, small_.Get(), { plot.right + 8, plot.top - 9, size.width, plot.top + 12 }, gray_.Get());
            Text(meanText_, small_.Get(), { plot.right + 8, Y(stats_.fps) - 9, size.width, Y(stats_.fps) + 12 }, gray_.Get());
            Text(lowText_, small_.Get(), { plot.right + 8, plot.bottom - 9, size.width, plot.bottom + 12 }, gray_.Get());
            Text(L"FPS of every frame, last 5 seconds", small_.Get(), { plot.left, plot.bottom + 8, size.width, plot.bottom + 30 }, gray_.Get());
        } else Text(L"Measuring\u2026", normal_.Get(), { 36, 36, 500, 80 }, gray_.Get());
        Check(target_->EndDraw(), L"EndDraw");
        context_->Flush();
    }

    void Present() { Check(swap_->Present(0, DXGI_PRESENT_ALLOW_TEARING), L"Present"); }

private:
    void CreateTarget() {
        ComPtr<IDXGISurface> surface; Check(swap_->GetBuffer(0, IID_PPV_ARGS(&surface)), L"GetBuffer");
        const auto properties = D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1::PixelFormat(DXGI_FORMAT_UNKNOWN, D2D1_ALPHA_MODE_IGNORE), 96, 96);
        Check(d2d_->CreateDxgiSurfaceRenderTarget(surface.Get(), &properties, &target_), L"CreateDxgiSurfaceRenderTarget");
        white_ = Brush(0xECEDEE); gray_ = Brush(0x9A9FA8); green_ = Brush(0x4CC38A); grid_ = Brush(0x3A3D44); bar_ = Brush(0x1F3D31);
    }

    void BuildLine(const std::vector<double>& intervals) {
        line_.Reset();
        if (intervals.size() < 2) return;
        Check(d2d_->CreatePathGeometry(&line_), L"CreatePathGeometry");
        ComPtr<ID2D1GeometrySink> sink; Check(line_->Open(&sink), L"Open");
        const D2D1_RECT_F plot = Plot();
        // Um ponto por pixel no máximo, sempre o pior quadro do trecho, para nenhum engasgo sumir.
        const size_t step = std::max<size_t>(1, static_cast<size_t>(intervals.size() / (plot.right - plot.left)) + 1);
        bool open = false;
        for (size_t i = 0; i < intervals.size(); i += step) {
            double worst = intervals[i];
            for (size_t j = i; j < std::min(i + step, intervals.size()); j++)
                if (std::fabs(1000 / intervals[j] - stats_.fps) > std::fabs(1000 / worst - stats_.fps)) worst = intervals[j];
            const D2D1_POINT_2F point = { plot.left + (plot.right - plot.left) * i / (intervals.size() - 1), Y(1000 / worst) };
            if (open) sink->AddLine(point); else { sink->BeginFigure(point, D2D1_FIGURE_BEGIN_HOLLOW); open = true; }
        }
        sink->EndFigure(D2D1_FIGURE_END_OPEN);
        Check(sink->Close(), L"Close");
    }

    D2D1_RECT_F Plot() const { const D2D1_SIZE_F s = target_->GetSize(); return { 36, 290, s.width - 70, s.height - 50 }; }
    float Y(double fps) const {
        const D2D1_RECT_F p = Plot();
        return static_cast<float>(p.bottom - (fps - low_) / (high_ - low_) * (p.bottom - p.top));
    }
    ComPtr<ID2D1SolidColorBrush> Brush(UINT color) {
        ComPtr<ID2D1SolidColorBrush> brush; Check(target_->CreateSolidColorBrush(D2D1::ColorF(color), &brush), L"CreateSolidColorBrush"); return brush;
    }
    ComPtr<IDWriteTextFormat> Font(float size) {
        ComPtr<IDWriteTextFormat> font;
        Check(dwrite_->CreateTextFormat(L"Segoe UI", nullptr, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, L"en-us", &font), L"CreateTextFormat");
        return font;
    }
    void Text(const wchar_t* text, IDWriteTextFormat* font, D2D1_RECT_F box, ID2D1Brush* brush) {
        target_->DrawTextW(text, static_cast<UINT32>(wcslen(text)), font, box, brush);
    }

    HWND window_ = nullptr;
    ComPtr<ID3D11Device> device_; ComPtr<ID3D11DeviceContext> context_; ComPtr<IDXGISwapChain1> swap_;
    ComPtr<ID2D1Factory> d2d_; ComPtr<IDWriteFactory> dwrite_; ComPtr<ID2D1RenderTarget> target_; ComPtr<ID2D1PathGeometry> line_;
    ComPtr<IDWriteTextFormat> big_, normal_, small_;
    ComPtr<ID2D1SolidColorBrush> white_, gray_, green_, grid_, bar_;
    Stats stats_; double low_ = 0, high_ = 1;
    wchar_t fps_[64]{}, details_[256]{}, highText_[32]{}, lowText_[32]{}, meanText_[32]{};
};

// ---------- janela ----------

static bool resized, toggleFullscreen;

static LRESULT CALLBACK WndProc(HWND window, UINT message, WPARAM w, LPARAM l) {
    switch (message) {
    case WM_DESTROY: PostQuitMessage(0); return 0;
    case WM_SIZE: if (w != SIZE_MINIMIZED) resized = true; return 0;
    case WM_KEYDOWN:
        if (w == VK_ESCAPE) DestroyWindow(window);
        if (w == VK_F11) toggleFullscreen = true;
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

extern "C" BOOL WINAPI K32GetProcessMemoryInfo(HANDLE, void*, DWORD);
static double PrivateMb() {
    struct { DWORD size, faults; SIZE_T peakWorking, working, a, b, c, d, pagefile, peakPagefile, privateUsage; } counters{ sizeof(counters) };
    K32GetProcessMemoryInfo(GetCurrentProcess(), &counters, sizeof(counters));
    return counters.privateUsage / 1048576.0;
}

int APIENTRY wWinMain(HINSTANCE instance, HINSTANCE, LPWSTR, int) {
    double seconds = 0; const wchar_t* output = nullptr; bool full = false;
    for (int i = 1; i < __argc; i++) {
        if (!wcscmp(__wargv[i], L"--fullscreen")) full = true;
        else if (!wcscmp(__wargv[i], L"--seconds") && i + 1 < __argc) seconds = _wtof(__wargv[++i]);
        else if (!wcscmp(__wargv[i], L"--out") && i + 1 < __argc) output = __wargv[++i];
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    WNDCLASSW wc{}; wc.lpfnWndProc = WndProc; wc.hInstance = instance; wc.lpszClassName = L"FrameTempoBench"; wc.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
    RegisterClassW(&wc);
    HWND window = CreateWindowExW(0, wc.lpszClassName, L"FrameTempo Bench", WS_OVERLAPPEDWINDOW, 80, 80, 1100, 680, nullptr, nullptr, instance, nullptr);
    SetFullscreen(window, full);
    SetForegroundWindow(window);

    PresentTrace trace;
    if (!trace.Start()) { MessageBoxW(nullptr, L"Run FrameTempo Bench as administrator. Windows only shows real frame timing to administrators.", L"FrameTempo Bench", MB_ICONERROR); return 1; }
    Screen screen; screen.Create(window);
    resized = false;

    FrameHistory history;
    srand(42);
    const long long start = Now(), end = seconds > 0 ? start + static_cast<long long>(seconds * Frequency) : LLONG_MAX;
    long long nextUpdate = 0; double lastCpu = CpuSeconds(); long long lastCpuAt = start; double cpuPercent = 0;
    size_t count = 0;
    for (bool running = true; running && Now() < end; count++) {
        Frame f{}; f.input = Now();
        for (MSG m; PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE);) {
            if (m.message == WM_QUIT) running = false;
            TranslateMessage(&m); DispatchMessageW(&m);
        }
        if (!running) break;
        if (toggleFullscreen) { toggleFullscreen = false; full = !full; SetFullscreen(window, full); }
        if (resized) { resized = false; screen.Resize(); }
        if (f.input >= nextUpdate) {
            nextUpdate = f.input + Frequency / 20;
            history.Match(trace.TakePresents());
            if (f.input - lastCpuAt > Frequency) {
                const double cpu = CpuSeconds();
                cpuPercent = 100 * (cpu - lastCpu) / (Ms(f.input - lastCpuAt) / 1000);
                lastCpu = cpu; lastCpuAt = f.input;
            }
            screen.Update(history.Summarize(5), history.Intervals(5), cpuPercent, PrivateMb());
        }
        screen.Draw();
        // A espera completa o trabalho sorteado contando o desenho acima, então o gráfico não altera a carga.
        const double workMs = 1.5 + 1.5 * rand() / RAND_MAX;
        for (const long long until = f.input + static_cast<long long>(workMs * Frequency / 1000); Now() < until;) YieldProcessor();
        f.presentCall = Now();
        screen.Present();
        f.presentReturn = Now();
        history.Add(f);
    }
    const double cpuShare = CpuSeconds() / (Ms(Now() - start) / 1000) * 100;
    Sleep(200);
    trace.Stop();
    history.Match(trace.TakePresents());

    if (!output) return 0;
    FILE* file; if (_wfopen_s(&file, output, L"w")) return 1;
    fprintf(file, "# freq=%lld cpu_percent=%.1f start=%lld rendered=%zu\n", Frequency, cpuShare, start, count);
    for (const Frame& f : history.Done()) fprintf(file, "%lld,%lld,%lld,%lld\n", f.input, f.presentCall, f.presentReturn, f.handoff);
    fclose(file);
    return 0;
}
