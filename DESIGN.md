# Design

Para quem joga e quer um limite de FPS sem pensar em mais nada.
A tarefa principal é escolher o jogo e o limite, então o valor do limite é o que mais chama atenção na janela.

## Composição

- **Barra lateral:** filtro, jogos e um único botão, **Add game**, que oferece os jogos abertos e a escolha de um arquivo.
- **Painel de ajustes:** uma linha por ajuste, com os rótulos numa coluna e os controles na outra.
- **Painel ao vivo:** números, linha do tempo do quadro e gráfico; sem jogo aberto, diz por que está vazio.
- **Três linhas verticais** (borda dos painéis, texto, controles) em `src/layout.rs`; nada se alinha fora delas.

## Cor

As cores ficam no começo de `src/paint.rs`.

- **Verde (`ACCENT`):** só para o que está ligado, em foco ou é dado do jogo. O botão **Add game** fica verde apenas quando não há jogo nenhum.
- **Vermelho (`DANGER`):** só para valor recusado.
- **Quase preto:** a hierarquia vem de três tons, `CANVAS`, `PANEL` e `CONTROL`, sem sombras.
- **Texto com contraste de 4,5:1 ou mais** sobre o fundo real; o que está desativado é a exceção.

## Texto

- **Interface em inglês**, com frases curtas que cabem na largura mínima da janela.
- **Segoe UI:** 13 para apoio, 14 para controles, 20 seminegrito para o título e o limite, 24 para os números ao vivo.
- **Ícones** só do Segoe MDL2 Assets, sempre com texto ao lado ou uma coluna própria.

## Comportamento

- **Controles nativos do Windows**, pintados por nós: teclado e leitores de tela funcionam sem código extra. Campos e listas precisam de um rótulo oculto criado antes deles.
- **Sem animação:** cada mudança aparece na hora, e o programa não gasta CPU enquanto se joga.
- **Remover acontece na hora e pode ser desfeito**, sem pergunta de confirmação.
