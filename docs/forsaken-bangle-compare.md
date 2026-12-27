# Forsaken Bangle, três motores

Data: 2026-12-27. Item da foto: Amethyst Charm ilvl 81, Unique, +18% Chaos Resistance, Duration 19, prevent 50, 0 matched, aviso 1 new modifier.

## Causa

Era problema nosso, em duas partes.

1. +18% Chaos Resistance é efeito da base Amethyst Charm, não suffix roll. Nosso parser lia a linha simples da seção Lasts e Consumes como Suffix conhecido, marcava min 16 e buscava explicit Chaos Resistance num unique que não tem esse explicit. Isso zerava.
2. Duration 19 era o new modifier. O texto genérico increased Duration não existe no índice oficial data/stats com esse template. Sem mapa, ele ficava fora da query. Ao vivo, sem ele, a busca achou 2749 cópias desde 8 Exalted. Charm Effect Duration é outro stat, suffix de charm magic, e zerou o mesmo teste. O id certo do charm é explicit.stat_2541588185: min 18 achou 1918 desde 10 Exalted ao vivo.

O trigger Used when também saía como linha Implicit unmapped. Ele vem com a base exata e não é filtro.

## Três motores

| Motor | Nome e base | Base effect +18 | Trigger | Duration 19 | Prevent 50 fixo | Quality e corrupted |
|---|---|---|---|---|---|---|
| Vaal antes | Forsaken Bangle, Amethyst Charm | Suffix marcado min 16, erro | Implicit unmapped | Unique marcado min 18, mas unmapped fora da query | Unique desmarcado min 45 | Sem quality, not corrupted |
| Vaal corrigido | Forsaken Bangle, Amethyst Charm | Fora, identidade da base | Fora, identidade da base | Unique marcado min 18, id explicit.stat_2541588185 | Unique desmarcado, nome e base carregam o fixo | Sem quality, not corrupted |
| EE2 | Unique por nome e base, categoria flask.charm no preset | Efeito da base, não é roll buscável | Identidade da base | Variável unique, faixa 15 a 25, min pela faixa | Fixo desmarcado | Quality charm só de 10 para cima, limpo exclui corrompido |
| Guia | Unique por nome e base, categoria nula | Efeito da base, não é roll buscável | Identidade da base | Variável unique, min pela faixa | Fixo desmarcado | Quality charm de 10 para cima, limpo exclui corrompido |

## Correção geral

- Seção inerente de flask e charm, marcada por Lasts, Consumes, Recovers ou Currently has: linha simples sem brace header é efeito da base, nunca modifier buscável.
- Trigger Used when em flask e charm sai da lista, a base exata já carrega.
- Duration genérico mapeia por classe: Charms para explicit.stat_2541588185, Flasks para explicit.stat_1256719186. Charm Effect Duration continua sendo o suffix próprio de charm magic.
- Fixture Forsaken Bangle trava os três pontos e o id.

## Ao vivo

Buscas espaçadas pelo próprio motor, sem repetir em bloqueio, nenhum bloqueio nesta rodada:

- Sem Duration na query: 2749 matched, primeiro 8 Exalted.
- Charm Effect Duration min 18: 0, stat errado.
- Duration id do charm min 18: 1918 matched, primeiro 10 Exalted.

Mercado tem o item de sobra. O zero da foto era nosso.
