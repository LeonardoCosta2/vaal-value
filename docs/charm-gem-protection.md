# Charm e nivel de gem, Vaal Value contra Exiled Exchange 2

Data: 2026-12-27. EE2 clone de estudo em ~/workspace/research/exiled-exchange-2, commit a025aeb. Vaal em ~/workspace/vaal-value, v0.4.123. Nada implementado. Comportamento descrito com palavras proprias, sem copiar codigo.

## Teste real, o que aconteceu

Pedido do Leonardo: testar 10 gemas e 10 charms nos dois, nao avaliar so no codigo.

A primeira busca ao vivo na Trade API, Spark nivel 20 com os filtros do EE2, voltou HTTP 429 Rate limit exceeded, o IP compartilhado ja estava no limite. Pela regra combinada, parei ali, sem repetir e sem loop. Entao matched e preco ao vivo nao existem neste teste e nao foram inventados.

O que o teste entrega de concreto: as 20 queries montadas dos dois lados, filtro a filtro, a partir do codigo de cada um, com a diferenca exata de conjunto comparavel por item. Quando o limite liberar, as mesmas 40 queries rodam e preenchem matched e preco. A conclusao de protecao nao depende do matched, porque a diferenca esta nos filtros que entram ou nao entram.

Correcao importante ao relatorio anterior: ele dizia que o EE2 marca todos os mods do charm. Lendo de novo o caminho ativo, isso esta errado. O preset ativo do charm e o pseudo, explicito nasce desmarcado igual ao nosso. Marcar tudo so acontece no preset exato, que e secundario e nem sempre existe. A protecao real do EE2 no charm e base exata, quality a partir de 10 e busca automatica. O nosso ja faz base exata e quality, so nao busca sozinho porque tem checkbox.

Outra correcao de premissa: charm rare de 3 mods nao existe no PoE2. Charm e magic com no maximo 2 explicitos, ou unique. A tabela usa 9 magic e 1 unique, Beira's Anguish.

## Como cada um monta hoje, provado no codigo

EE2 gem, createGemFilters em create-item-filters.ts: tipo exato da gem, nivel como min quando nivel 19 ou mais, quality como min quando 16 ou mais, sockets como min quando 3 ou mais, corrompido assimetrico, limpo exclui corrompido, corrompido so exclui twice e aceita limpo junto. Busca automatica. Nivel e min, nunca exato, sem max.

Vaal gem, parser.rs apply_entry_filter_defaults e trade.rs search_body_with_stats: tipo exato mais categoria, corrompido exato, campo Level em branco na abertura, Any, digitar busca nivel exato min igual max. Quality nao entra. Sockets nao entram. Preco headline de lineage vem do poe.ninja LineageSupportGems, tabela instant mistura niveis.

EE2 charm, createPresets mais initUiModFilters: preset pseudo ativo, base exata, categoria relaxada desmarcada, rarity nonunique, quality min quando 10 ou mais, ilvl desmarcado sempre, explicito e implicito desmarcados, busca automatica. Preset exato secundario, quando existe, marca todos os visiveis com banda de 2 por cento.

Vaal charm, parser.rs e trade.rs: base exata, rarity magic, quality min quando 10 ou mais, corrompido assimetrico igual, todos os mods desmarcados no magic e tambem no raro hipotetico, unique marca rolls variaveis. Espera hover no Search.

## Teste das 10 gemas

Status securable e collapse nos dois em todas. Coluna EE2 lista so o que ele adiciona alem de tipo exato e nao corrompido. Coluna Vaal lista o que o nosso adiciona alem de tipo exato, categoria e corrompido exato.

