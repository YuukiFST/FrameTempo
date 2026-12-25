// The CPU work each frame of the synthetic game simulates. The same seed repeats the same sequence.
#pragma once
#include <algorithm>
#include <cmath>
#include <random>

enum class Scenario { Uniform, Drift, Gpu, Step, Saturated };

// Uniform: 1.5 to 3 ms, independent draws. Drift: a load that changes slowly, with spikes, as in a match.
// Gpu: little CPU and the graphics card busy with OverdrawLayers full-screen layers. Step: a light menu long enough for FrameTempo to
// tune itself to it, then a match that still fits the limit but not the cut chosen in the menu.
// Saturated: more layers than the card can draw at the limit, so frames pile up in front of it.
class Workload {
public:
    static constexpr int OverdrawLayers = 60, SaturatedLayers = 330;
    static constexpr double MenuSeconds = 60;
    Workload(Scenario scenario, unsigned seed) : scenario_(scenario), random_(seed) { srand(seed); }

    static int Layers(Scenario scenario) { return scenario == Scenario::Gpu ? OverdrawLayers : scenario == Scenario::Saturated ? SaturatedLayers : 0; }

    double NextMs(double elapsedSeconds) {
        if (scenario_ == Scenario::Gpu || scenario_ == Scenario::Saturated) return 1;
        if (scenario_ == Scenario::Step) return (elapsedSeconds < MenuSeconds ? 1.2 : 2.2) + 0.3 * chance_(random_);
        if (scenario_ == Scenario::Uniform) return 1.5 + 1.5 * rand() / RAND_MAX;
        noise_ = 0.95 * noise_ + 0.15 * normal_(random_);
        const double wave = 0.5 * std::sin(elapsedSeconds * 2 * 3.14159265358979 / 10);
        const double roll = chance_(random_), spike = roll < 0.0005 ? 15 : roll < 0.0055 ? 4 : 0;
        return std::max(0.2, 2.25 + noise_ + wave + spike);
    }

private:
    Scenario scenario_; std::mt19937 random_; double noise_ = 0;
    std::normal_distribution<double> normal_; std::uniform_real_distribution<double> chance_;
};
