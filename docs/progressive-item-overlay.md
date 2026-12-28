# Overlay de item progressivo

Pedido de Leonardo em 2026-12-28: Ctrl+D não deve parecer parado até tudo chegar junto. O que ficar pronto aparece, sem preço provisório.

## Ordem de chegada

1. Item e mods aparecem assim que o clipboard é parseado.
2. Arte embutida ou cache aparece no mesmo frame. Arte de rede, skill, runas, trend e rates do header rodam em paralelo com a busca.
3. Search POST volta com total e id. Overlay mostra matched e estado de fetch.
4. Primeiras duas páginas de fetch voltam. Se ainda houver páginas extras por vendedor repetido, essas listagens aparecem com estado Loading more listings.
5. Páginas extras terminam, amostra completa é parseada com rates finais e só então Suggested, Quick e Fair aparecem.
6. Ícones de listagem, moeda, runa e skill continuam chegando depois, no máximo dois downloads de ícone ao mesmo tempo em todo o app.

Search POST e fetch continuam em sequência porque fetch precisa dos ids do POST. Nenhuma query especulativa, nenhum cache de preço, nenhum Suggested parcial.

## Bloqueios removidos

A v0.4.169 fazia arte, trend, skill, runas e rates do header esperarem a busca viva terminar. Isso protegia a rede, mas fazia o overlay parecer síncrono. Agora esses trabalhos rodam junto, com cap global de dois downloads de ícone e geração conferida antes de pintar. Trocar de item cancela jobs não iniciados e descarta resultado antigo.

Unique com candidato único também não espera arte oficial para começar a busca. Nome resolve, arte baixa em paralelo e busca começa.

Rates poe.ninja já rodavam em paralelo com o POST. Agora o canal permite usar rates prontas na primeira página sem bloquear nela. Se rates ainda não chegaram, primeira página usa rates salvas só para conversão visual das linhas, e a amostra final reparseia com rates finais antes do Suggested.

## Timings de referência

Log de 2026-12-28 antes desta mudança, mediana e p90 em ms:

| Versão | Search POST | Fetch | Price ready |
|---|---:|---:|---:|
| antes da 0.4.163 | 1045, 1485 | 554, 1038 | 1482, 2308 |
| 0.4.168 | 2718, 2871 | 2212, 2278 | 4930, 5149 |

Novo log esperado: phase=search, phase=first_page_ready quando houver extras, phase=fetch, phase=price_ready. First page ready deve ficar perto de search mais primeira página, antes das extras. Sem extras, listings e Suggested chegam juntos porque a primeira amostra já é a completa.

## Prova pendente

Windows de Leonardo: Ctrl+D em item com arte não cacheada, trend e listagens de vendedor repetido. Conferir mods primeiro, arte e trend chegando, matched depois do POST, primeiras listagens antes das extras, Suggested só no fim, troca rápida de item sem arte ou listagem antiga.