| # | Gema de teste | EE2 adiciona | Vaal adiciona | Veredito |
|---|---|---|---|---|
| 1 | Spark nivel 20, quality 20, 3 sockets | nivel min 20, quality min 20, sockets min 3 | nada | Nosso abre demais, mistura Spark nivel baixo, sem quality e 2 sockets, precifica pelo piso |
| 2 | Spark nivel 19, quality 0, 2 sockets | nivel min 19 | nada | Nosso abre demais, nivel 19 e o degrau de valor e a gente ignora |
| 3 | Spark nivel 1 | nada | nada | Igual, gem de leveling e piso nos dois |
| 4 | Despair nivel 20, quality 20, 3 sockets | nivel min 20, quality min 20, sockets min 3 | nada | Nosso abre demais, mesmo caso do Spark 20 |
| 5 | Despair nivel 21 corrompida, quality 20, 3 sockets | nivel min 21, quality min 20, sockets min 3, aceita limpa junto | corrompido exato | Nosso abre demais no nivel e quality, mas protege melhor no corrompido, EE2 mistura limpa nivel 21 se existir |
| 6 | Archmage nivel 20, 3 sockets | nivel min 20, sockets min 3 | nada | Nosso abre demais |
| 7 | Cast on Critical nivel 20, quality 20, meta | nivel min 20, quality min 20, sockets min 3 | nada | Nosso abre demais |
| 8 | Rakiata's Flow, lineage support nivel 1 | nada | nada, headline poe.ninja | Igual no conjunto, valor e identidade da lineage |
| 9 | Lundara's Gale, lineage support nivel 1 | nada | nada, headline poe.ninja | Igual |
| 10 | Martial Tempo, support nivel 1 | nada | nada | Igual |

Placar gem: nosso abre demais em 6 de 10, igual em 4 de 10, protege melhor em 1 ponto parcial, corrompido exato na Despair 21. Todos os 6 sao nivel 19 ou mais. Abaixo de 19 e lineage, nao ha diferenca de conjunto.

## Teste dos 10 charms

Mods citados sao familias reais de charm, charges gained, effect duration, reduced charges used, recover life ou mana when used, charm effect. Rolls de teste montados, porque o ponto e que nenhum dos dois usa o mod no default. Quality entra como min nos dois quando 10 ou mais.

| # | Charm de teste | EE2 default | Vaal default | Veredito |
|---|---|---|---|---|
| 1 | Thawing magic, 1 mod recover mana tier 3, quality 0 | base Thawing, nonunique, mod fora | base Thawing, magic, mod fora | Igual no conjunto, os dois precificam base, nao mod |
| 2 | Thawing magic, 2 mods charges gained e duration tier 1, quality 20 | base, quality min 20, mods fora | base, magic, quality min 20, mods fora | Igual, par tier 1 ignorado nos dois, preco de base com quality |
| 3 | Dousing magic, 2 mods, quality 10 | base, quality min 10, mods fora | base, magic, quality min 10, mods fora | Igual |
| 4 | Grounding magic, 1 mod, quality 0 | base, mod fora | base, magic, mod fora | Igual |
| 5 | Staunching magic, 2 mods reduced charges used e effect, quality 20 | base, quality min 20, mods fora | base, magic, quality min 20, mods fora | Igual, par bom ignorado nos dois |
| 6 | Stone magic, 2 mods, quality 0 | base, mods fora | base, magic, mods fora | Igual |
| 7 | Ruby magic, 2 mods, quality 15 | base, quality min 15, mods fora | base, magic, quality min 15, mods fora | Igual |
| 8 | Sapphire magic, 2 mods, quality 0 | base, mods fora | base, magic, mods fora | Igual |
| 9 | Topaz magic, 1 mod tier 1, quality 20 | base, quality min 20, mod fora | base, magic, quality min 20, mod fora | Igual |
| 10 | Beira's Anguish unique, Dousing Charm | nome mais base, rolls visiveis marcados se 3 ou menos | nome mais base, rolls variaveis marcados | Parecido, os dois protegem unique |

Placar charm: nosso abre demais que o EE2 em 0 de 10. Igual em 10 de 10 no conjunto, com o nosso ate um pouco mais estreito na rarity magic contra nonunique dele. O problema do charm nao e nosso contra EE2, e os dois contra o valor real: em 9 de 10 o mod, que e onde o preco mora, fica fora da busca dos dois. Quem protege charm de verdade nao e o EE2 default, e o preset exato dele quando o usuario troca na mao, ou a gente se marcar o nucleo.

## Proposta de protecao, pronta para aprovar

### Gem, copiar o comportamento que protege, do nosso jeito

