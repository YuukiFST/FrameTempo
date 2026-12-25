<img src="assets/logo.svg" width="96" alt="">

# FrameTempo

Limita o FPS de cada jogo que você escolher, inclusive dos jogos com anticheat em que o RTSS funciona.

## Usar

1. Instale o [RivaTuner Statistics Server](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/).
2. Baixe o zip em [Releases](https://github.com/YuukiFST/FrameTempo/releases/latest), extraia, abra `FrameTempo.exe` e aceite o pedido de administrador (os perfis do RTSS ficam em `Program Files`).
3. Abra o jogo, clique em **Add game** e escolha-o; ele também aceita o `.exe` de um jogo fechado.
4. Gire o anel até o limite, ou digite o número, e jogue.

O limite é aplicado na hora e continua valendo com o FrameTempo fechado, desde que o RTSS esteja aberto.
Aberto, o FrameTempo ocupa uns 3 MB de memória.

## Latência

O modo **Precise** entrega cada quadro no instante exato e, até 200 FPS, reduz a latência sozinho, movendo parte da espera para antes de o jogo ler o mouse.

- **Uma escolha por partida:** depois de 30 segundos de jogo, o FrameTempo escolhe o corte pelos quadros mais pesados que viu.
  Isso custa um quadro de uns 40 ms, porque o RTSS relê o perfil.
- **Se os quadros começarem a atrasar,** ele desfaz o corte e não tenta de novo até o jogo ser reaberto.
- **Acima de 200 FPS ele não mexe:** o ganho é quase nulo, e um corte alto derrubaria o FPS nas cenas pesadas.
- **Só com placa NVIDIA e um RTSS recente:** sem os dois o RTSS não informa o tempo de trabalho, e o Precise limita sem reduzir a latência.

## Comparar limitadores

Abra `FrameTempoBench.exe`, que vem no mesmo zip: ele roda como um jogo e mostra ritmo, latência, gráficos e o limitador detectado.
As teclas 1 a 4 trocam a carga e F11 alterna a tela cheia, que o framepacer exige para detectar o programa.

Mediana de 3 rodadas intercaladas, Ryzen 5 5500 e RTX 3060.
O FrameTempo é a versão 1.0.0, que se ajustou sozinha; o RTSS usa as esperas de fábrica.
"Atrasados" são os quadros que saem mais de 0,5 ms depois da hora.

| Carga | Limite | Limitador | Erro de ritmo p99 | Atrasados | Latência média | Latência p99 | CPU do jogo |
|---|---|---|---|---|---|---|---|
| Regular | 60 | **FrameTempo** | 0,003 ms | 0% | 3,5 ms | 3,5 ms | 22% |
| | | framepacer | 0,003 ms | 0% | 16,6 ms | 16,6 ms | 17% |
| | | RTSS front edge | 0,003 ms | 0% | 16,6 ms | 16,6 ms | 40% |
| | | RTSS async | 1,3 ms | 22% | 2,3 ms | 3,0 ms | 41% |
| Regular | 144 | **FrameTempo** | 0,003 ms | 0% | 3,4 ms | 3,4 ms | 42% |
| | | framepacer | 0,002 ms | 0% | 6,9 ms | 6,9 ms | 46% |
| | | RTSS front edge | 0,003 ms | 0% | 6,9 ms | 6,9 ms | 62% |
| | | RTSS async | 1,3 ms | 22% | 2,3 ms | 3,0 ms | 65% |
| Regular | 280 | **FrameTempo** | 0,003 ms | 0% | 3,4 ms | 3,4 ms | 95% |
| | | framepacer | 0,015 ms | 0% | 3,5 ms | 3,6 ms | 83% |
| | | RTSS front edge | 0,001 ms | 0% | 3,5 ms | 3,5 ms | 101% |
| | | RTSS async | 1,4 ms | 22% | 2,3 ms | 3,0 ms | 106% |
| Variável, com picos | 144 | **FrameTempo** | 1,2 ms | 0,49% | 4,0 ms | 4,0 ms | 58% |
| | | framepacer | 0,003 ms | 0,14% | 6,9 ms | 6,9 ms | 36% |
| | | RTSS front edge | 0,003 ms | 0,07% | 6,9 ms | 6,9 ms | 68% |
| | | RTSS async | 3,2 ms | 0,83% | 2,3 ms | 3,6 ms | 68% |
| Placa de vídeo | 144 | **FrameTempo** | 0,006 ms | 0% | 1,6 ms | 1,6 ms | 40% |
| | | framepacer | 0,002 ms | 0% | 6,9 ms | 6,9 ms | 18% |
| | | RTSS front edge | 0,003 ms | 0% | 6,9 ms | 6,9 ms | 45% |
| | | RTSS async | 0,6 ms | 3,4% | 1,0 ms | 1,6 ms | 50% |

O back edge e o Reflex do RTSS ficaram praticamente iguais ao async, então não estão na tabela.
A latência vai da leitura do input até a entrega do quadro ao Windows; não inclui o monitor.

Onde o FrameTempo perde:

- **Latência do async, back edge e Reflex:** é menor porque eles entregam cada quadro assim que fica pronto, fora do ritmo. Manter o ritmo exige esperar o quadro mais lento.
- **Picos de carga:** quem segura o quadro inteiro, como o framepacer, absorve picos que o FrameTempo deixa passar, ao custo de mais latência.
- **CPU do jogo:** o framepacer costuma gastar menos.

`.perf/measure/compare.mjs` refaz a tabela.
`node .perf/bin/ratchet.mjs measure` e depois `check`, num terminal de administrador, acusam qualquer piora.

## Compilar

Requer o [Rust](https://rustup.rs) e o Visual Studio Build Tools 2022 com C++, que o Rust também usa:

```
cargo build --release
mkdir dist
copy target\release\FrameTempo.exe dist
bench\build.cmd dist
```

## Como funciona

O FrameTempo não injeta nada no jogo.
Ele grava perfis pela API de `RTSSHooks64.dll` e pelas chaves de espera do arquivo de perfil, e lê o FPS da memória compartilhada `RTSSSharedMemoryV2`, ambas descritas no SDK que vem com o RTSS.
Quem entra no jogo é só a DLL original e assinada do RTSS; se um anticheat a recusar, o FrameTempo também não limita aquele jogo.
