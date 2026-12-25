// Joins the game's frames to the Present events and sums up the last few seconds.
#pragma once
#include <windows.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <deque>
#include <vector>

struct Frame { long long input, presentCall, presentReturn, handoff; };

inline long long Now() { LARGE_INTEGER t; QueryPerformanceCounter(&t); return t.QuadPart; }
inline const long long Frequency = [] { LARGE_INTEGER f; QueryPerformanceFrequency(&f); return f.QuadPart; }();
inline double Ms(long long ticks) { return ticks * 1000.0 / Frequency; }

struct Spread { double mean = 0, p50 = 0, p99 = 0, min = 0, max = 0; };

inline Spread Measure(std::vector<double> values) {
    std::sort(values.begin(), values.end());
    double total = 0; for (const double v : values) total += v;
    return { total / values.size(), values[values.size() / 2], values[values.size() * 99 / 100], values.front(), values.back() };
}

struct Stats {
    static constexpr std::array<double, 5> PaceLimitsMs = { 0.01, 0.05, 0.1, 0.5, 2 };
    static constexpr double LateMs = 0.5;

    bool ready = false;
    Spread interval, paceError, latency, animationError, work;
    double low1 = 0, latePercent = 0;
    std::array<double, PaceLimitsMs.size() + 1> paceShare{}; // % of frames in each band; the last one is above every limit
    std::vector<double> intervals, latencies;
    double Fps() const { return 1000 / interval.mean; }
};

class FrameHistory {
public:
    void Add(const Frame& f) { pending_.push_back(f); }
    void Clear() { pending_.clear(); done_.clear(); unmatched_ = 0; }
    const std::vector<Frame>& Done() const { return done_; }
    size_t Unmatched() const { return unmatched_; }

    // A Present event belongs to the frame whose interval [presentCall, presentReturn] contains it.
    void Match(const std::vector<long long>& presents) {
        for (const long long at : presents) {
            while (!pending_.empty() && pending_.front().presentReturn < at) { pending_.pop_front(); unmatched_++; }
            if (pending_.empty() || at < pending_.front().presentCall) continue;
            Frame f = pending_.front(); pending_.pop_front();
            f.handoff = at;
            done_.push_back(f);
        }
    }

    Stats Summarize(double seconds) const {
        Stats s;
        if (done_.size() < 2) return s;
        const long long from = done_.back().handoff - static_cast<long long>(seconds * Frequency);
        size_t first = done_.size() - 1;
        while (first > 1 && done_[first - 1].handoff > from) first--;
        if (done_.size() - first < 30) return s;

        std::vector<double> animation, work, pace;
        for (size_t i = first; i < done_.size(); i++) {
            const Frame &f = done_[i], &before = done_[i - 1];
            s.intervals.push_back(Ms(f.handoff - before.handoff));
            s.latencies.push_back(Ms(f.handoff - f.input));
            // How far the image moves from the time the game simulated: this is the visible judder.
            animation.push_back(std::fabs(Ms((f.handoff - before.handoff) - (f.input - before.input))));
            work.push_back(Ms(f.presentCall - f.input));
        }
        s.interval = Measure(s.intervals);
        size_t late = 0;
        for (const double ms : s.intervals) {
            const double error = std::fabs(ms - s.interval.p50);
            pace.push_back(error);
            late += ms > s.interval.p50 + Stats::LateMs;
            size_t bucket = 0;
            while (bucket < Stats::PaceLimitsMs.size() && error > Stats::PaceLimitsMs[bucket]) bucket++;
            s.paceShare[bucket] += 100.0 / s.intervals.size();
        }
        s.latePercent = 100.0 * late / s.intervals.size();
        s.paceError = Measure(pace); s.latency = Measure(s.latencies);
        s.animationError = Measure(animation); s.work = Measure(work);

        std::vector<double> slowest = s.intervals;
        const size_t slow = std::max<size_t>(1, slowest.size() / 100);
        std::partial_sort(slowest.begin(), slowest.begin() + slow, slowest.end(), std::greater<double>());
        double total = 0; for (size_t i = 0; i < slow; i++) total += slowest[i];
        s.low1 = 1000 * slow / total;
        s.ready = true;
        return s;
    }

private:
    std::deque<Frame> pending_;
    std::vector<Frame> done_;
    size_t unmatched_ = 0;
};
