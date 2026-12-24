// Instante em que cada quadro sai do jogo para o Windows, lido por ETW (o mesmo evento que o PresentMon usa).
// Visto de dentro do jogo, o Present inclui a espera do limitador, então só este evento mostra o ritmo real.
#pragma once
#define INITGUID
#include <windows.h>
#include <evntrace.h>
#include <evntcons.h>
#include <atomic>
#include <mutex>
#include <string>
#include <thread>
#include <vector>
#pragma comment(lib, "advapi32.lib")

class PresentTrace {
public:
    bool Start() {
        StopSession();
        std::vector<char> buffer = Properties();
        auto* properties = reinterpret_cast<EVENT_TRACE_PROPERTIES*>(buffer.data());
        if (StartTraceW(&session_, Name, properties) != ERROR_SUCCESS) return false;
        if (EnableTraceEx2(session_, &DxgiProvider, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION, 0, 0, 0, nullptr) != ERROR_SUCCESS) return false;
        EVENT_TRACE_LOGFILEW log{};
        log.LoggerName = const_cast<LPWSTR>(Name);
        log.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.EventRecordCallback = [](EVENT_RECORD* e) { static_cast<PresentTrace*>(e->UserContext)->OnEvent(*e); };
        log.Context = this;
        trace_ = OpenTraceW(&log);
        if (trace_ == INVALID_PROCESSTRACE_HANDLE) return false;
        reader_ = std::thread([this] { ProcessTrace(&trace_, 1, nullptr, nullptr); });
        flusher_ = std::thread([this] {
            while (running_) { Sleep(50); Control(EVENT_TRACE_CONTROL_FLUSH); }
        });
        return true;
    }

    void Stop() {
        if (!running_.exchange(false)) return;
        if (flusher_.joinable()) flusher_.join();
        Control(EVENT_TRACE_CONTROL_FLUSH);
        StopSession();
        if (reader_.joinable()) reader_.join();
    }

    ~PresentTrace() { Stop(); }

    std::vector<long long> TakePresents() {
        std::lock_guard<std::mutex> lock(mutex_);
        return std::exchange(presents_, {});
    }

private:
    static constexpr const wchar_t* Name = L"FrameTempoBenchPresents";
    static constexpr GUID DxgiProvider = { 0xca11c036, 0x0102, 0x4a2d, { 0xa6, 0xad, 0xf0, 0x3c, 0xfe, 0xd5, 0xd3, 0xc9 } };
    static constexpr USHORT PresentStart = 42;

    void OnEvent(const EVENT_RECORD& e) {
        if (e.EventHeader.ProcessId != GetCurrentProcessId() || e.EventHeader.EventDescriptor.Id != PresentStart) return;
        std::lock_guard<std::mutex> lock(mutex_);
        presents_.push_back(e.EventHeader.TimeStamp.QuadPart);
    }

    static std::vector<char> Properties() {
        std::vector<char> buffer(sizeof(EVENT_TRACE_PROPERTIES) + 256);
        auto* p = reinterpret_cast<EVENT_TRACE_PROPERTIES*>(buffer.data());
        p->Wnode.BufferSize = static_cast<ULONG>(buffer.size());
        p->Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p->Wnode.ClientContext = 1; // QPC
        p->LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p->LoggerNameOffset = sizeof(EVENT_TRACE_PROPERTIES);
        return buffer;
    }

    static void Control(ULONG code) {
        std::vector<char> buffer = Properties();
        ControlTraceW(0, Name, reinterpret_cast<EVENT_TRACE_PROPERTIES*>(buffer.data()), code);
    }

    static void StopSession() { Control(EVENT_TRACE_CONTROL_STOP); }

    TRACEHANDLE session_ = 0, trace_ = 0;
    std::thread reader_, flusher_;
    std::atomic<bool> running_{ true };
    std::mutex mutex_;
    std::vector<long long> presents_;
};
