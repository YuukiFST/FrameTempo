// Draws the benchmark panel. The panel is redone a few times per second into an image, and each frame only copies it:
// that way its richness does not change the work of the game being measured.
#pragma once
#include "FrameStats.h"
#include <d2d1.h>
#include <d3d11.h>
#include <dwrite.h>
#include <dxgi1_5.h>
#include <wrl/client.h>
#include <cstdarg>
#include <string>
#pragma comment(lib, "d2d1.lib")
#pragma comment(lib, "d3d11.lib")
#pragma comment(lib, "dwrite.lib")
using Microsoft::WRL::ComPtr;

inline void Check(HRESULT hr, const wchar_t* what) {
    if (SUCCEEDED(hr)) return;
    wchar_t text[256]; swprintf_s(text, L"%s failed: 0x%08lx", what, hr);
    MessageBoxW(nullptr, text, L"FrameTempo Bench", MB_ICONERROR);
    ExitProcess(1);
}

inline std::wstring Format(const wchar_t* format, ...) {
    wchar_t text[512]; va_list args; va_start(args, format); vswprintf_s(text, format, args); va_end(args);
    return text;
}

/// What does not come from the frames: who limits, which load, what it costs.
struct RunInfo { std::wstring limiter, load; double seconds = 0, cpuPercent = 0, memoryMb = 0; size_t frames = 0; int refreshHz = 0; };

class Screen {
public:
    void Create(HWND window) {
        Check(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, &device_, nullptr, &context_), L"D3D11CreateDevice");
        ComPtr<IDXGIDevice1> dxgi; Check(device_.As(&dxgi), L"IDXGIDevice1");
        ComPtr<IDXGIAdapter> adapter; Check(dxgi->GetAdapter(&adapter), L"GetAdapter");
        DXGI_ADAPTER_DESC description{}; Check(adapter->GetDesc(&description), L"GetDesc");
        gpu_ = description.Description;
        ComPtr<IDXGIFactory2> factory; Check(adapter->GetParent(IID_PPV_ARGS(&factory)), L"GetParent");
        DXGI_SWAP_CHAIN_DESC1 desc{};
        desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM; desc.SampleDesc.Count = 1; desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        desc.BufferCount = 3; desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD; desc.Flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING;
        Check(factory->CreateSwapChainForHwnd(device_.Get(), window, &desc, nullptr, nullptr, &swap_), L"CreateSwapChainForHwnd");
        Check(factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER), L"MakeWindowAssociation");
        Check(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, d2d_.GetAddressOf()), L"D2D1CreateFactory");
        Check(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory), reinterpret_cast<IUnknown**>(dwrite_.GetAddressOf())), L"DWriteCreateFactory");
        big_ = Font(64); title_ = Font(16); rows_ = Font(14); values_ = Font(14);
        for (IDWriteTextFormat* font : { rows_.Get(), values_.Get() }) Check(font->SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, RowHeight, RowHeight * 0.75f), L"SetLineSpacing");
        Check(values_->SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING), L"SetTextAlignment");
        CreateTarget();
    }

    void Resize() {
        panel_.Reset(); image_.Reset(); target_.Reset();
        context_->ClearState();
        Check(swap_->ResizeBuffers(0, 0, 0, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING), L"ResizeBuffers");
        CreateTarget();
    }

    void Update(const Stats& s, const RunInfo& run) {
        panel_->BeginDraw();
        panel_->Clear(D2D1::ColorF(0x0B0C0E));
        if (s.ready) { DrawHeader(s); DrawGroups(s, run); DrawGraphs(s); }
        else Text(L"Measuring\u2026", title_.Get(), { Margin, 36, 500, 80 }, gray_.Get());
        DrawKeys();
        Check(panel_->EndDraw(), L"EndDraw");
    }

    void Draw(int overdraw) {
        const D2D1_SIZE_F size = target_->GetSize();
        target_->BeginDraw();
        for (int i = 0; i < overdraw; i++) target_->FillRectangle({ 0, 0, size.width, size.height }, veil_.Get());
        target_->DrawBitmap(image_.Get());
        // A bar in constant motion: stutters show to the naked eye.
        const float x = std::fmod(static_cast<float>(Ms(Now()) * 0.6), size.width);
        target_->FillRectangle({ x, 0, x + 6, size.height }, bar_.Get());
        Check(target_->EndDraw(), L"EndDraw");
        context_->Flush();
    }

    void Present() { Check(swap_->Present(0, DXGI_PRESENT_ALLOW_TEARING), L"Present"); }

