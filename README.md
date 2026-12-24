# FrameTempo

Limita o FPS de cada jogo que você escolher, inclusive dos jogos com anticheat em que o RTSS funciona.

## Usar

1. Instale o [RivaTuner Statistics Server](https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/).
2. Compile (veja abaixo), abra `dist\FrameTempo.exe` e aceite o pedido de administrador (os perfis do RTSS ficam em `Program Files`).
3. Clique em **Add game…** e escolha o `.exe`, ou abra o jogo e use **Running now**.
4. Escolha o limite.

O limite é aplicado na hora e continua valendo com o FrameTempo fechado, desde que o RTSS esteja aberto.

## Latência

O modo **Precise** entrega cada quadro no instante exato.
**Latency cut** move parte da espera para antes de o jogo ler o mouse, o que reduz a latência sem perder precisão.
Com o jogo rodando numa cena pesada, clique em **Auto-tune**: ele mede a folga do jogo por 5 segundos e escolhe o valor.
Se aparecer "Below the limit", diminua o corte.

## Comparar limitadores

Abra `dist\FrameTempoBench.exe`: ele roda como um jogo e mostra FPS, gráfico, erro de ritmo e latência ao vivo.
Esc sai e F11 alterna a tela cheia, que o framepacer exige para detectar o programa.

Mediana de 5 rodadas intercaladas, Ryzen 5 5500 e RTX 3060, com 1,5 a 3 ms de trabalho por quadro:

| Limite | Limitador | Erro de ritmo p50 | Erro de ritmo p99 | Latência média | Latência p99 | CPU do jogo |
|---|---|---|---|---|---|---|
| 60 | FrameTempo, corte de 81% | 0,5 us | 2,9 us | 3,1 ms | 3,1 ms | 26% |
| 60 | framepacer | 0,7 us | 2,7 us | 16,6 ms | 16,6 ms | 24% |
| 60 | RTSS padrão | 406,9 us | 1277,1 us | 2,2 ms | 3,0 ms | 44% |
| 144 | FrameTempo, corte de 54% | 0,5 us | 3,2 us | 3,2 ms | 3,2 ms | 48% |
| 144 | framepacer | 0,6 us | 2,9 us | 6,9 ms | 6,9 ms | 40% |
| 144 | RTSS padrão | 437,0 us | 1321,7 us | 2,3 ms | 3,0 ms | 65% |
| 280 | FrameTempo, corte de 13% | 0,4 us | 2,5 us | 3,1 ms | 3,1 ms | 95% |
| 280 | framepacer | 0,4 us | 17,9 us | 3,5 ms | 3,6 ms | 90% |
| 280 | RTSS padrão | 421,0 us | 1354,7 us | 2,3 ms | 3,0 ms | 111% |

A latência vai da leitura do input até a entrega do quadro ao Windows; não inclui o monitor.
Onde o FrameTempo perde: o RTSS padrão tem latência média menor, porque entrega cada quadro assim que fica pronto, fora do ritmo; e o framepacer gasta um pouco menos de CPU a 144 e 280 FPS.
Os cortes da tabela são justos para esta carga; num jogo real, use o que o Auto-tune escolher.

`node .perf/bin/ratchet.mjs measure` e depois `check`, num terminal de administrador, acusam qualquer piora.

## Compilar

Requer o SDK do .NET 10 e, para o benchmark, o Visual Studio Build Tools 2022 com C++:

```
dotnet build src -c Release -o dist
benchuild.cmd dist
```

## Como funciona

O FrameTempo não injeta nada no jogo.
Ele grava perfis pela API de `RTSSHooks64.dll` e pelas chaves de espera do arquivo de perfil, e lê o FPS da memória compartilhada `RTSSSharedMemoryV2`, ambas descritas no SDK que vem com o RTSS.
Quem entra no jogo é só a DLL original e assinada do RTSS; se um anticheat a recusar, o FrameTempo também não limita aquele jogo.
