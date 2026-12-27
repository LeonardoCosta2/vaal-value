# Exiled Exchange 2 vs Vaal Value, motor de busca e preco

Data da leitura: 2026-12-27. EE2 oficial: github.com/Kvan7/Exiled-Exchange-2, clone de estudo em ~/workspace/research/exiled-exchange-2, commit a025aebee21c7cda8076186806df482bba791204 de 2026-12-17, licenca MIT. Leitura de texto, sem executar codigo dele. Vaal Value em ~/workspace/vaal-value, estado v0.4.123. Nada foi implementado a partir desta analise. Comportamento descrito com palavras proprias.

## Conclusao curta

Os resultados dao diferentes porque os dois fazem perguntas diferentes ao trade, nao porque um leia a API errado.

O EE2 no preset principal, chamado pseudo, e uma tela manual: explicitos nascem desmarcados, so alguns pseudos e propriedades nascem marcados, raro busca categoria com rarity nonunique, e o min nasce com 10 por cento de folga. Ele nao tem score, nao tem teto de filtros e nao calcula Suggested. Ele mostra listagens.

O Vaal escolhe sozinho o nucleo de valor: score por classe, familia, tier e roll, teto de 4 candidatos contando pseudo, mins exatos, propriedade Q20 exata, raro com rarity rare e categoria, e calcula Suggested, Quick e Fair com protecao contra bait, cauda e anuncio parado.

Ou seja: EE2 default pergunta "qualquer item nao unique desta categoria que passe nestes totais com folga". Vaal pergunta "item raro desta categoria com estes nucleos de valor pelo menos iguais aos meus". Conjuntos comparaveis diferentes, precos diferentes. Isso e esperado na maioria dos itens.

## Tabela de diferencas provadas no codigo

