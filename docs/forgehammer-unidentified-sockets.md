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

## Confirmação ao vivo dos três motores

Rodado em 2026-12-28, America/Sao_Paulo, uma busca por motor, espaçadas, fetch dos 10 primeiros de cada. Nenhum 429. A primeira tentativa Vaal por urllib às 11:10:23 cortou a leitura da resposta, IncompleteRead, e a mesma query por curl às 11:10:29 respondeu HTTP 200. Guia às 11:10:51 e Exchange às 11:11:03, HTTP 200.

| Motor | Query | Matched | Primeiros 10 preços | Sockets físicos nos 10 | Grants nos 10 | ilvl nos 10 |
|---|---|---:|---|---|---|---|
| Vaal 0.4.163 | name Serle's Grit, type Kalguuran Forgehammer, rarity unique, identified false, ilvl mínimo 81, corrupted false, mirrored false, sanctified false, total_augment_sockets mínimo 3, rune_sockets mínimo 3, skill.runic_tempering 18 a 18, securable, collapse | 45 | 1, 2, 2, 2, 2, 2, 3, 3, 3, 5 Exalted | 3 em todos | Level 18 em todos | 81 em todos |
| Guia | type Kalguuran Forgehammer, rarity unique, identified false, corrupted false, total_augment_sockets mínimo 3, sem stat, securable, collapse | 124 | 1, 1, 1, 2, 2, 2, 2, 2, 2, 2 Exalted | 3 em todos | 18, 15, 18, 18, 18, 18, 14, 18, 18, 18 | 79, 69, 81, 80, 79, 81, 66, 81, 81, 79 |
| Exchange | name Serle's Grit, type Kalguuran Forgehammer, identified false, corrupted false, rune_sockets mínimo 3, implicit.stat_4077843608 mínimo 3, securable, collapse | 124 | 1, 1, 1, 2, 2, 2, 2, 2, 2, 2 Exalted | 3 em todos | 15, 18, 18, 18, 14, 18, 18, 18, 18, 18 | 69, 81, 79, 80, 66, 81, 81, 79, 81, 79 |

Links das queries decodificadas:

- Vaal: https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/H4sIAAAAAAACA3VRzWoCQQx-FZlLL0tBehEfoD302GORJZ2N2-D8mWSkIvvuzSiVFbq3TL58P8lc3LEin9324kRBq7QqF6Wc3NYJ-srwFdBNnUsQ0XofyAGfZPXGpK5zei6t-w5hrDabVq-ZR_yGGJENbqKm-Xn5G4Q0WHtPQZFvAA3N6UAhPHNN5HvFWJApjTZ4glCxZYpkgdabzkX4aYUFGkhaNqPvIQhOu2k3U7459rP3rGSw9OeHXc3aTuGmyZTxWKlETLpA16wQeqjjdUayP6DKPeWLKdgm-A_QxCOJX9ClwfRoT22nWbTreu0LKJzCXW2zto7PzLXoEiESc-YlVCD5ZbuWVRmGpRv6HAIUwQeu8u2GjSyZtYGFyV-_XrxBv9hjqLlyAgAA
- Guia: https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/H4sIAAAAAAACA3WQTY7CMAyFr4K8ZseOA8yGIyCEPKlbrMkfjrOoqt4dJwipSNOd7fc-69kLPCvJDOcFiqLW0qqUlVOEMxRyVfDXE6xH0DmTzS7op2rTePhJMtEDQyCBY8eNvi4fI8bBxiN7JWnCbb1t2rftvuk3paCwzl9RamRLCutqSehZOQeKuoNrUvR3rFP3lOT-SLsQ2Fad-o7Axe3gPBjGI9PwlWBEX_ojXBKpWf-X224VHPZOc8l7zObcsirv0xpckmgTs7DrbyzOpBfdW2DIqAEAAA
- Exchange: https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/H4sIAAAAAAACA3WQzWrDQAyEXyXspZdQAglNyAO0hx5zLMFs13Iqun-RtIVg_O6VXAouNDcxo_k0aHTXBnRzx9GxeGlsU6mCJbujYwiN_HsEN61d9glUOwFFeODVC6G4tZNbNfXVx0vT3bx6LnSBD58SkNoGVebb-Lvoc6_ygFGAfgzsVcZUIwaURwt0u81-f9htnzYH3f3ysYHVSqidttqkR7ZSmht8ZJjO03mBHB1cG9YEWbqFuBipZei4hE8QXoAnRSfkcCeFvRJxQLu7-NFcwf4TClGr8r9tbCHfwx14KDH6yvAnK9TmqIW5kJhZCcP8Rw5qfQOyhX0rvwEAAA

Leitura: Guia e Exchange caem no mesmo pool de 124, misturando ilvl e nível de Grants. O Vaal novo fecha em 45, só ilvl 81 e Grants 18, que é o item do Leonardo. Nos 10 primeiros dos três, toda listagem tem 3 sockets físicos no array do trade e implicit Has 3 Sockets. Nenhuma cópia de 2 sockets apareceu ao vivo. O Sockets 2 da foto era leitura do quick view, não a listagem.


## Correção v0.4.164, foto do overlay

Log do PC prova que a foto já era v0.4.163: self-update de 0.4.162 para v0.4.163 às 14:12:30 America/Sao_Paulo, startup 0.4.163 às 14:12:35, e Ctrl+D no machado às 14:12:38, 14:13:54 e 14:13:57 com unique chooser no official candidates base Exceptional Kalguuran Forgehammer.

Causa: a v0.4.163 canonicalizava Exceptional e Superior no parse de candidatos, mas o caminho de produção official_candidates buscava a base crua do clipboard no cache do índice oficial, cujas chaves são a base real sem prefixo. Resultado zero candidatos, nome ficou Exceptional Kalguuran Forgehammer em três linhas, arte caiu no club genérico da base e Serle's Grit nunca resolveu.

Correção geral: lookup de produção candidates_for_base canonicaliza Exceptional e Superior antes do cache, teste cobre o mapa de produção e não só o helper de parse. Candidato único troca o nome do estado para Serle's Grit antes de baixar a arte oficial, subtítulo unique mostra Kalguuran Forgehammer e Item Level 81, chips Unique e Unidentified seguem. Has N Sockets deriva a contagem física mesmo sem linha Sockets no clipboard, e o anel vazio dentro da arte ficou claro e contável, 3 bolinhas sobre o martelo oficial.
