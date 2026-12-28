# Exceptional Kalguuran Forgehammer unidentified, 3 sockets

Data: 2026-12-28. Foto de Leonardo, overlay v0.4.162.

## Item

Exceptional Kalguuran Forgehammer, Unique, Unidentified, ilvl 81, 3 sockets físicos, Grants Skill Level 18 Runic Tempering, implicit Has 3 Sockets. O único unique dessa base é Serle's Grit. Na foto o overlay mostrava nome da base, arte genérica de club, Grants e Has 3 Sockets marcados, aviso de 1 modifier New, 45 matched, Suggested 1 Exalted, e o quick view da primeira listagem mostrava Sockets 2 com implicit Has 3 (3-3) Sockets.

## Causas provadas no código

1. Candidato único nunca resolvia. A busca de candidatos comparava a base do clipboard, Exceptional Kalguuran Forgehammer, com o type oficial Kalguuran Forgehammer. Zero candidatos, sem auto identificar Serle's Grit, sem arte oficial do candidato, e a arte caía no fallback da base, que nessa base é o club genérico.
2. Socket filter lia capacidade, não socket físico. A query mandava total_augment_sockets mínimo 3. As 45 listagens tinham implicit Has 3 Sockets e só 2 sockets físicos no quick view, ou seja, esse filtro conta a capacidade do implicit. Preço de cópia comum de 2 sockets precificava a excepcional de 3.
3. Has 3 Sockets virava linha de stat marcada e New. Socket é identidade de equipamento, não stat. O aviso de modifier fora da busca vinha dessa linha.
4. Grants Skill de unique unidentified não nascia marcado de forma garantida. O nível da skill concedida é o diferencial conhecido antes de identificar, Serle's Grit rola Level 1 a 20.

## Comparação offline dos três motores

Teste ao vivo não rodou. O acesso automatizado ao trade segue em cooldown até 2026-12-29 04:24 America/Sao_Paulo, registrado nas checagens do monitoramento. Nenhum matched ou preço novo foi inventado. A comparação é de código e construção de query, com a foto como prova do nosso comportamento anterior.

### Exchange, Exiled Exchange 2

- Parser tira Exceptional e Superior do nome em item unidentified, então o resolver acha o candidato da base real.
- Unique unidentified mantém só filtros de implicit, marcados.
- Augment sockets: filtro nasce ligado quando current maior que normal da classe, e a query manda equipment_filters rune_sockets mínimo igual aos sockets disponíveis. Rune_sockets conta socket físico vazio, então cópia de 2 sockets não entra numa busca de 3.
- Unidentified ligado para unique, identified false na query.

### Guia do Exilado

- Parser tira Superior e Exceptional da base de linha única, candidatos uniquesOf pela base real.
- Unique unidentified busca só pela base, rarity unique, identified false.
- Sockets nasce ligado acima do normal da classe, mas a query manda total_augment_sockets, o mesmo filtro de capacidade que trouxe as cópias de 2 sockets na nossa foto. Nesse item o Guia repete o furo.
- Stat filters de item unidentified são descartados por inteiro, então o nível do Grants Skill não diferencia preço.

### Vaal Value antes

- Type da query já saía sem Exceptional, rarity unique, identified false, ilvl mínimo 81.
- Candidato zero pelo prefixo, arte genérica, total_augment_sockets mínimo 3 trazendo cópia de 2 sockets físicos, Has 3 Sockets marcado e New.

## Correção geral

1. Base canônica de candidato unique tira Exceptional e Superior antes de consultar o índice oficial e antes de enriquecer arte e trend no poe.ninja. Vale para qualquer base excepcional ou superior, não só Forgehammer.
2. Candidato único auto identificado semeia a arte oficial do candidato no overlay e no cache, com trend, antes da busca. Sem arte genérica de base quando a identidade é conhecida.
3. Unique unidentified nasce com implicits conhecidos marcados e Grants Skill marcado no nível exato. Has N Sockets nasce desmarcado e nunca entra como stat nem como New, em qualquer item.
4. Query de unique unidentified com implicit Has N Sockets manda total_augment_sockets e rune_sockets, os dois no mínimo físico. Identified com runa inserida não ganha rune_sockets, para comparável preenchido não sumir.
5. Quick view continua lendo socket físico da property e do array sockets, com a skill concedida fora da contagem. Com a query corrigida, listagem comparável mostra Sockets 3 e implicit Has 3 concordando.

## Teste

Fixture completa do item da foto em trade.rs, exceptional_serles_grit_exact_physical_sockets: parse, defaults, Grants marcado, Has Sockets fora de stat e de New, query name Serle's Grit, type Kalguuran Forgehammer, identified false, total e rune sockets mínimo 3, quick view com property S S S, array com skill concedida e sockets igual a 3. Candidato excepcional e superior em uniques.rs.

Prova final é o teste de Leonardo no Windows: Ctrl+D no machado mostra Serle's Grit com arte do machado, sem aviso New, e listagens de 3 sockets físicos no quick view. Se não houver cópia excepcional de 3 sockets à venda, zero é zero, sem relaxar para 2 sockets.
