<img src="assets/logo.png" width="96" alt="">

# FrameTempo

Limita o FPS de cada jogo que você escolher, inclusive dos jogos com anticheat em que o RTSS funciona.

## Usar

1. Instale o [RivaTuner Statistics Server](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/).
2. Baixe o zip em [Releases](https://github.com/YuukiFST/FrameTempo/releases/latest), extraia, abra `FrameTempo.exe` e aceite o pedido de administrador (os perfis do RTSS ficam em `Program Files`).
3. Abra o jogo, clique em **Add game** e escolha-o; ele também aceita o `.exe` de um jogo fechado.
4. Arraste o ícone do jogo até o limite, ou digite o número, e jogue. Arrastar até o começo tira o limite.

O limite é aplicado na hora e continua valendo com o FrameTempo fechado, desde que o RTSS esteja aberto.
Aberto, o FrameTempo ocupa uns 4 MB de memória.

## Latência

O modo **Precise** entrega cada quadro no instante exato e reduz a latência sozinho, movendo parte da espera para antes de o jogo ler o mouse.

- **Ele mede antes de mexer:** depois de 30 segundos de jogo em primeiro plano, o FrameTempo escolhe um corte que cabe em 99,8% dos quadros.
  Cada troca custa um quadro de uns 48 ms, porque o RTSS relê o perfil.
- **Se os quadros começarem a atrasar,** ele desfaz o corte e mede mais uma vez, para o caso de a primeira medição ter pego só o menu.
- **Num jogo com picos frequentes ou no limite da máquina não sobra o que cortar,** e ele fica como está: o ritmo vem primeiro.
- **Em placas AMD e Intel o RTSS não informa o tempo de trabalho do jogo,** então o FrameTempo experimenta cortes crescentes, um a cada 13 segundos, e fica com o maior que não atrasa quadros.
  Isso só foi testado simulando a falta dessa informação numa placa NVIDIA.
- **O corte escolhido fica salvo** e vale desde o começo na próxima vez que o jogo abrir.

## Comparar limitadores

Abra `FrameTempoBench.exe`: ele roda como um jogo e mostra ritmo, latência, gráficos e o limitador detectado.
As teclas 1 a 4 trocam a carga e F11 alterna a tela cheia.

Mediana de 3 rodadas intercaladas de 10 segundos, depois de 45 de aquecimento, com um Ryzen 5 5500 e uma RTX 3060.
O FrameTempo se ajustou sozinho; o RTSS usa as esperas de fábrica.
"Atrasados" são os quadros que saem mais de 0,5 ms depois da hora.

| Carga | Limite | Limitador | Erro de ritmo p99 | Atrasados | Latência média | Latência p99 | CPU do jogo |
|---|---|---|---|---|---|---|---|
| Regular | 60 | **FrameTempo** | 0,005 ms | 0% | 3,3 ms | 3,3 ms | 22% |
| | | RTSS front edge | 0,004 ms | 0% | 16,6 ms | 16,6 ms | 41% |
| | | RTSS async | 1,4 ms | 22% | 2,3 ms | 3,0 ms | 41% |
| Regular | 144 | **FrameTempo** | 0,002 ms | 0% | 3,2 ms | 3,2 ms | 51% |
| | | RTSS front edge | 0,002 ms | 0% | 6,9 ms | 6,9 ms | 66% |
| | | RTSS async | 1,4 ms | 23% | 2,3 ms | 3,0 ms | 67% |
| Regular | 310 | **FrameTempo** | 0,002 ms | 0% | 3,2 ms | 3,2 ms | 96% |
| | | RTSS front edge | 0,001 ms | 0% | 3,2 ms | 3,2 ms | 103% |
| | | RTSS async | 1,4 ms | 22% | 2,3 ms | 3,0 ms | 105% |
| Variável, com picos | 60 | **FrameTempo** | 0,003 ms | 0% | 7,5 ms | 7,5 ms | 20% |
| | | RTSS front edge | 0,003 ms | 0% | 16,6 ms | 16,6 ms | 41% |
| | | RTSS async | 4,0 ms | 0,67% | 2,3 ms | 3,2 ms | 41% |
| Variável, com picos | 144 | **FrameTempo** | 0,007 ms | 0,07% | 6,9 ms | 6,9 ms | 42% |
| | | RTSS front edge | 0,002 ms | 0,07% | 6,9 ms | 6,9 ms | 67% |
| | | RTSS async | 3,9 ms | 0,63% | 2,3 ms | 3,6 ms | 68% |
| Variável, com picos | 310 | **FrameTempo** | 1,2 ms | 2,0% | 3,2 ms | 4,0 ms | 92% |
| | | RTSS front edge | 1,2 ms | 2,0% | 3,2 ms | 4,0 ms | 103% |
| | | RTSS async | 1,2 ms | 2,0% | 2,3 ms | 4,0 ms | 105% |
| Placa de vídeo | 60 | **FrameTempo** | 0,001 ms | 0% | 1,6 ms | 1,6 ms | 14% |
| | | RTSS front edge | 0,003 ms | 0% | 16,6 ms | 16,6 ms | 35% |
| | | RTSS async | 0,3 ms | 0% | 1,0 ms | 1,3 ms | 35% |
| Placa de vídeo | 144 | **FrameTempo** | 0,001 ms | 0% | 1,8 ms | 1,8 ms | 36% |
| | | RTSS front edge | 0,002 ms | 0% | 6,9 ms | 6,9 ms | 46% |
| | | RTSS async | 0,5 ms | 0,76% | 1,0 ms | 1,5 ms | 47% |
| Placa de vídeo | 310 | **FrameTempo** | 0,001 ms | 0% | 2,2 ms | 2,2 ms | 105% |
| | | RTSS front edge | 0,001 ms | 0% | 3,2 ms | 3,2 ms | 104% |
| | | RTSS async | 0,9 ms | 1,6% | 1,0 ms | 1,9 ms | 105% |

O back edge e o Reflex do RTSS ficaram praticamente iguais ao async em ritmo e latência, então não estão na tabela.
O Reflex gasta mais CPU a 60 FPS (56%) e menos na carga de placa de vídeo a 310 (59%).
A latência vai da leitura do input até a entrega do quadro ao Windows; não inclui o monitor.

O que o FrameTempo não ganha:

- **A latência média do async, do back edge e do Reflex:** eles entregam cada quadro assim que fica pronto, então a latência deles já é o próprio trabalho do jogo, e nenhum limitador passa disso.
  Entregar no ritmo exige esperar o quadro mais lento, e a diferença, de 0,6 a 5,2 ms nesta tabela, é essa espera.
- **Alguns milésimos de milissegundo do front edge:** quando não há corte, o erro p99 fica até 0,005 ms maior, em troca de um terço a menos de CPU.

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
