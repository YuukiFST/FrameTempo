// O trabalho de CPU que cada quadro do jogo sintético simula. A mesma semente repete a mesma sequência.
#pragma once
#include <algorithm>
#include <cmath>
#include <random>

enum class Scenario { Uniform, Drift, Gpu, Step };

// Uniform: 1,5 a 3 ms, sorteio independente. Drift: carga que muda devagar, com picos, como numa partida.
// Gpu: pouca CPU e a placa de vídeo ocupada por OverdrawLayers camadas de tela cheia. Step: menu leve por 10 s, depois uma cena pesada.
class Workload {
public:
    static constexpr int OverdrawLayers = 60;
    Workload(Scenario scenario, unsigned seed) : scenario_(scenario), random_(seed) { srand(seed); }

    double NextMs(double elapsedSeconds) {
        if (scenario_ == Scenario::Gpu) return 1;
        if (scenario_ == Scenario::Step) return (elapsedSeconds < 10 ? 1.2 : 4.2) + 0.3 * chance_(random_);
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
