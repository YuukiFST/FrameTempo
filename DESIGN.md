# Design

Para quem joga e quer um limite de FPS sem pensar em mais nada.
A janela é um instrumento com uma peça só: um anel que se gira até o limite, e o FPS real do jogo marcado no mesmo anel.

## Composição

- **Tamanho fixo**, 720 x 500, sem a barra de título do Windows: não há conteúdo que ganhe com mais espaço.
- **Faixa dos jogos:** só ícones, tirados do executável; o nome e o limite aparecem na dica. Sem ícone, as iniciais.
- **Mostrador:** riscos acesos até o limite, o puxador no limite e um traço branco no FPS de agora. O número no centro se edita.
- **Ao lado:** FPS, tempo de quadro e latência; sem jogo aberto, uma frase diz por quê. Avisos entram embaixo, na mesma coluna.
- **Embaixo:** os quatro modos, com a explicação de cada um na dica.

## Cor

As cores ficam no começo de `src/paint.rs`.

- **Âmbar (`ACCENT`):** só para o limite ligado, o jogo escolhido e o jogo aberto.
- **Branco no anel:** só o FPS real, para não se confundir com o limite.
- **Vermelho (`DANGER`):** só para valor recusado.
- **Quase preto, puxado para o quente:** o fundo é um só, e os blocos sobem um tom em vez de ter borda.
- **Texto com contraste de 4,5:1 ou mais** sobre o fundo real; o que está desativado é a exceção.

## Texto

- **Interface em inglês**, com frases curtas.
- **Segoe UI Variable Display** nos números e no título (Segoe UI no Windows 10); Segoe UI 13 e 14 no resto.
- **Ícones** só do Segoe MDL2 Assets, sempre com dica e nome para leitores de tela.

## Comportamento

- **Controles nativos do Windows**, pintados por nós: o mostrador é um controle deslizante, então as setas, Page Up e Page Down funcionam.
- **O limite só é gravado ao soltar** o mouse ou a tecla: cada gravação custa um quadro lento ao jogo.
- **Sem animação, e só se redesenha o que mudou**, para não gastar a CPU do jogo.
- **Remover acontece na hora e pode ser desfeito**, sem pergunta de confirmação.