| Mecanismo | EE2 | Vaal Value | Efeito |
|---|---|---|---|
| Defaults de explicito raro | Desmarcados no preset pseudo, independente de tier. Tier menor ou igual a 2 so marca no preset exato ou base | Score de nucleo marca ate 4 candidatos, tier entra no score, sem regra dura de tier | Maior causa em arma e caster: +5 skill, more damage, gain extra, cast speed nao entram sozinhos no EE2 |
| Teto de filtros | Nenhum. Pode ligar muitas propriedades e pseudos ao mesmo tempo | 4 candidatos do nucleo contando pseudo. Propriedade fica fora do teto | EE2 pode estreitar mais em hibrido com muitas defesas, Vaal pode estreitar mais no nucleo |
| Min | Banda de 10 por cento abaixo no pseudo, 2 por cento no exato, unique 10 por cento da largura do range | Exato em raro, magic, pseudo competidor e propriedade. Unique igual ao EE2, 10 por cento da largura | EE2 aceita roll pior no mesmo filtro, tende a comparavel mais barato |
| Raridade raro | nonunique | rare | EE2 pode trazer magic e normal junto |
| Base ou categoria raro | Categoria, base ignorada, salvo excecoes como cluster, charm, relic | Categoria tambem no raro comum. Base exata em magic, flask, charm, tablet, relic e unique nome mais base | Aqui os dois sao parecidos no raro. Nao e a causa principal |
| Busca ao abrir | Raro e magic comuns nao buscam sozinhos, usuario marca e busca | Item com checkbox tambem nao busca sozinho, hover no Search busca | Parecido. Diferenca e o que ja vem marcado |
| Pseudo elemental | Existe, marcado, min 90 por cento do total | Existe, compete pelos 4, min exato | Vaal mais duro |
| Pseudo chaos | Marcado, salvo fonte so de runa | Compete pelos 4, min exato, aceita implicit e runa | Parecido, Vaal mais duro no min |
| Pseudo life | Flat life mais 2 por Strength, marcado | Igual na formula, compete pelos 4, min exato | Formula igual |
| Pseudo mana | Flat mana mais 2 por Intelligence, desmarcado | Igual na formula, nunca marcado, nunca compete. Caso Fate Spire: EE2 mostrava 153, Vaal 89, Leonardo confirmou Vaal certo, nao mexer | Nao afeta default de nenhum dos dois. So aparece se usuario marcar |
| Pseudo movimento | Marcado se nao for so implicit | Compete pelos 4, min exato | Parecido |
| Pseudo ES e atributos | Desmarcados | Nunca marcados nem competem | Igual no default |
| Propriedade defesa | Q20 projetada, min 90 por cento, hibrido marca todas as defesas presentes | Q20 exata, min exato, Armour, Evasion e ES marcados, Ward e Block desmarcados | EE2 aceita defesa 10 por cento menor, mas pode exigir 2 ou 3 defesas juntas |
| DPS arma | Total marcado se houver elemental, Elemental salvo abaixo de 15 por cento, Physical so categoria importante e 67 por cento ou mais. Chaos fora do DPS | Regra parecida de 15 e 67 por cento, min exato, elemental nasce Any sem NOT | Parecido. Diferenca e min exato contra 90 por cento |
| Spirit | Marcado | Marcado, min exato, fora do teto | Parecido |
| Sockets normais | Nao exige socket normal, so excepcional ou corrompido | Tambem nao filtra so por ter socket. Filtra se usuario digitar, normal, acima do comum ou corrompido | Parecido |
| Runas | Stat de runa desmarcado, mas entra nos totais pseudo e propriedade | Opcional, bolinha liga e desliga, desmarcada na abertura | Parecido |
| Grants Skill | Marcado se nivel 19 ou mais, com banda no min | Sempre desmarcado na abertura, marcado busca nivel exato min igual max | EE2 pode estreitar em item com skill alta, Vaal ignora ate marcar |
| Origem especial | Fractured, desecrated e crafted: versao especial oculta e desmarcada no pseudo. No exato, fractured marca, desecrated e crafted nao | Grupo OU count minimo 1 com explicit normal, sempre que marcado | Vaal protege origem melhor. EE2 mistura origem no default |
| Corrompido | Limpo exclui corrompido. Corrompido nao exige corrompido, so exclui twice | Igual na busca comum | Parecido |
| Mirrored e sanctified | Limpo exclui, especial nao exige | Igual no comum, waystone nao manda, tablet manda false | Parecido |
| Status | securable | securable | Igual |
| Collapse | collapse true | collapse true | Igual |
| Disabled | Stat desmarcado vai disabled. Propriedade interna desmarcada some | Mod e pseudo desmarcado vao disabled. Propriedade desmarcada some | Igual na pratica |
| Grupo OU | Stat com varios trade IDs vira count minimo 1 | Origem especial e gemeo local global viram count minimo 1 | Parecido, gatilho diferente |
| NOT | Crossbow sem cannon, flask charge recovery, elemental especifico, Mageblood | Crossbow sem Trarthan Cannon, elemental especifico escolhido | Parecido |
| Fetch | Primeiros 20, depois lotes de 10 ate 10 agrupados e 7 pouco agrupados, teto 100 | Primeiros 20, depois lotes de 10 enquanto agrupados poucos, teto 100 | Parecido |
| Agrupamento | Mesmo vendedor mesmo preco e moeda, ou mesmo vendedor entre ultimas 2 posicoes mesmo preco diferente | Mesmo criterio | Parecido |
| Preco | Sem Suggested. Lista ordenada, aviso de price fix em condicao especifica, poe.ninja separado | Suggested, Quick, Fair: um voto por vendedor, bait isolado fora, cauda acima de 2,5x fora, teto de parado 1 dia, moeda dominante | EE2 primeira linha pode ser bait. Vaal numero e calculado e protegido |
| Cache | Search e fetch 300 segundos | Sem cache de listagem, preco fresco a cada Ctrl+D | Repetir rapido no EE2 pode mostrar velho |
| Rate limit | Limitador pelos headers mais 2s, falha rapido se fila passaria de 1500ms | Gate pelo Retry-After real, retry so 429 curto ate 5s, Search some apos tentativa | Comportamento em limite diferente, nao muda conjunto |
| Waystone | Base e tier exato, stats desmarcados, 8 mods ou mais liga contagem | Categoria map.waystone, nonunique, tier exato, stats desmarcados na entrada | Parecido. EE2 pode ligar contagem de mods |
| Tablet | Base, faixa 0, todos visiveis marcados, uses exato | Tipo exato, uses sempre, ate 3 fortes por tipo, min exato | EE2 pode marcar mais que 3 e estreitar mais |
| Flask | Base, tier 1 e 2 marca, faixa 2 por cento | Tipo exato, tier 1 e 2 mais implicit, min exato | Vaal mais duro no min |
| Charm | Base, todos visiveis marcados, busca automatica | Tipo exato, magic e rare todos desmarcados | Diferenca grande: EE2 estreita, Vaal abre |
| Gem | Nivel 19 ou mais marca min nivel, qualidade 16 ou mais | Nivel em branco, tipo exato e categoria, busca automatica | EE2 estreita em gem nivel alto |
| Currency | Bulk exchange online, ate 8 por moeda | Exchange online, cluster com profundidade e sanidade poe.ninja | Preco currency calculado diferente |
| Unique | Nome e base, roll com banda, muitos rolls variaveis podem ficar desmarcados se mais de 3 visiveis | Nome e base, rolls variaveis marcados, banda igual | Vaal estreita mais em unique de muitos rolls |

Evidencias EE2: renderer/src/web/price-check/filters/create-presets.ts, create-item-filters.ts, create-stat-filters.ts initUiModFilters e calculatedStatToFilter, filters/pseudo/index.ts PSEUDO_RULES, filters/pseudo/item-property.ts, trade/pathofexile-trade.ts createTradeRequest, trade/trade-api.ts, trade/common.ts, parser/Parser.ts, parser/stat-translations.ts.
Evidencias Vaal: crates/core/src/value.rs mod_score e apply_value_core_defaults, parser.rs apply_entry_filter_defaults e build_property_filters, stats.rs pseudo e stat_groups_pseudo_for, trade.rs search_body_with_stats, pricing.rs estimate e group_listings.

