# Auditoria completa Vaal Value, 2026-12-28

Foto de partida: Woe Branch, Withered Wand, quick view sem arte e skill abaixo.

## Causa do quick view vazio

Fechar o overlay limpava texturas de listing e unique, mas mantinha `art_texture_hashes`. Na próxima abertura com os mesmos bytes, o filtro de decode entendia que a textura já existia e nunca recriava. O mesmo defeito atingia socketable e currency quando a textura era expulsa do cache limitado.

Correções:

- Presença real da textura entra no gate de decode, hash sozinho nunca basta.
- Hashes de listing e unique morrem junto com as texturas ao limpar a busca.
- Hashes têm teto de sessão e hash amostrado com limite por frame.
- Olho clicado decodifica primeiro e entra na fila prioritária de download, respeitando o teto global de dois downloads e singleflight.
- Listing com identidade exata do item conferido pode reusar a arte principal. Base diferente em busca similar nunca recebe arte errada.
- Cache de arte aceita até 1 MiB, igual ao teto de download. Antes, arte oficial entre 512 KiB e 1 MiB baixava e era rejeitada ao guardar.

## Input, overlay e Settings

- Cache de foreground revalida PID a cada leitura. HWND reutilizado não herda identidade do PoE2.
- Repeat de tecla segurada antes do modificador volta para o app ou jogo. Só repeat de combo que já disparou é engolido.
- Esc em camadas: dropdown, edição focada, Settings, quick view, overlay não fixado. Overlay fixado sai só no X ou clique fora, Esc fica com o jogo.
- Sentinel do clipboard falhando aborta a cópia. Item antigo nunca é precificado como atual.
- Macro de chat aborta sem PoE2 em foreground ou sem escrita no clipboard. Nunca cola texto velho.
- Bindings aceitos são só os que o hook executa: letras, Space e F1 a F12. Sem modificador, só tecla de função. Duplicado não entra duas vezes.
- Dropdown de Settings tem altura máxima, scroll e abre para cima quando falta espaço.
- Save de Settings tem lock, temp único, limpeza em erro e valores numéricos limitados. Rate velha ou futura não trava nem libera cedo.

## Verisium

- Captura usa a janela Path of Exile 2, nunca o app foreground qualquer. Overlay em foreground não vira foto do próprio painel.
- OCR bruto não entra mais no log.
- Merge parcial só com pelo menos dois rewards em comum, prova mínima de mesmo pilar.
- Quantidade não lida ou nome ambíguo não recebe preço unitário nem total.
- Scan substituído não dispara novas queries de gem ou exchange.

## Busca e preço

- Waystone com filtro em `map_filters` não é busca genérica. Suggested volta.
- Currency base usa id oficial: Regal `regal`, Augmentation `aug`, Alchemy `alch`, Annulment `annul`, Transmutation `transmute`, Jewellers `jewellers`, Fusing `fusing`, Chance `chance`.
- Gate 429 usa `fetch_max`, prazo maior nunca encurta. Retry curto recheca o gate antes de reenviar.
- Listing `gone` sai da amostra de preço e do voto por seller.
- Refresh parcial do poe.ninja mescla sobre o cache anterior, tipo que falhou não some por 31 minutos.
- Primeira dupla de fetch com uma página boa e outra 429 segue com a página boa.
- Uncut gem usa `gem_level` do parser e classe Uncut Gems nunca cai em busca sem identidade.
- Preço não finito é ignorado. Preço minúsculo arredonda com precisão proporcional, Suggested e Quick nunca negativos.

## Pendentes honestos

- Callback do hook ainda pode logar e spawnar em alguns caminhos. Reduzir isso exige fila leve dedicada e prova no Windows.
- Settings ainda salva em edição sem debounce completo e self test pode ler binding editado antes de reiniciar.
- Hash de arte amostrado é atalho de decode, identidade continua na chave estruturada e na URL oficial.
- Prova final é Leonardo no Windows: Woe Branch ou outra wand, fechar e reabrir, olho em listing novo, Esc pinado, Settings Esc, Alt+E, Ctrl+D e Alt+W com item aberto.

## Testes

Suíte completa verde antes do bump: 346 core, 1 matriz, 45 app, total 392.

## Segunda passagem, v0.4.176

- Thaumaturgic Flux por nível gera `thaumaturgic-flux-20`, nunca slug com parênteses.
- Unique legacy nunca é oferecido nem auto-identificado, no helper e no mapa de produção.
- Índice de candidatos unique respeita gate 429 conhecido e falha fica cacheada por 5 minutos, sem repetir request a cada Ctrl+D.
- Stat index em memória expira em 24 horas igual ao disco, liga nova não exige reiniciar o app da bandeja.
- Cluster de currency conta um voto por seller, oferta mais barata dele, nos dois caminhos de exchange.
- Tabela bulk seleciona as 20 ofertas convertidas mais baratas antes de truncar e mantém exibição Divine primeiro para bait não liderar.
- Retry simplificado preserva equivalência de origem em grupo count min 1, nunca só o primeiro filtro.
- Pendente com fixture real: variante Djinn Barya por Area Level e trials, sem inventar id oficial. Gem lineage genérico contra estimate exato, página extra incompleta sinalizada, cancelamento de geração antiga e denominação secundária do exchange ficam para correção com prova própria, sem provisório.
