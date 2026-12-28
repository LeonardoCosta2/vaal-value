# Verisium, Vorana's Saga virando Greater Augmentation em 2026-12-28

## Relato e log

Leonardo: pilar com 1 Vorana's Saga e 3 Greater Exalted, painel mostrando Greater Exalted e Greater Augmentation.

Log do PC, horario UTC, 20:48 local:

- 23:48:31 Alt+E, captura 2560x1440, OCR 31 linhas, scroll Top.
- Segunda leitura: 2 recompensas, igual a primeira.
- Reconhecidas: Greater Exalted Orb x3 e Greater Orb of Augmentation x1, parcial verdadeiro.
- 23:48:37 Alt+E de novo, OCR 27 linhas, segunda leitura igual, mesmo resultado.

Nao foi merge antigo nem quantidade errada: Greater Exalted x3 estava certo nas duas leituras. O OCR bruto nao fica no log por privacidade, entao a linha exata da tela nao da para provar. O mecanismo que aceitou, sim.

## Causa

Captura de tela inteira do jogo. A v0.4.179 fechou universo de recompensa e formato de linha, mas texto fora do painel em formato exato de linha, loot no chao, chat ou tooltip, ainda reconhecia como recompensa. Ao mesmo tempo, nome curto como Vorana's Saga, 11 letras normalizadas, so tolerava 1 erro de OCR no fuzzy e nenhum ruido ao redor do nome no formato de linha. Linha da Saga mal lida sumia e texto de fora entrava no lugar.

## Correcao geral, v0.4.180

- OCR passa a emitir x e y de cada linha, fracao da captura.
- Ancora de painel: linha Verisium Remnant, Verisium Pillar ou Choose a reward com posicao define a coluna do painel. So linha nessa coluna, abaixo da ancora, reconhece. Loot e chat fora da coluna nunca entram. Sem ancora com posicao, sem filtro, falha de OCR no cabecalho nunca esvazia o painel.
- Nome exato com ate 3 caracteres de ruido de OCR ao redor ainda e linha de recompensa. Frase continua fora, o texto extra de frase e muito maior que 3 caracteres.
- Fuzzy de nome curto: 2 erros tolerados quando comeco e fim do nome leram limpos, caso Saga com miolo mal lido. Linha quebrada sozinha, Greater Exalted sem Orb, continua sem casar. Empate fuzzy continua sem preco.
- Log de reconhecidas ganha linha, x e y de cada recompensa, sem texto bruto de OCR. Proxima divergencia mostra de onde da tela cada linha veio.
- Quantidade, merge de scroll, BEST VISIBLE e segunda leitura sem mudanca. Ambiguidade continua sem preco inventado.

## Testes

Fixture do caso: ancora do painel, Greater Exalted x3 e Saga com 2 erros no miolo dentro da coluna, Greater Augmentation em loot a esquerda e em chat a direita. Resultado: Vorana's Saga e Greater Exalted x3, Augmentation fora. Ruido de glifo ao redor do nome reconhece. Sem ancora, fallback mantem as linhas.

Suite completa verde na publicacao, Cargo.lock sincronizado em 0.4.180.

## Prova pendente

Windows do Leonardo: atualizar para v0.4.180, Alt+E em pilar com Saga e Greater, conferir Saga presente e nenhum item de fora do painel, rolar e Alt+E de novo para acumular ate BEST PICK.
