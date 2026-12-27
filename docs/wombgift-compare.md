# Signet Wombgift ilvl 79, Guia vs EE2 vs Vaal

Data: 2026-12-27. Foto do Leonardo: Signet Wombgift, Exact, Item Level 79, chips Currency, Identified e Not Corrupted, 10000 matched instant, Suggested 1 Vaal, Quick 0.9, Fair 2, listagens 1 Vaal, 8 Exalted e 2 Vaal, LVL 79 e 80 misturados.

## Ao vivo

Tentativa de busca ao vivo na Trade API, query ilvl min 79, caiu com conexao fechada pelo servidor, mesmo bloqueio Cloudflare ja conhecido neste IP. Parei sem repetir e sem loop. Nenhum matched ou preco ao vivo novo foi inventado. A comparacao abaixo e query montada a partir do codigo dos tres, mais a foto dele como leitura nossa ao vivo.

## Query de cada um

### Vaal Value v0.4.127

Codigo em crates/core/src/trade.rs, is_wombgift e bloco Wombgift em search_body_with_stats.

- Nao e currency bulk, mesmo com rarity Currency no clipboard. Busca como item.
- type exato Signet Wombgift, sem name, sem category, sem rarity.
- misc ilvl min 79, sem max. Confirmado no codigo e no teste wombgift_exact_name_ilvl_like_ee2.
- Sem filtro identified e sem filtro corrupted, apesar dos chips Identified e Not Corrupted na tela. Chips sao informacao, nao filtro.
- mirrored false e sanctified false.
- status securable, collapse true, sort price asc.
- Leitura 20, agrupamento mesmo vendedor e preco, Suggested protegido.

Resultado da foto: 10000 matched, teto da API, LVL 80 entra porque ilvl e piso.

### Exiled Exchange 2

Codigo em renderer/src/web/price-check/filters/create-presets.ts e create-item-filters.ts, clone de estudo.

- Categoria Wombgift cai no preset exact, nao no pseudo.
- searchExact baseType Signet Wombgift, categoria relaxada desligada no exact.
- itemLevel value 79, teto util 82, disabled false no exact. Na query vira type_filters ilvl min 79, sem max, porque max so existe para cluster jewel.
- Rarity Currency nao gera filtro rarity nem corrupted. Fractured false no exact.
- status securable por padrao, collapse conforme opcao, sort price asc.
- Sem Suggested, so lista.

Ou seja, EE2 retorna o mesmo conjunto que o nosso: Signet ilvl 79 ou mais, LVL 80 junto, matched na casa dos milhares com teto 10000.

### Guia do Exilado

Codigo em renderer/src/web/price-check/filters/create-plan.ts, create-exchange-plan.ts e create-item-filters.ts, clone de estudo, licenca restritiva, so leitura.

- Nao tem classe Wombgifts mapeada em CLASS_TO_CATEGORY e nenhum tratamento especial de wombgift no price check.
- Primeiro tenta exchange: se o nome estiver na lista estatica da API e rarity for Currency, vira bulk exchange, sem ilvl nenhum, preco de pilha generico.
- Se nao estiver na lista estatica, cai na busca por type exato conhecido, mas ilvl nasce desligado: nf(itemLevel) com enabled false, e ilvlCounts so liga para Normal, unidentified ou Relics. Rarity Currency nao liga.
- corrupted false, collapse true, status securable por padrao.
- Sem Suggested proprio de item, lista ou bulk.

Nos dois caminhos o Guia protege menos que a gente: ou bulk sem nivel, ou type sem ilvl, misturando Signet de ilvl baixo barato com o de 79.

## Conclusao

A hipotese de erro nao se confirma como defeito nosso. Ilvl so com min e o comportamento do EE2, e faz sentido economico: wombgift de ilvl maior cresce item de nivel maior ou igual, entao 80 e comparavel melhor, igual gem nivel 20 aceitando 21. Na foto, os 80 custam 2 Vaal, mesmo preco dos 79, e o mais barato e 1 Vaal ilvl 79, Suggested 1 Vaal nao foi arrastado por nivel maior.

Quem protege ilvl exato, nenhum dos tres. EE2 e Vaal protegem piso 79. Guia nao protege nem piso.

Se Leonardo quiser ilvl exato 79 com max 79, isso diverge do EE2 de proposito e estreita para so o nivel dele. Proposta, sem implementar: adicionar max igual ao min so em wombgift, ou chip editavel Item Level com min e max visiveis para ele fechar quando quiser. Recomendacao: manter piso como EE2, porque nivel maior e melhor e nao barateia o preco, e corrigir so a comunicacao na tela, chip Item Level 79+ em vez de Exact, para nao parecer busca exata de nivel.