1. Campo Level nasce preenchido com o nivel da propria gem quando nivel 19 ou mais, visivel e editavel, apagar volta para Any. Busca vira gem_level min igual ao numero, sem max. Nivel 20 aceita 21 como comparavel melhor, nivel 21 corrompida continua exigindo corrompido exato nosso, que ja e melhor que o dele. Digitar nivel manualmente tambem vira min, nao exato, para nao excluir gem melhor do conjunto.
2. Quality nasce como min quando quality 16 ou mais, em caixinha visivel ao lado do Level, editavel e apagavel. Abaixo de 16 nao entra, igual ao limiar dele, porque quality baixa e barata de fazer e estreitaria sem ganho.
3. Sockets nasce como min quando 3 ou mais, chip visivel. Abaixo de 3 nao entra.
4. Nivel abaixo de 19, support nivel 1 e lineage nivel 1 ficam como hoje, Any. Teste mostrou igualdade nesses 4 casos, mexer so estreitaria piso.
5. Corrompido exato nosso fica. Nao copiar o assimetrico dele em gem, porque nivel 21 limpa e corrompida sao mercados diferentes.

Impacto esperado pelos 6 casos: Suggested de gem nivel 20 para de ser arrastado por nivel 1 a 18 barato. Risco de zerar: baixo, min sem max sempre aceita igual ou melhor, e os tres campos sao visiveis e apagaveis. Paridade Guia: gem nao faz parte da suite de paridade de gear, nao quebra nada do mecanismo de nucleo.

### Charm, proteger onde os dois falham

1. Magic charm marca explicito tier 1 e 2 na abertura, min exato, igual a regra que ja usamos no flask. Implicito nao marca, base exata ja carrega a identidade do implicito e linha de implicito sem stat mapeado poderia zerar.
2. Se os dois explicitos forem tier 3 ou pior, marca so o de maior tier e melhor roll, um so. Charm fraco nao precisa de par exato para precificar, e marcar os dois fracos e o maior risco de zerar a busca.
3. Se um for tier 1 ou 2 e o outro fraco, marca so o forte. O par so entra inteiro quando os dois sao tier 1 ou 2, que e onde o preco mora.
4. Quality min a partir de 10 fica como hoje, rarity magic fica, corrompido assimetrico fica, unique fica.
5. Nada de relaxamento escondido. Se zerar, zero e zero, usuario desmarca um mod e o Search volta, regra atual.

Impacto esperado pelos 9 magic: preco passa a refletir o mod ou o par forte, nao o piso da base. Nos casos 2 e 5 da tabela, par tier 1 com quality 20, e a maior correcao. Risco de zerar: medio no par tier 1 e 2 com min exato dos dois mais quality 20, mercado de charm e fino. Mitigacao sem banda escondida: a regra 2 e 3 ja limita o par aos dois fortes, e desmarcar e um clique visivel. Se Leonardo preferir banda, alternativa e min 90 por cento so no segundo mod do par, mas isso quebra o min exato do mecanismo e eu nao recomendo sem o ao vivo provar zero frequente.
Paridade Guia: quebra de proposito. No Guia charm magic abre tudo desmarcado, igual a nos hoje e igual ao EE2 default. Marcar tier 1 e 2 faz o nosso precificar charm melhor que os dois, ao custo de divergir da paridade nesse item especifico. Vale porque charm tem no maximo 2 explicitos, o nucleo e obvio e nao precisa de score nem teto de 4.

### O que nao fazer

Nao copiar banda de 10 por cento, nao copiar nonunique no charm, nao copiar corrompido assimetrico em gem, nao marcar implicito de charm, nao filtrar nivel abaixo de 19.

## Decisao que fica para o Leonardo

Aprovar os dois blocos, so gem, so charm, ou ajustar limiar. Minha recomendacao: aprovar gem inteiro, risco baixo e 6 de 10 corrigidos, e charm com a regra tier 1 e 2, aceitando divergir do Guia so no charm. Quando o rate limit liberar, rodar as 40 queries ao vivo e conferir matched e primeiros precos antes de implementar, para medir o risco de zerar no par de charm.

## Quatro motores, Guia do Exilado e PoE Overlay 2, 2026-12-27

Guia clone de estudo em ~/workspace/research/guia-do-exilado, commit 29ea765 de 2026-12-26, licenca restritiva, so leitura, comportamento descrito com palavras proprias. Overlay: o PoE Overlay II atual e fechado, distribuido em poeoverlay.com, versao 1.84.0 de 2026-12-24. O repo publico Kyusung4698/PoE-Overlay, MIT, e o PoE Overlay original de PoE1, clone em ~/workspace/research/poe-overlay. Entao Overlay entra em duas camadas: codigo aberto antigo provado, e comportamento publico do II sem codigo. Nao da para afirmar default interno do II.

