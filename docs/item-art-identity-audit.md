# Auditoria de arte de itens

Data: 2026-12-28.

## Resposta curta

O clipboard do jogo entrega texto, nunca a imagem do item. Por isso o Vaal Value precisa resolver a arte por identidade. Os casos Serle's Grit com club genérico, Rift Loop com anel marrom e Bonemeld com arte da Gold Amulet normal vieram de identidade fraca e cache permanente, não de uma fonte única errada.

Antes, nome, base, id de currency, nome de socketable, URL e nome de arquivo sanitizado eram chaves em caches diferentes. Uma arte errada gravada uma vez era lida instantaneamente para sempre e suprimia nova busca. Unique não identificado também podia alimentar a chave da base rara. Exceptional e Superior tinham regras diferentes em candidate, trade, fallback, arte embutida e cache. O ícone oficial da listagem podia perder para preload de página ou disco porque todos disputavam a mesma chave no singleflight.

## Casos reais

| Caso | Causa provada | Correção estrutural |
|---|---|---|
| Serle's Grit | Base Exceptional não casava com índice oficial, candidate zero, arte caiu na base genérica. Depois, lookup de produção ainda usava base crua. | Base canônica única sem Exceptional e Superior. Candidate único resolve nome e arte oficial antes da busca. Identidade unique inclui nome e base canônica. |
| Rift Loop, Topaz Ring | Cache de disco da base estava envenenado com anel marrom. Presença da arte suprimia preload. Unique não identificado ainda podia gravar arte unique na chave da base. | Cache v4 por identidade estruturada e arquivo com hash. Cache antigo nunca é lido. Unique não identificado tem namespace próprio e nunca alimenta base rara. |
| Bonemeld | Arte embutida e fallback da Gold Amulet podiam representar o unique identificado. | Unique identificado só aceita arte do próprio nome e base. Base embutida e fallback de base são proibidos nesse caso. |

## Concorrentes

Leitura somente dos clones locais de Exiled Exchange 2, Guia do Exilado e PoE Overlay. Nenhum código foi copiado. Nenhum dos três usa Metabot para arte.

| Motor | Item próprio | Listagem | Onde erra |
|---|---|---|---|
| Exiled Exchange 2 | Base local gerada, indexada por namespace e nome. Unique por nome, gem por nome, resto por base ou nome. | `item.icon` oficial do fetch do trade. | Base embutida desatualizada vira arte ausente. Chave de geração sem base pode colidir. Primeiro listing da geração pode ser variante. Unique não identificado usa arte da base. |
| Guia do Exilado | Mapas locais gerados de poe2db, poe.ninja e CDN oficial. Lookup por nome, depois base. | `item.icon`, aceito só com prefixo do CDN oficial. | Chave só por nome colide entre bases. Cache de página de geração não expira. Imagem local antiga vence fonte fresca. Primeira arte de página pode ser item relacionado em alguns tablets. |
| PoE Overlay | Não mostra arte do item próprio. | `item.icon` do fetch. | Item próprio nunca tem arte. Listagem sem ícone pode sumir. É PoE1 e não cobre tablet ou waystone de PoE2. |

O desenho seguro comum é simples: clipboard só dá texto, listagem usa ícone oficial do fetch, item próprio depende de mapa por identidade. O Vaal Value agora usa identidade mais forte que nome solto e fonte oficial da listagem com prioridade sobre página.

## Fontes e prioridade no Vaal Value

1. Arte embutida exata, waystone por tier, quatro bases verificadas, currencies núcleo e runes Aldur.
2. Ícone oficial da listagem, somente com identidade exata de raridade, estado identificado, nome unique quando aplicável, base canônica, gem, currency ou tier.
3. Candidate unique do poe.ninja, casado por nome e base exatos, com host oficial.
4. `data/static` oficial para currency, fragmento e reward, por id exato ou nome exato sem ambiguidade.
5. Página exata do poe2db, com og:image validado por nome exato do arquivo ou categoria oficial compatível.
6. Metabot somente para unique identificado ou candidate, depois do poe2db, sem corrida.

