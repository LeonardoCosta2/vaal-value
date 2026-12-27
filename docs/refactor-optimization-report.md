# Refatoracao e otimizacao Vaal Value, aprovada

Data: 2026-12-27. Base comparada: v0.4.126, commit e4e7e36.
Leonardo aprovou em 2026-12-27 e mandou comecar o toast.
Publicado junto na v0.4.127: refatoracao mais toast em
viewport proprio, separado da janela raiz do overlay.

## Tamanho, medido

Fonte Rust rastreada pelo Git, producao e testes inline:

- Antes: 29.557 linhas, 1.559.166 bytes, 1.559,2 KB.
- Depois: 29.303 linhas, 1.546.912 bytes, 1.546,9 KB.
- Producao: menos 254 linhas, menos 12.254 bytes, menos 12,3 KB.

Teste novo de matriz, arquivo separado:

- crates/core/tests/refactor_matrix.rs: 47 linhas, 5.187 bytes, 5,2 KB.
- Contando o teste novo: 29.350 linhas, 1.552.099 bytes, 1.552,1 KB.
- Liquido total: menos 207 linhas, menos 7.067 bytes, menos 7,1 KB.

Diff rastreado: 15 arquivos, 68 insercoes, 324 remocoes.
Binario release nao medido nesta maquina: build Linux release
ficou pesado demais no CPU compartilhado e foi interrompido
para nao travar os testes. Nao invento tamanho de binario.
Ganho de binario esperado pelo profile novo e pela dependencia
removida, prova real so no workflow Windows depois da aprovacao.

## Codigo morto removido, provado por uso zero

App, app/src/main.rs:

- meta_text, panel_head, switch, socket_check, tier_chip,
  split_mod_value e mod_line_job: funcoes sem nenhum chamador.
  Eram resto de design antigo supersedido.
- CompareData.eye_rect: campo gravado e nunca lido desde que
  o quick view virou clique. listing_row agora retorna bool.
- child_ui depreciado trocado por new_child equivalente.

Core:

- ratelimit QUEUE: mutex nunca usado, a fila real e TRADE_QUEUE.
- cooldown_until_unix, essence_icon, is_local_defence_increased,
  rate_limit_remaining_secs, rate_limit_unlock_unix,
  pick_cluster_price, parse_static_currency,
  parse_static_currency_name e static_currency_icon_url:
  funcoes pub com zero chamadores em app, core, exemplos e testes.
- 40 constantes pub com zero uso, mais bloco toggle switchrow
  inteiro e constantes SWITCH orfas do switch removido.
- Warnings reais limpos: mut desnecessario, fetched sobrescrito,
  import e variavel nao usados, parenteses.

Nao removido de proposito: stubs cfg windows que o Linux marca
mortos mas o Windows usa, variantes AppEvent construidas so no
Windows, exemplos smoke de rede, constantes de design ainda
usadas em teste de referencia. Apagar isso quebraria o Windows
ou tiraria prova de design.

## Otimizacoes

1. group_listings(raw.clone()) a cada pagina extra removido.
   Nova grouped_counts conta por referencia, sem clonar nenhuma
   Listing, com teste provando contagens iguais ao agrupamento.
   Ganho: menos alocacao e copia em busca com muitas paginas.
2. sort_bulk_offers nao usa mais remove(0) repetido, que desloca
   o vetor inteiro a cada isca. Conta as iscas e faz um drain.
3. Dependencia serde_json removida do app: zero uso no main.rs,
   Cargo.lock sincronizado local. Menos grafo para compilar.
4. Profile release: opt-level 3, lto thin, codegen-units 1,
   antes opt 2, sem LTO, 16 units. Esperado binario menor e
   codigo quente mais rapido. Custo honesto: build de release
   mais lento no GitHub Actions.
5. eye_rect fora: menos estado copiado no clone do compare.
6. Auditoria profunda depois: variantes TrayLogFolder e
   TrayQuit nunca construidas fora, vetor tiers da quick view
   nunca lido fora, hover vazio, parametro reset_position morto,
   limpeza duplicada e clones mortos do snapshot por frame fora.
7. Origin virou Copy e has_origin nao aloca Vec. Icone baixado
   nao copia bytes de novo. Parse de listings e offers itera o
   JSON por referencia, sem clone profundo da resposta.

Sem mudanca de comportamento: busca, min exato, teto 4,
Suggested, denominacao, Gem sockets, Esc duas etapas, olho
clique active, cores de tier, borda de raridade, waystone
card, Ctrl pin, posicao pelo lado do item e Verisium intactos.

## Testes item por item contra v0.4.126

Matriz nova com 10 casos por tipo, 110 no total: armas de
ataque, caster, armour, shield focus quiver, joias, jewel e
relic, flask e charm, waystone e tablet, gem, currency,
unique magic rare. Cada caso roda parse, defaults de entrada
e corpo da query sem rede, imprimindo classe, raridade, base,
mods marcados, pseudo, property, filtros de gem e query.

Mesma matriz rodada no commit e4e7e36 em worktree limpo e na
arvore refatorada. Saida identica nos 110 casos, mesmo hash
SHA-256 das linhas MATRIX:
f022da53d0593e66757ce247eb9db98fee615355b88fbd0299f927126d70642a

Suite completa: cargo test --locked verde, 333 testes,
302 core, 1 matriz, 30 app. Antes eram 332.
Ao vivo nao rodado: rate limit conhecido e a matriz sem rede
ja prova paridade de query e default. Nenhum preco inventado.

## Nao mexido nesta rodada

Toast dentro do overlay: confirmado, pendencia de amanha com
Leonardo, toast e overlay devem ser superficies separadas.
Nao foi mexido na refatoracao, como combinado.

## Proximo passo

Leonardo le, aprova ou pede ajuste. So depois da aprovacao:
bump de versao, commit, push, tag e conferencia da release
no GitHub. Ate la, nada sobe.
