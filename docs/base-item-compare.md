# Base item superior, 5 bases, 3 motores

Data: 2026-12-27. Guia e Exchange lidos no código dos clones de estudo, sem copiar código. Nosso testado em `base_item_five_bases_bow_ghoul_tiara_normal_fractured` e ao vivo espaçado na liga Conquerors of Wraeclast, status securable. Matched ao vivo só do nosso, os outros dois são default e query pelo código, sem inventar matched deles.

| Base | Exchange | Guia | Vaal superior | Ao vivo Vaal |
| --- | --- | --- | --- | --- |
| Bow Rare Gemini Bow ilvl 82, phys tier 2, gain cold tier 1, crit damage tier 3, attack speed tier 1 | Aba sim. Base exata, nonunique, ilvl 82, tier 1 e 2 com banda curta, crit damage tier 3 fora, propriedade pdps e crit entra, Empty total min 2, fractured false | Aba sim. Base exata, nonunique, ilvl 82, tier 1 e 2 banda 2%, crit damage fora, propriedade fora, Empty min 2, sem fractured | Aba sim. Gemini Bow exata, rare, ilvl 82, gain cold 40 exato, crit damage 35 exato mesmo tier 3, pdps 187.2 e crit 5 propriedade, phys e attack speed componentes desmarcados atrás do pdps, Empty total exato 2, fractured false. Bow forte não mistura outra base nem outra raridade | 0 |
| Staff Rare Voltaic ilvl 82, +5 chaos tier 1, more spell tier 3, desecrated gain chaos tier 1, fractured life kill tier 4, essence cast tier 1 | Aba sim por fractured. Base exata, nonunique, ilvl 81, +5 tier 1 banda, more tier 3 fora, desecrated fora, essence crafted fora, fractured entra, Empty Suffix min 1 | Aba sim por fractured. Base exata, nonunique, ilvl 81, +5 banda 2%, more, desecrated e crafted fora, fractured entra, Empty Suffix min 1, propriedade fora | Aba sim. Voltaic exata, rare, ilvl 81, +5 exato, more 74 exato, desecrated gain 49 família exata, fractured 38 família exata, essence vira crafted 43 família exata, Empty Suffix exato 1, fractured true | 0 na query fundida. A primeira forma com 3 grupos count voltou 400 too complex sem login |
| Tiara Magic Magus Tiara ilvl 82, ES 204, prefix increased ES tier 1, 1 socket na foto | Aba sim. Base exata, magic, ilvl 82, prefix tier 1 banda, propriedade ES entra, Empty Suffix min 1, socket comum sem filtro | Aba sim. Base exata, magic, ilvl 82, prefix banda 2%, propriedade ES fora, Empty Suffix min 1 | Aba sim. Magus exata, magic, ilvl 82, ES 204 propriedade entra de verdade, componente increased ES desmarcado, Empty Suffix exato 1, socket digitado 0 exige exatamente 0 | 2, contra 5 da foto antiga sem ES na query e sem socket exato |
| Belt Normal Utility Belt ilvl 80, implicit charm slot | Sem aba Base item para Normal. Preset exact busca base exata, normal, ilvl 80, implicit entra | Sem aba Base item para Normal. Busca normal exata fora da aba | Aba sim por ilvl alto. Utility Belt exata, normal, ilvl 80, implicit charm slot 1 marcado | 6053 |
| Body Rare Vile Robe ilvl 82, quality 23, ES 700, fractured flat ES tier 1, spirit tier 1, fire resistance tier 2 | Aba sim por fractured e quality excepcional. Base exata, nonunique, ilvl 82, fractured, spirit e fire tier 1 e 2 banda, propriedade ES entra, quality 23 desmarcada por ser Rare, Empty min 3 | Aba sim. Base exata, nonunique, ilvl 82, fractured, spirit e fire banda 2%, propriedade fora, quality 23 fora por ser Rare, Empty min 3 | Aba sim. Vile exata, rare, ilvl 82, ES 700 propriedade, spirit 55 e fire 40 exatos, quality 23 filtra mesmo Rare, fractured true, componente fractured ES desmarcado atrás do total, Empty total exato 3 | 0 |

## Leitura honesta

Divergência esperada e superior: Rare busca rare, nunca nonunique. Núcleo forte tier 3 entra. Desecrated, essence e fractured fortes são identidade com família exata. Propriedade Q20 marcada entra sem duplicar componente. Empty Modifier é exato min igual max, contando modifier allowed. Quality excepcional filtra também Rare. Socket comum é Any honesto, digitar 0 exige 0. Checkbox sempre vale, zero continua zero, sem relaxamento escondido.

Zeros do bow, Ghoul e robe são fixtures fortes com min exato em tudo, propriedade, empty exato e raridade própria. Zero honesto é melhor que misturar base fraca e precificar errado. Quem quiser abrir desmarca filtro na mão e busca de novo.

## Melhoria aplicada conforme o resultado

1. Grupo count com um filtro exato só vira filtro AND simples. Essência vira só crafted, sem gêmeo fractured. A query Ghoul saiu de 400 too complex sem login para 200 com total 0, sem relaxar nenhum filtro.
2. Seleção Pseudo e Base item ficam separadas por item. Trocar de aba restaura a marcação anterior de cada uma, em vez de destruir a marcação do usuário.

## Sugestão seguinte, não implementada

Diagnóstico de zero por etapas, mostrando qual filtro zerou, gastaria buscas extras e orçamento de rate limit. Só vale se Leonardo aprovar esse custo. Sem isso, zero continua zero e o usuário desmarca na mão.

## Pill

Opção A do mockup, chips juntos em trilho segmentado. Any, Prefix e Suffix no mesmo trilho, selecionado roxo translúcido com texto branco, sem borda roxa embaixo do nome, hover com fundo destacado e cursor pointer, respiro de 12px entre o trilho e a lista de preços. Abas Pseudo e Base item no mesmo desenho, sem underline roxo.
