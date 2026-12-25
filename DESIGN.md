# Design

Para quem joga e quer um limite de FPS sem pensar em mais nada.
A janela é a própria lista de jogos: cada jogo é uma faixa, e o ícone dele se arrasta até o limite.

## Composição

- **Largura fixa de 380**, altura do tamanho do conteúdo, sem a barra de título do Windows. Acima de nove jogos, a lista rola.
- **Uma faixa por jogo:** ícone, nome e, ao lado, o número, que se edita. **All other games** é a última.
- **Arrastar até o começo desliga o limite.** Não há chave separada.
- **Escala igual em todas as faixas**, de 30 a 240 ou até o fim de escala que o limite ou o monitor pedir, para os limites se compararem.
- **Rodapé:** **Add game** e o modo do jogo selecionado. O menu do modo, que o clique direito na faixa também abre, explica cada um e remove o jogo.
- **Barra de título:** o FPS e a latência do jogo aberto.
- **Riscos na faixa:** por onde o FPS passou nos últimos segundos. Um risco só, junto da linha, é movimento liso.

## Marca

- **Uma linha de luz com uma seta que ela segura**, em aço sobre grafite: o quadro sobe até o limite e para ali.
- `assets/logo.py` a desenha e gera o `.ico` e o `.png`. Abaixo de 48 px os traços engrossam.

## Cor

As cores ficam no começo de `src/paint.rs`.

- **Quase preto**, com as faixas e os blocos um tom acima.
- **A cor de cada faixa vem do ícone do jogo:** o programa não tem uma cor de destaque própria.
- **Luz fria (`LIGHT`):** a linha do limite e o foco do teclado.
- **Vermelho (`DANGER`):** só para valor recusado.
- **Texto com contraste de 4,5:1 ou mais** sobre o fundo real.

## Texto

- **Interface em inglês**, com frases curtas.
- **Segoe UI Variable** (Segoe UI no Windows 10): 13 no texto, 12 no rodapé e na barra de título, 17 no número.
- **Ícones** só do Segoe MDL2 Assets, com texto ao lado ou nome para leitores de tela.

## Comportamento

- **Controles nativos do Windows**, pintados por nós: a faixa é um controle deslizante, então as setas, Page Up e Page Down funcionam, e Delete remove o jogo.
- **O limite só é gravado ao soltar** o mouse ou a tecla: cada gravação custa um quadro lento ao jogo.
- **Um jogo que nunca teve limite entra no Precise**, e não no Async que o RTSS usa por padrão.
- **Sem animação, e só se redesenha o que mudou**, para não gastar a CPU do jogo.
- **Remover acontece na hora e pode ser desfeito**, sem pergunta de confirmação.