private:
    static constexpr float Margin = 32, RowHeight = 22, GroupTop = 112, GroupGap = 40, ScaleWidth = 72;

    void DrawHeader(const Stats& s) {
        const float right = panel_->GetSize().width - Margin;
        Text(Format(L"%.1f FPS", s.Fps()), big_.Get(), { Margin, 8, right, 100 }, white_.Get());
        Text(Format(L"99%% of frames land within %.3f ms of a steady %.3f ms", s.paceError.p99, s.interval.p50), title_.Get(), { 440, 34, right, 60 }, white_.Get());
        const D2D1_SIZE_U pixels = panel_->GetPixelSize();
        Text(Format(L"%s, %u x %u", gpu_.c_str(), pixels.width, pixels.height), rows_.Get(), { 440, 58, right, 80 }, gray_.Get());
    }

    void DrawGroups(const Stats& s, const RunInfo& run) {
        Group(0, L"Rhythm", L"Time per frame\n1% low\nFastest frame\nSlowest frame\nPace error, typical\nPace error, worst 1%\nLate frames",
            Format(L"%.3f ms\n%.1f FPS\n%.2f ms\n%.2f ms\n%.4f ms\n%.4f ms\n%.2f%%", s.interval.mean, s.low1, s.interval.min, s.interval.max, s.paceError.p50, s.paceError.p99, s.latePercent));
        Group(1, L"Input latency", L"Average\nTypical\nWorst 1%\nWorst frame\nGame work, typical\nGame work, worst 1%\nVisible jitter, worst 1%",
            Format(L"%.2f ms\n%.2f ms\n%.2f ms\n%.2f ms\n%.2f ms\n%.2f ms\n%.2f ms", s.latency.mean, s.latency.p50, s.latency.p99, s.latency.max, s.work.p50, s.work.p99, s.animationError.p99));
        const int seconds = static_cast<int>(run.seconds);
        Group(2, L"This run", L"Limiter\nLoad\nTime\nFrames\nGame CPU, one core\nGame RAM\nDisplay",
            Format(L"%s\n%s\n%d:%02d\n%zu\n%.0f%%\n%.0f MB\n%d Hz", run.limiter.c_str(), run.load.c_str(), seconds / 60, seconds % 60, run.frames, run.cpuPercent, run.memoryMb, run.refreshHz));

        const D2D1_RECT_F box = Group(3, L"Distance from the rhythm", L"Under 0.01 ms\n0.01 to 0.05 ms\n0.05 to 0.1 ms\n0.1 to 0.5 ms\n0.5 to 2 ms\nOver 2 ms", L"");
        std::wstring shares;
        const float from = box.left + 112, full = box.right - 56 - from;
        for (size_t i = 0; i < s.paceShare.size(); i++) {
            shares += Format(L"%.1f%%\n", s.paceShare[i]);
            const float y = box.top + RowHeight * i + 6;
            panel_->FillRectangle({ from, y, from + full, y + 10 }, track_.Get());
            panel_->FillRectangle({ from, y, from + full * static_cast<float>(s.paceShare[i] / 100), y + 10 }, green_.Get());
        }
        Text(shares, values_.Get(), box, white_.Get());
    }

    D2D1_RECT_F Group(int column, const wchar_t* title, const wchar_t* labels, const std::wstring& values) {
        const float width = (panel_->GetSize().width - 2 * Margin - 3 * GroupGap) / 4, left = Margin + column * (width + GroupGap);
        const D2D1_RECT_F box = { left, GroupTop + 28, left + width, GroupTop + 28 + 7 * RowHeight };
        Text(title, title_.Get(), { left, GroupTop, box.right, box.top }, white_.Get());
        Text(labels, rows_.Get(), box, gray_.Get());
        Text(values, values_.Get(), box, white_.Get());
        return box;
    }

    void DrawGraphs(const Stats& s) {
        const D2D1_SIZE_F size = panel_->GetSize();
        const float top = GroupTop + 28 + 7 * RowHeight + 20, bottom = size.height - 52, height = (bottom - top - 24) / 2;
        std::vector<double> fps; fps.reserve(s.intervals.size());
        for (const double ms : s.intervals) fps.push_back(1000 / ms);
        // Scale around the average, at least +-5%, so the noise of a good limiter shows as a straight line.
        const double half = std::max({ s.Fps() * 0.05, 1000 / s.interval.min - s.Fps(), s.Fps() - 1000 / s.interval.max });
        Plot(L"FPS of every frame, last 5 seconds", L"%.0f", fps, { Margin, top, size.width - Margin, top + height }, std::max(0.0, s.Fps() - half), s.Fps() + half, s.Fps(), green_.Get());
        Plot(L"Input latency of every frame, in ms", L"%.1f", s.latencies, { Margin, top + height + 24, size.width - Margin, bottom }, 0, s.latency.max * 1.15, s.latency.mean, blue_.Get());
    }

    void Plot(const wchar_t* title, const wchar_t* number, const std::vector<double>& values, D2D1_RECT_F box, double low, double high, double middle, ID2D1Brush* brush) {
        Text(title, rows_.Get(), { box.left, box.top, box.right, box.top + RowHeight }, gray_.Get());
        box.top += RowHeight + 6; box.right -= ScaleWidth;
        const auto y = [&](double value) { return static_cast<float>(box.bottom - (value - low) / (high - low) * (box.bottom - box.top)); };
        panel_->DrawLine({ box.left, box.bottom }, { box.right, box.bottom }, track_.Get());
        panel_->DrawLine({ box.left, y(middle) }, { box.right, y(middle) }, track_.Get());
        for (const double value : { low, middle, high }) {
            // The average can land on top of an extreme; its label is the one that stays.
            if (value != middle && std::fabs(y(value) - y(middle)) < RowHeight) continue;
            Text(Format(number, value), values_.Get(), { box.right, y(value) - RowHeight / 2, box.right + ScaleWidth, y(value) + RowHeight / 2 }, gray_.Get());
        }

        ComPtr<ID2D1PathGeometry> line; Check(d2d_->CreatePathGeometry(&line), L"CreatePathGeometry");
        ComPtr<ID2D1GeometrySink> sink; Check(line->Open(&sink), L"Open");
        // At most one point per pixel, always the worst frame of the stretch, so no stutter disappears.
        const size_t step = static_cast<size_t>(values.size() / (box.right - box.left)) + 1;
        for (size_t i = 0; i < values.size(); i += step) {
            double worst = values[i];
            for (size_t j = i; j < std::min(i + step, values.size()); j++)
                if (std::fabs(values[j] - middle) > std::fabs(worst - middle)) worst = values[j];
            const D2D1_POINT_2F point = { box.left + (box.right - box.left) * i / (values.size() - 1), y(worst) };
            if (i == 0) sink->BeginFigure(point, D2D1_FIGURE_BEGIN_HOLLOW); else sink->AddLine(point);
        }
        sink->EndFigure(D2D1_FIGURE_END_OPEN);
        Check(sink->Close(), L"Close");
        panel_->DrawGeometry(line.Get(), brush, 1.5f);
    }

    void DrawKeys() {
        const D2D1_SIZE_F size = panel_->GetSize();
        Text(L"1 Random load     2 Drifting load     3 GPU load     4 Menu, then heavy scene     5 GPU at its limit     R Restart     F11 Full screen     Esc Quit",
            rows_.Get(), { Margin, size.height - 36, size.width - Margin, size.height - 12 }, gray_.Get());
    }

    void CreateTarget() {
        ComPtr<IDXGISurface> surface; Check(swap_->GetBuffer(0, IID_PPV_ARGS(&surface)), L"GetBuffer");
        const auto properties = D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1::PixelFormat(DXGI_FORMAT_UNKNOWN, D2D1_ALPHA_MODE_IGNORE), 96, 96);
        Check(d2d_->CreateDxgiSurfaceRenderTarget(surface.Get(), &properties, &target_), L"CreateDxgiSurfaceRenderTarget");
        Check(target_->CreateCompatibleRenderTarget(&panel_), L"CreateCompatibleRenderTarget");
        Check(panel_->GetBitmap(&image_), L"GetBitmap");
        white_ = Brush(0xECEDEE); gray_ = Brush(0x9A9FA8); green_ = Brush(0x4CC38A); blue_ = Brush(0x6FB1F0); track_ = Brush(0x2E3137);
        bar_ = Brush(0x4CC38A); bar_->SetOpacity(0.25f);
        veil_ = Brush(0x0B0C0E); veil_->SetOpacity(0.5f);
    }

    ComPtr<ID2D1SolidColorBrush> Brush(UINT color) {
        ComPtr<ID2D1SolidColorBrush> brush; Check(target_->CreateSolidColorBrush(D2D1::ColorF(color), &brush), L"CreateSolidColorBrush"); return brush;
    }
    ComPtr<IDWriteTextFormat> Font(float size) {
        ComPtr<IDWriteTextFormat> font;
        Check(dwrite_->CreateTextFormat(L"Segoe UI", nullptr, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, L"en-us", &font), L"CreateTextFormat");
        return font;
    }
    void Text(const std::wstring& text, IDWriteTextFormat* font, D2D1_RECT_F box, ID2D1Brush* brush) {
        panel_->DrawTextW(text.c_str(), static_cast<UINT32>(text.size()), font, box, brush);
    }

    ComPtr<ID3D11Device> device_; ComPtr<ID3D11DeviceContext> context_; ComPtr<IDXGISwapChain1> swap_;
    ComPtr<ID2D1Factory> d2d_; ComPtr<IDWriteFactory> dwrite_;
    ComPtr<ID2D1RenderTarget> target_; ComPtr<ID2D1BitmapRenderTarget> panel_; ComPtr<ID2D1Bitmap> image_;
    ComPtr<IDWriteTextFormat> big_, title_, rows_, values_;
    ComPtr<ID2D1SolidColorBrush> white_, gray_, green_, blue_, track_, bar_, veil_;
    std::wstring gpu_;
};
