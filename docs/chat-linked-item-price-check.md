# Item linkado no chat, price check

Data, 2026-12-28.

## Metodos do jogo

Hover em item proprio, stash, merchant, trade, ground com label e link no chat usa a mesma copia do jogo, Ctrl+C com tooltip ou link sob o cursor. O clipboard atual do PC foi lido com aprovacao e tinha texto padrao de item, Item Class, Rarity, nome, separadores e Item Level. Nao ha API publica de chat nem leitura de memoria necessaria.

Chat com caixa de texto aberta pode comer Ctrl+C como copia de texto selecionado, em vez de copiar o link. Fechar a caixa de entrada mantendo o link visivel e passar o mouse no link e o caminho limpo.

## Concorrentes, somente leitura

Exiled Exchange 2, Ctrl+D registra hotkey, limpa clipboard se tinha item, espera texto de item e envia Ctrl+C sem alternar modificador ja pressionado pelo jogador, so toca C. Nao tem OCR de item linkado, OCR e para outro recurso.

Guia do Exilado, Ctrl+D e omnikey enviam Ctrl+C com PoE2 em foco. Tambem aceita Ctrl+C do proprio jogador, vigia numero de sequencia do clipboard, Ctrl recente e PoE2 em foco, so le se sequencia mudar e texto parecer item. Copias de outros programas nao sao lidas.

PoE Overlay antigo, PoE1, copia item pelo clipboard e parseia secoes. Sem metodo especial de chat, OCR ou API de link.

## Vaal antes

Ctrl+D escrevia sentinel, enviava Ctrl pressionar, C, Ctrl soltar e outra soltura sintetica, mesmo com Ctrl fisico segurado do Ctrl+D. Isso podia perder tooltip do link ou virar C comum no chat. Ctrl+C manual nao abria price check. Falha mostrava instrucao generica de hover.

Log do PC nao tinha tentativa recente de item linkado para provar a causa exata. Ultimo Ctrl+D lido copiou item normal com sucesso.

## Vaal v0.4.168

Ctrl+D no link, se Ctrl fisico ja esta segurado, so toca C, sem pressionar nem soltar Ctrl sintetico. Se a primeira copia falhar, espera ate 800 ms o jogador soltar Ctrl e tenta Ctrl+C limpo. Sem Esc automatico, sem fechar chat, sem clique, sem memoria do jogo.

Ctrl+C manual no link, hook nao engole a tecla. So com PoE2 em foco, sem Alt ou Shift, arma vigia curta de 1,5 segundo do numero de sequencia do clipboard. Se sequencia mudar e texto for item PoE, abre o mesmo price check com esse texto, sem enviar copia sintetica. Texto comum e copia de outro programa fora dessa janela sao ignorados. Binding customizado Ctrl+C continua vencendo.

Fallback na tela, hover no item ou link, fechar caixa de entrada do chat, Ctrl+D, ou Ctrl+C no link.

## Prova pendente

Windows do Leonardo, link no chat com caixa fechada, Ctrl+D. Link no chat, Ctrl+C manual. Chat com caixa aberta deve falhar ou cair no fallback, sem digitar C no chat. Item normal, stash e merchant continuam Ctrl+D normal.