### Guia, gem

create-gem-filters.ts: tipo exato, nivel min quando 19 ou mais, quality min quando 16 ou mais, gem sockets min quando 3 ou mais, exceto support especial Empower, Enlighten e Enhance, onde nivel conta de 3 e sockets nao entram. Corrompida: corrupted any mais twice corrupted false, aceita limpa junto igual EE2. Limpa: corrupted false. Lineage: listing online em vez de securable, porque nao tem instant buyout. Min exato, sem banda, config exact ligada por padrao.

Ou seja, na gem o Guia protege igual ao EE2, limiar por limiar. Nossa proposta e exatamente esse comportamento. Aprovar gem nao quebra paridade Guia, restaura.

### Guia, charm

create-item-filters.ts mais create-presets.ts: base exata, rarity magic ligada, quality min quando 10 ou mais, corrupted false se limpo, mirrored e sanctified false, explicito nasce desmarcado, implicito desmarcado. Charm foi excluido de proposito da regra magic que marca os mods, e da regra flask tier 1 e 2. Unique marca rolls variaveis com teto de linhas.

Ou seja, no charm o Guia abre igual a gente e igual ao EE2 default: preco de base, mod fora. Nossa proposta tier 1 e 2 quebra paridade Guia so no charm, de proposito, e fica mais protetora que os tres.

### Overlay, gem e charm

Codigo aberto PoE1: miscs ligados por padrao, gem level e quality sempre copiados para a query, em qualquer nivel, sem limiar 19 ou 16, corrupted exato true ou false, stats so whitelist de pseudo e poucos explicitos, unique marca todos os stats, banda de propriedade e stat min 10 por cento e max 50 por cento, online only, indexed ate 3 dias, fetch 30. Charm nao existe no PoE1, entao charm nele e extrapolacao: base mantida, explicito fora da whitelist fica desmarcado, quality so entraria se fosse quality especial, ilvl ligado.

Overlay II fechado, site oficial: estimativa ML treinada em vendas reais sem tocar o trade, faixa de preco, confiabilidade e mods que movem o preco, perfis Quick Price, Exact Match e Broad, Quick prioriza filtros relevantes e Broad pode derrubar o filtro pior ranqueado. Isso parece com a gente no conceito de nucleo ranqueado e teto de filtros, e a ideia de derrubar o filtro mais fraco no Broad e extraivel como comportamento, sem copiar codigo. Mas ML dele nao da para extrair, e estimativa sem listing e o contrario da nossa regra de preco fresco e zero e zero.

### Ao vivo desta rodada

Rate limit tinha liberado. Buscas espacadas, parei no primeiro 429 sem repetir. Matched real, Conquerors of Wraeclast, securable, collapse:
Spark 20 q20 s3: Guia 31, Vaal atual 311. Spark 19: Guia 71, Vaal atual 311. Spark 1: Guia 311, Vaal atual 311. Despair 20 q20 s3: Guia 11, Vaal atual bateu 429 e parei. Charm nao rodou ao vivo nesta rodada por causa do 429, query Guia e Vaal sao a mesma no magic, entao matched seria igual por construcao.

Leitura: nosso conjunto de Spark 20 e 10 vezes o do Guia, misturando nivel baixo. E a prova concreta do abre demais em 6 de 10.

### Placar quatro lados

Gem 19 ou mais, 6 itens: Guia igual EE2 igual proposta, Overlay antigo protege ainda mais cedo mas com banda, Vaal atual abre. Gem abaixo de 19 e lineage, 4 itens: Guia igual EE2 igual Vaal, com lineage online no Guia. Charm magic, 9 itens: Guia igual EE2 igual Vaal, todos preco de base, proposta e a unica que marca o mod. Charm unique: todos protegem rolls.

### Recomendacao final

Aprovar gem inteiro, e paridade Guia e EE2 ao mesmo tempo, risco baixo, prova ao vivo 31 contra 311. Aprovar charm tier 1 e 2 sabendo que diverge dos tres de proposito, porque os tres precificam base. Do Overlay extrair so conceito: perfil Broad derrubando filtro pior ranqueado como opcao visivel futura, e faixa mais confiabilidade ja temos via Suggested, Quick, Fair e confianca. Nao extrair ML, banda 10 por cento, online only nem indexed 3 dias.
