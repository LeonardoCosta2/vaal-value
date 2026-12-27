# Tablet uses remaining, Guia vs EE2 vs Vaal

Data: 2026-12-27. Nada implementado, aguardando aprovação do Leonardo.
Leitura de código dos três, clones de estudo em ~/workspace/research,
Guia só leitura pela licença restritiva, comportamento descrito com
palavras próprias. Ao vivo espaçado na Trade API, liga Conquerors of
Wraeclast, status securable, sem repetir em loop.

## Resposta curta

Tablet com 10 uses remaining está protegido nos três motores. Uses
nasce marcado com min exato 10 e sem max, então anúncio com 1, 5 ou 9
uses não entra na busca e não arrasta o preço para baixo. O furo é o
contrário: tablet gasto, com menos de 10 uses, busca min igual ao
dele e aceita tablet cheio de 10 uses, que vale mais. Nenhum dos três
normaliza preço por uso no Suggested ou na lista.

## Como cada um trata

### Vaal Value v0.4.129

- Tipo exato da base, Ritual Tablet, Breach Tablet e afins, rarity
  rare ou magic, corrupted, mirrored e sanctified false.
- Uses remaining vira linha pseudo marcada sempre, min igual ao valor
  do item, max vazio. Tablet 10 busca min 10, tablet 5 busca min 5.
- Mods: seleção por base tipo Guia, forte primeiro, no máximo 3,
  fraca só sem forte, todos quando nenhuma lista casa. Ritual forte
  inclui omens, rerolls, random, tribute gain, defer, monster rarity
  e pack. Min exato em todo mod de tablet, sem banda.
- Suggested precifica as listagens como vieram, sem dividir por uses
  nem ponderar uses do anúncio contra uses do item.

### Guia do Exilado

- Uses nasce marcado, min igual ao valor, max nulo, inclusive tablet
  não identificado. Contagem é valor exato, sem banda de range, e
  tablet tem range fixo, mod também min exato.
- Mods: mesma seleção forte e fraca por base, máximo 3, que o nosso
  copiou como comportamento. Implicit fora, uses pseudo dentro.
- Sem Suggested próprio comparável ao nosso, lista é a leitura.

### Exiled Exchange 2

- Preset exact para tablet, range zero, todos os mods marcados,
  implicit escondido, uses pseudo marcado com min igual ao valor.
- Sem max no uses, igual aos outros dois. Não marca só 3, marca tudo,
  então estreita mais nos mods e pode zerar mais fácil em tablet forte.
- Sem Suggested, primeira linha pode ser qualquer uses acima do min.

## Ao vivo, Ritual Tablet rare sem filtro de mod

Só tipo, rarity rare, não corrompido e uses, para isolar o efeito:

- uses min 1: total no teto 10000, primeira linha 4 Chaos com 3 uses,
  depois 5 Chaos quase tudo 10 uses, um 7 uses no meio.
- uses min 5: total no teto 10000, primeiras 5 Chaos com 6, 9 e
  10 uses misturados.
- uses min 10: total no teto 10000, primeiras 4, 4, 5 Chaos, tudo
  10 uses. Nenhum uses menor entrou, proteção provada.
- uses exact 5, min 5 max 5: total 392, primeiras 1, 1, 1, 1, 2
  Chaos, tudo 5 uses. Sem mod, tablet gasto vale bem menos que cheio.

## Ao vivo, Ritual forte tipo Godless Dictate

Rarity de item 10, pack 7, defer 27, mudando só uses:

- uses min 10: total 35, primeiras 3, 5, 5, 7, 7, 10 Chaos, tudo
  10 uses.
- uses min 5: total 35, mesmas primeiras linhas, tudo 10 uses. Ou
  seja, precificar um tablet de 5 uses por essa busca lê preço de
  tablet cheio, inflado para o item gasto.
- uses exact 5: total 0. Exact puro zera em tablet forte gasto,
  porque quase ninguém vende tablet forte já gasto com os mesmos mods.
- uses min 1: total 34 na leitura, primeiras 5 Chaos 10 uses, número
  mexeu entre buscas por anúncio vendido ou securable, não é defeito
  de filtro.

## Conclusão

Quem protege tablet cheio de 10 uses: os três, igual. Quem protege
tablet gasto de ser precificado como cheio: nenhum. Nosso abre demais
só nesse sentido, e EE2 e Guia abrem igual. A diferença entre os
três em tablet é mod, EE2 marca tudo, Guia e Vaal marcam até 3 fortes.

## Proposta, sem implementar

Não trocar min por exact puro, porque exact 5 zerou no teste forte.
Proposta em duas partes:

1. Manter query min igual aos uses, para não zerar e manter paridade.
2. No Suggested de tablet com menos de 10 uses, ponderar cada
   listagem pela razão uses do item dividido por uses do anúncio,
   quando o uses do anúncio vier na leitura. Tablet 5 uses com
   comparável 10 uses a 10 Chaos entra na amostra como cerca de
   5 Chaos, rotulado na tela como preço ajustado por uses. Listagem
   sem uses legível entra sem ajuste ou fora da amostra, nunca chute.
   Tablet 10 uses não muda nada, razão 1 ou menor nunca infla.

Alternativa mais simples e mais dura: max igual aos uses só quando
uses menor que 10, aceitando zero frequente em tablet forte gasto,
com o usuário desmarcando ou editando Max na caixinha visível.
Recomendação é a ponderação, porque mantém busca viva e corrige o
preço, que é onde o uses realmente muda o valor.