## Exemplos com itens desta conversa, query simulada sem bater na API

### Ghoul Chant, staff +5 chaos

Vaal marca o nucleo: +5 Chaos Spell Skills, more Spell Damage e Gain Extra Chaos, mins exatos, raro, categoria staff, securable, collapse. Resultado conhecido: 154 matched na paridade com Guia.
EE2 default: explicitos desmarcados, entao +5, more e gain nao entram. Marcado so o que for pseudo ou propriedade elegivel, staff caster tem pouco disso. Busca categoria staff nonunique com quase nada marcado. Resultado: milhares de staffs comuns, primeira linha barata sem relacao com o valor. So fica comparavel se o usuario marcar manualmente os tres mods, e mesmo assim mins com 10 por cento de folga, +5 viraria min 4 ou 5 conforme bound, more e gain aceitando roll menor.
Causa: default de explicito e banda. Escolha do EE2, nao defeito nosso.

### Eagle Grasp, luva

Vaal: nucleo por score mais propriedade ES Q20 exata 126, mins exatos. Listagem conhecida 4, 10, 12, 15, 15, 49 Divine em diante, Suggested 10, Quick 9, Fair 12, 4 e bait isolado.
EE2 default: pseudo elemental, chaos e life marcados se existirem com min 90 por cento, ES Q20 projetada min 90 por cento, explicitos de dano e velocidade desmarcados, nonunique. Conjunto mais largo e com roll pior aceito, primeira linha pode ser o bait de 4 ou magic barato. Sem Suggested, ele so mostra a lista.
Causa: banda, nonunique, explicito desmarcado e ausencia de preco calculado.

### Anel Corruption Whorl

Vaal: pseudo elemental total 69 exato competindo pelos 4, raro, categoria anel. Com filtros da foto, 13 matched, 99, 100 e 120 Divine, valor perto de 100.
EE2 default: pseudo elemental marcado com min 62, life e chaos marcados com folga se existirem, explicitos desmarcados, nonunique. Aceita anel com resistencia menor e magic, conjunto maior e mais barato na primeira linha.
Causa: min exato contra 90 por cento e teto de nucleo contra pseudo solto.

### Godless Resolve

Vaal ja corrigiu denominacao pela moeda dominante: mercado Chaos sugere em Chaos perto de 27, nao 400 Exalted do ancora isolado.
EE2 nao sugere nada: mostra listagens 28, 29 e 30 Chaos e a de 400 Exalted na ordem da API. Quem le a primeira linha como preco pode se enganar dos dois lados.
Causa: EE2 nao tem motor de preco, Vaal tem.

### Wand Fate Spire, caso fechado

Pseudo mana do EE2 soma Intelligence e mostrava 153, Vaal 89. Leonardo confirmou Vaal certo. Nos dois o pseudo mana nasce desmarcado, entao nao muda busca default. Nao mexer.

## Defeito nosso, escolha e defeito do EE2

Defeito claro nosso encontrado nesta leitura: nenhum que explique a divergencia geral. Pontos de atencao internos, sem aplicar: waystone stats desmarcados na entrada apesar de comentario antigo dizer marcado, agrupamento pode enfraquecer suporte anti-bait porque estimate conta linhas agrupadas e nao count, gate de 429 nao limpa apos retry curto com sucesso. Sao propostas para Leonardo decidir, nao correcoes aplicadas.

Escolha nossa, vinda do Guia: score de nucleo, teto 4, min exato, rarity rare, Suggested protegido. E isso que faz o numero ser fiel ao nucleo e diferente do EE2.

Escolha ou limite do EE2: explicito desmarcado, banda de 10 por cento, nonunique, sem Suggested, cache de 5 minutos, origem especial oculta. Nao e bug dele, e ferramenta manual. Quem usa bem marca filtro na mao. Quem so abre e le a primeira linha precifica errado em item de nucleo forte.

Onde EE2 estreita mais que nos: charm e tablet marcando tudo, gem nivel 19 ou mais, grants skill 19 ou mais, hibrido com todas as defesas, waystone 8 mods com contagem. Se Leonardo quiser, sao candidatos a regra nossa, decisao dele.

## Propostas, nada aplicado

1. Manter nucleo do Guia como default. E a diferenca que precifica certo.
2. Avaliar grants skill nivel alto marcado, charm com defaults e gem com nivel, porque EE2 protege esses casos e nos abrimos demais.
3. Nao copiar banda de 10 por cento nem nonunique. Isso piora fidelidade.
4. Se quiser comparar na tela um dia, mostrar matched e filtros marcados dos dois jeitos, sem mudar busca.
