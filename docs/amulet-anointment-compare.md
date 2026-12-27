# Amulet anointment, Guia, EE2 e Vaal

Data: 2026-12-27. Só leitura e proposta, nada implementado nesta rodada.

Item da foto: Distorted Amulet, Normal, ilvl 80, Allocates Redblade Discipline, Allocates Leeching Toxins, -1 Suffix Modifier allowed. Nosso overlay abriu com os três desmarcados, 10000 matched, Suggested 0.7 Exalted, Quick 0.4, Fair 1.1, listagens a 1 Exalted ilvl 80.

## Receitas dos dois anoints

- Redblade Discipline: Liquid Despair, Liquid Despair, Diluted Liquid Greed.
- Leeching Toxins: Diluted Liquid Greed, Concentrated Liquid Suffering, Concentrated Liquid Suffering.
- Nenhum usa Concentrated Liquid Isolation, Potent Liquid Ferocity ou Potent Liquid Contempt, que são os três óleos que EE2 e Guia tratam como caros o bastante para o anoint contar no preço de um amuleto ou anel modificável.

Isso não quer dizer que o par não importa neste item. Distorted Amulet é base especial que cai com dois notables instilled aleatórios e -1 Suffix Modifier allowed. O valor de mercado pode estar na combinação dos dois, mesmo com receita barata de cada um isolado, porque um amuleto comum não reproduz esse par do mesmo jeito.

## EE2

Amuleto Normal cai no preset exact. Nesse preset:

- Busca base exata Distorted Amulet, rarity normal, ilvl mínimo 80, não corrompido.
- Enchant e implicit nascem ligados. Os dois Allocates entram, e -1 Suffix Modifier allowed entra como implicit.
- A regra de anoint barato escondido não é aplicada no preset exact. Ela só roda no preset pseudo de item modificável, em geral magic ou rare.
- No preset pseudo, a regra procura só o primeiro filtro com óleos. Se o primeiro for barato, esconde e desliga esse um. Um segundo Allocates continua ligado pelo default de opção. Se o primeiro for caro, fica ligado. Em item com talisman tier, o primeiro é forçado ligado.
- Em magic ou rare comum com um anoint, anoint barato fica fora porque comprador pode refazer. Anoint com Isolation, Ferocity ou Contempt fica dentro.

Resultado para a foto: EE2 protege o par e o implicit. É o mais estreito dos três neste item.

## Guia do Exilado

- Busca base exata Distorted Amulet, rarity normal, ilvl mínimo 80, não corrompido, mirrored e sanctified fora.
- Allocates nasce ligado como opção enchant, mas a regra de anoint roda em todo preset de amuleto e anel não corrompido, mirrored ou sanctified.
- Como os dois anoints são baratos pela lista de óleos caros, os dois são desligados e escondidos. A regra trata cada Allocates, não só o primeiro.
- Se um anoint usar Isolation, Ferocity ou Contempt, ele é ligado. Corrompido, mirrored ou sanctified não passa pela regra de desligar barato.
- O implicit -1 Suffix Modifier allowed nasce desligado em item Normal e não entra na query padrão. A base exata já carrega esse implicit, então ele é redundante para separar Distorted de outras bases, mas não separa variações futuras da mesma base.

Resultado para a foto: Guia precifica piso da base Distorted ilvl 80, sem o par. Parecido com o nosso resultado, mas por regra de óleo barato, não por falta de stat.

## Vaal Value atual

- Allocates é weak_off no parser e também fica fora da competição do núcleo de valor. Todo Allocates nasce desmarcado, caro ou barato, um ou dois, modificável ou não.
- A entrada desliga todos os mods e a seleção de núcleo só religa explicit forte em rare. Enchant e implicit não competem. Por isso os dois Allocates e o -1 Suffix abriram desmarcados.
- Item Normal cai em base mode: type exato Distorted Amulet, rarity normal, ilvl mínimo 80, não corrompido, mirrored e sanctified fora.
- Ponto crítico: em base target normal, a query descarta todos os stat filters. Mesmo se Leonardo marcar Allocates ou implicit na mão e buscar de novo, eles não entram enquanto o alvo continuar normal. A tela mostra checkbox, mas a busca ignora.
- Suggested 0.7 Exalted da foto é preço de piso da base ilvl 80, não preço do par Redblade mais Leeching.

Resultado para a foto: nosso abre demais igual ao Guia no resultado, e pior na correção manual, porque marcar não muda a query em Normal.

## Ao vivo

Tentei ler o índice oficial de stats para montar busca com e sem Allocates. A primeira leitura cortou e a segunda voltou 403. Parei sem repetir, sem loop. Nenhum matched ou preço novo foi inventado. A leitura ao vivo nossa é a foto: 10000 matched e listagens a 1 Exalted. A comparação de query é do código dos três motores.

## Conclusão