Arte oficial de listagem ou candidate marca a geração como oficial. Fallback de página atrasado não pinta por cima. Se o líder do singleflight falhar, o seguidor ainda executa o próprio plano uma vez, então preload de página não rouba o fallback de listagem.

## Identidade e cache

- Chave `art-v4` estruturada por tipo.
- Unique identificado: nome e base canônica.
- Unique não identificado: classe e base canônica, separado da base rara.
- Base: classe e base canônica.
- Gem: classe e nome.
- Stackable e fragmento: classe e nome no item, id exato no cache de currency.
- Waystone: tier, sem deixar unique gravar na chave do tier.
- Socketable: tipo skill ou rune e nome.
- Listagem: hash de 128 bits da URL oficial exata.
- Arquivo de disco: hash de 128 bits da identidade, em `icon-cache-v4`.
- Caches antigos legíveis, `unique-v2`, `base-v3`, `currency-*`, `socketable-*`, skill e socketable antigos não são migrados nem lidos.
- Textura é refeita quando o hash dos bytes muda. Bytes corrigidos substituem textura antiga na mesma sessão.
- Quick view confere geração antes de pintar.

## Validação

Toda arte externa precisa passar pelo mesmo portão:

- HTTPS e host conhecido de arte.
- Host final depois de redirect também conhecido.
- Content type PNG ou WebP quando informado.
- Magic bytes PNG ou WebP e tamanho mínimo.
- Limite de bytes no download e no cache.
- Dimensões de textura até 1024 por 1024.
- Arquivo inválido no cache é apagado e resolvido de novo.
- og:image aceita ordem de atributos e entidades, rejeita card genérico, substring de outro item e nome escondido na query.
- Nome interno oficial é aceito só com página exata e categoria compatível. Exemplo real: Serle's Grit usa `SerlesMasterwork.webp` dentro de `Uniques`.

## Auditoria ao vivo de arte

Consulta somente leitura em 2026-12-28:

| Item | Fonte | Bytes | SHA-256 |
|---|---|---:|---|
| Topaz Ring | `cdn.poe2db.tw`, `TopazRing.webp` | 5422 | `2c145d56f770c1818fd6bc80c2121d0c47b9226d772c3a25118d853fd1d4f71b` |
| Serle's Grit | `cdn.poe2db.tw`, `SerlesMasterwork.webp` | 16300 | `15ba20fa462076c56053238cf5b187f59f52baa83e20815ebf0eb5d5a0fa2242` |
| Bonemeld | `cdn.poe2db.tw`, `Bonemeld.webp` | 4474 | `d396679fcd448a42e01f7268737bb3142a9f2d4d5bb49b609e2aaab6ef2059c5` |

As três respostas foram HTTP 200, `image/webp`. A página Metabot de Serle's Grit também apontou para `serlesmasterwork.webp`, confirmando o nome interno.

## Classes auditadas

- Gear rare, magic e normal por classe e base canônica.
- Unique identificado e não identificado, candidate único e múltiplo.
- Currency, fragmento, essência, omen, catalyst e stackable por id ou nome exato.
- Gem identificada por nome e classe, uncut gem por id com nível, lineage por nome.
- Tablet normal por base e unique por nome e base.
- Waystone por tier embutido.
- Listing e quick view por URL oficial exata.
- Rune, socketable e Grants Skill com caches versionados e validação de bytes.
- Reward de Expedition por id exato ou nome exato no static oficial.

## Limite honesto

Sem listagem, candidate ou página exata, arte pode ficar vazia. Isso é melhor que pintar outro item. Nome interno novo de unique depende de candidate, listagem oficial ou categoria `Uniques` da página exata. Arte de gem com arquivo abreviado depende principalmente da listagem oficial. Prova final continua sendo o teste do Leonardo no Windows, com Serle's Grit, Rift Loop e Bonemeld.
