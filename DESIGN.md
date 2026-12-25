# Design

Para quem joga e quer um limite de FPS sem pensar em mais nada.
A janela é um instrumento: um anel que se gira até o limite, com o FPS real do jogo num anel fino por dentro.

## Composição

- **Tamanho fixo**, 920 x 600, sem a barra de título do Windows.
- **Barra lateral:** a marca, os jogos com ícone, nome e limite, os avisos e **Add game**.
- **Ao lado, tudo entre as mesmas duas margens:** nome do jogo e chave, mostrador, números ao vivo e os quatro modos.
- **Mostrador:** o anel vai de 30 a 240, ou até o fim de escala que o limite ou o monitor pedir. O número no centro se edita.
- **Faixa de quadros:** cada barra é o mais demorado de 16 quadros. Barras iguais são movimento liso; um pico fica branco.

## Marca

- **O anel do mostrador** com o puxador branco, sobre âmbar, em `assets/`. Até 32 px o traço é mais grosso.

## Cor

As cores ficam no começo de `src/paint.rs`.

- **Âmbar (`ACCENT`):** o limite ligado, o jogo aberto e os quadros na hora.
- **Branco:** o que é medido (o anel do FPS real) e o que saiu do esperado na faixa de quadros.
- **Vermelho (`DANGER`):** só para valor recusado.
- **Quase preto e neutro:** a barra lateral e os blocos sobem um tom em vez de ter borda.
- **Texto com contraste de 4,5:1 ou mais** sobre o fundo real; o que está desativado é a exceção.

## Texto

- **Interface em inglês**, com frases curtas.
- **Segoe UI Variable Display** nos números e no título (Segoe UI no Windows 10); Segoe UI 13 e 14 no resto.
- **Ícones** só do Segoe MDL2 Assets, com texto ao lado ou nome para leitores de tela.

## Comportamento

- **Controles nativos do Windows**, pintados por nós: o mostrador é um controle deslizante, então as setas, Page Up e Page Down funcionam.
- **O limite só é gravado ao soltar** o mouse ou a tecla: cada gravação custa um quadro lento ao jogo.
- **Sem animação, e só se redesenha o que mudou**, para não gastar a CPU do jogo.
- **Remover acontece na hora e pode ser desfeito**, sem pergunta de confirmação.
