# Verisium, Augmentation falso na v0.4.180 em 2026-12-28

## Relato e log

Leonardo reabriu o mesmo pilar na v0.4.180. O painel mostrou tres linhas: Vorana's Saga, Greater Exalted e Greater Orb of Augmentation. O pilar nao tinha Augmentation.

Log do PC, 00:00:48 UTC, 21:00 local:

- OCR 30 linhas, scroll Bottom, segunda leitura 3 recompensas igual a primeira.
- Vorana's Saga x1, line 1, x 0.0, y 0.0.
- Greater Exalted Orb x3, line 2, x 0.0, y 0.0.
- Greater Orb of Augmentation x1, line 7, x 0.0, y 0.0.

## Causa

A v0.4.180 tentou filtrar pela coluna do painel, mas o script PowerShell lia BoundingRect da linha OCR. Windows.Media.Ocr nao expoe BoundingRect em OcrLine. Quem carrega BoundingRect e cada OcrWord. PowerShell nao errou: propriedade ausente virou nulo, a conta virou 0.0, e toda linha ganhou posicao falsa no canto da captura.

Com ancora e linhas todas em 0,0, o filtro de coluna aceitou tudo. O Augmentation de fora do painel, loot, chat, tooltip ou fundo, entrou como recompensa. A posicao exata dele nao da para provar pelo log da v0.4.180, porque a posicao registrada era o zero falso. O mecanismo esta provado pelas tres linhas em x 0.0 e y 0.0.

## Correcao geral, v0.4.181

- OCR une os retangulos das palavras de cada linha e emite y, x, largura e altura reais.
- Geometria zero, negativa ou degenerada vira posicao ausente, nunca ancora no canto da tela.
- Cabecalho ou subtitulo posicionado define limites do painel: esquerda, topo, direita e fundo. Linha fora dos limites, inclusive mesma coluna abaixo do painel, nao reconhece. Com painel posicionado, linha sem retangulo valido tambem nao reconhece.
- Cabecalho mal lido nao esvazia o painel. Sem ancora posicionada, as linhas reais do painel formam um cluster denso de sequencia e coluna. Linha isolada depois, como o Augmentation na linha 7 apos recompensas nas linhas 1 e 2, sai.
- Log passa a registrar quantas linhas OCR tem posicao valida e os limites do painel, sem texto bruto de OCR.

## Testes

Fixture exata do log: Vorana linha 1, Greater Exalted x3 linha 2, Augmentation linha 7, todas as posicoes zero. Resultado: so Vorana e Greater Exalted. Fixture com cabecalho mal lido e geometria real mantem a coluna do painel e exclui Augmentation longe. Fixture posicionada exclui Augmentation a esquerda, a direita e na mesma coluna abaixo do painel. Teste do parser confirma geometria zero como posicao ausente e do script confirma retangulos das palavras.

Suite completa verde na publicacao, Cargo.lock sincronizado em 0.4.181.

## Prova pendente

Windows do Leonardo: atualizar para v0.4.181, Alt+E no mesmo pilar se ainda estiver aberto ou em outro pilar com Saga e Greater. Esperado: Vorana e Greater Exalted, sem Augmentation. Rolar e Alt+E de novo ate BEST PICK sem linha de fora.