Leonardo tem razão no mecanismo: preço muda conforme anointment, principalmente quando o óleo é caro ou quando o item tem dois notables que formam a identidade da base. EE2 e Guia já sabem disso e usam custo de óleo como corte. Nosso ignora todos.

Neste item específico, os dois anoints isolados são baratos, então Guia desligar os dois é coerente com a regra dele. Mas Distorted com dois notables é caso especial de base, e EE2 exact protege o par. Nosso deveria proteger esse caso também, sem marcar todo anoint barato em amuleto rare comum.

## Proposta, sem implementar ainda

1. Dados de receita por Allocates no nosso índice, comportamento próprio: anoint com Isolation, Ferocity ou Contempt nasce marcado fora do teto de 4, máximo 2 Allocates. Anoint barato em amuleto ou anel modificável nasce desmarcado e visível, sem esconder.
2. Dois Allocates no mesmo item, ou base especial de dois notables como Distorted Amulet, marcam os dois independente do óleo. O par é a identidade comparável.
3. Corrompido, mirrored, sanctified ou unmodifiable marca Allocates mesmo barato, porque comprador não refaz igual.
4. Normal base mode deixa de descartar stat marcado. Enchant e implicit marcados entram na query junto de type exato, rarity normal e ilvl mínimo. Sem isso, checkbox em item Normal continua mentindo.
5. Implicit de modifier allowed continua desmarcado quando a base exata já carrega ele, mas pode ser marcado na mão e precisa entrar se marcado. Em base com variação de prefixo e sufixo, avaliar marcar quando ele separar comparáveis da mesma base.
6. Se anoint barato ficar fora, Suggested continua preço de base e a tela pode mostrar o óleo do anoint para Leonardo decidir marcar. Sem relaxamento escondido e sem esconder filtro.

Risco: marcar par raro pode zerar matched em combinação sem mercado. Isso é zero honesto, com desmarcar visível em um clique. Não relaxar sozinho.

## Implementado, superior aos dois

Liquid só critério interno, tela só Allocates checkbox visível. Mapa de 960 notables com receita de 3 líquidos e option value oficial. Preço dos líquidos na liga selecionada, Currency Exchange primário e poe.ninja fallback, cache 15 minutos com teto de 13 líquidos, refresh em background sem atrasar Ctrl+D e sem atropelar edição do usuário. Custo de receita maior ou igual a 0,5 Divine marca Allocates fora do teto de 4, máximo 2. Sem preço ao vivo, fallback Isolation, Ferocity e Contempt. Preço ao vivo manda nos dois sentidos, óleo caro que barateou na liga desmarca, receita barata que encareceu marca. Barato simples desmarcado visível. Dois Allocates ou base Distorted marcam os dois independente do óleo. Corrompido, mirrored, sanctified ou unmodifiable marca mesmo barato. Normal base mode aceita stat marcado na query, checkbox vale. Implicit modifier allowed desmarcado quando base exata carrega, entra se marcado.

Erro maior encontrado na implementação: Allocates nem mapeava stat, texto oficial Allocates # nunca casava o nome impresso, marcar não buscava nada em nenhum item. Corrigido para enchant.stat_2954116742 com option value do notable.

## Teste 10 itens, três motores

Defaults Allocates por regra de código de cada motor, outros filtros isolados iguais. Ao vivo espaçado de 3 em 3 segundos, parou em 429 no terceiro caso, sem repetir e sem inventar matched dos restantes.

| Item | Vaal | EE2 | Guia | Ao vivo |
|---|---|---|---|---|
| Rare barato Conservative Casting | desmarcado visível | desmarcado escondido | desmarcado escondido | 10000 nos três, primeiro 1 Exalted |
| Rare Isolation, Void | marcado | marcado | marcado | 29 nos três, primeiro 3 Exalted |
| Rare Ferocity, Magnum Opus | marcado | marcado | marcado | Vaal e EE2 267, primeiro 1 Divine, Guia 429 |
| Rare Contempt, Dominion | marcado | marcado | marcado | não rodou, 429 |
| Par Distorted barato | dois marcados | dois marcados exact | dois desmarcados | não rodou, 429 |
| Corrompido barato | marcado | marcado | marcado | não rodou, 429 |
| Magic barato | desmarcado visível | desmarcado escondido | desmarcado escondido | não rodou, 429 |
| Normal simples barato | desmarcado visível | marcado exact | desmarcado | não rodou, 429 |
| Mirrored barato | marcado | marcado | marcado | não rodou, 429 |
| Rare par caro Void e Dominion | dois marcados | primeiro tratado, segundo ligado | dois marcados | não rodou, 429 |

Divergências esperadas do superior: barato visível em vez de escondido, par Distorted protegido contra Guia, normal simples barato desmarcado contra EE2 exact, custo dinâmico por liga contra lista fixa dos dois.
