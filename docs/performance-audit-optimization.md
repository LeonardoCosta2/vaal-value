# Auditoria de performance e otimização, Vaal Value

Data: 2026-12-28, America/Sao_Paulo.
Base: v0.4.156, commit 19bdf48.
Resultado: v0.4.159, com correções da fila de Settings incluídas.
Regras preservadas: funcionalidades, visual aprovado, preço fresco a cada Ctrl+D, nenhum cache velho apresentado como atual, nenhum unsafe novo.

## Diagnóstico

A base já tinha limites importantes: dois workers principais, permit de Expedition, singleflight de rates e de ícones, teto de quatro jobs pós-preço por lote, respostas HTTP com teto de bytes, caches de ícones com teto de entradas e bytes, release com opt-level 3, LTO thin, codegen-units 1 e strip.

Os problemas reais estavam nas bordas: trabalho auxiliar gravando fora da geração, eventos descartáveis, guardas que não eram RAII, cap de ícones só por lote, clones por frame, caches guardando JSON inteiro, IO repetido e timers sem prazo.

## Problemas encontrados e corrigidos

### Correção e vazamento de estado

1. Arte antiga podia pintar em item novo. Preload de currency, trend, chooser, skill, base e socketables agora conferem geração antes de gravar e acordam a UI depois da mudança visível.
2. skill_image_pending podia repintar a 4 fps para sempre. Reset em toda transição de geração, conclusão só com geração e nome conferindo, prazo de 15 segundos no repaint.
3. Update, login e travel dependiam de frame visível. Workers acordam a UI ao concluir, travel é consultado no update central, receiver em voo não é descartado ao fechar, então um segundo POST não duplica. Recheck de update em bandeja agenda um wake no prazo de 6 horas.
4. Trabalho descartado por WorkPermit virava no-op silencioso. run_research retorna aceito ou descartado, filters_dirty volta e status curto aparece, sem repetir query automaticamente.
5. Canal de eventos de 32 slots descartava TraySettings, Menu e ReadyToast em rajada. Virou mailbox coalescente com teto de 64, duplicados de estado colapsam, distintos mantêm ordem, descarte é logado.
6. Guardas de dispatch, Esc, chat e drag não eram RAII e criação de thread podia panicar no hook. Guardas com Drop e Builder::spawn com erro tratado.
7. Singleflight de ícone podia deixar seguidores esperando para sempre. Espera com prazo de 15 segundos e save protegido por catch_unwind, líder sempre publica resultado.
8. Chaves por endereço de Arc sofriam reutilização de endereço. edit_cache, socket e gem guardam o Arc e comparam com Arc::ptr_eq. Textura do item usa identidade do Arc de bytes, sem chave amostrada com colisão.
9. Evicção de texturas limpava o mapa inteiro e podia apagar arte embedded de currency pela sessão. Agora evicta lote de 8 e decodifica no máximo 4 ícones de listagem por frame.
10. Single instance tratava qualquer erro de bind como segunda instância. Só AddrInUse sinaliza, outro erro loga e continua. Sinal virou ready-v1.
11. Refresh de rate salvava clone inteiro capturado antes do fetch e podia reverter alteração do usuário. Agora salva só campos de rate sobre as settings mais novas do disco.
12. OCR lia pipes só depois do processo terminar e podia travar no buffer até o timeout, sem wait no kill. Login usava Command::output sem timeout e sem teto. Os dois drenam pipes durante a execução, teto de 64 KiB por stream, timeout com kill e wait. Login tem prazo de 10 minutos, OCR mantém 20 segundos.
13. Captura Expedition relia o BMP inteiro do disco para detectar scrollbar. Detecção roda nos pixels em memória, BMP continua só para OCR.

### CPU, repaint e threads

1. Hook de teclado: foreground_snapshot com cache por HWND, mesmo foreground não abre processo nem consulta título de novo. wake_ui e sync_viewport_visible clonam o contexto e liberam o lock antes de chamar a UI.
2. Cap de ícones virou global entre gerações, com semáforo e cancelamento de jobs não iniciados quando a geração muda. Gerações sucessivas não passam de quatro downloads.
3. Watcher de mouse dorme 500 ms em bandeja e mantém 50 ms com superfície ativa. Trade hold repinta a cada 500 ms.
4. Frame: CompareData em Arc, candidatos unique em Arc, descrições de skill em Arc, ligas em Arc, mapa de texturas socketable filtrado só para runas e skill da listagem aberta.
5. Exchange trend: quatro workers no máximo, antes treze threads simultâneas competindo com a busca viva.

### RAM, caches e alocações

1. NINJA_CACHE guardava HashMap de Value e clonava no hit. Agora guarda linhas parseadas com nome, base, ícone e trend, teto de 4096 linhas e strings limitadas, Arc compartilhado.
2. EXCHANGE_CACHE guardava Vec de Value e clonava tudo. Agora mapa id para trend parseado, teto de 8192 entradas, Arc compartilhado.
3. Trend limita amostras a 64 pontos.
4. Named rates retornam Arc, refresh parseia cada overview uma vez, dedup com HashSet no lugar de busca quadrática.
5. Log: um mutex só, caminho resolvido só na abertura ou rotação, evento curto sem alocação com Cow.
6. Settings save sem clone inteiro no caminho normal já limitado, clone só quando algum campo passa do teto.
7. Cache de ícone em disco com escrita atômica por temporário e rename, prune no máximo uma vez por minuto no processo, leitor concorrente nunca pega arquivo parcial.
8. Startup de currency lê disco fora do lock e só insere se ausente, sem sobrescrever arte mais nova.

### Rede e dependências

1. Feature socks do reqwest removida. Proxy HTTP por ambiente continua. SOCKS não era requisito do app.
2. Preço continua fresco a cada Ctrl+D. Nenhum cache de listagem foi adicionado.
3. Release mantém opt-level 3, LTO thin, codegen-units 1, debug 0, incremental false e strip true. Panic abort não foi aplicado: hook, workers e guardas dependem de unwind para recuperar, e o ganho não compensava o risco sem prova no Windows.

## Fila de Settings incluída

1. Dropdown: lista flush com a largura do campo, sem frame interno, sem borda dupla, linhas de 36 px, check dourado. Comportamento visual da lista antiga dentro da paleta nova.
2. Hotkeys: coluna de label fixa de 260 px, campos com mesma largura real de 190 px, mesmo x e mesma baseline. A causa era desired_width sem descontar a margem interna do TextEdit.
3. Settings abre centrada no monitor principal, no warm frame e no reveal, com DPI do monitor principal. Rect antigo do jogo no secundário não vence mais. Overlay de price check continua no monitor do jogo, pelo lado do item.
4. Win+Shift+Left e Win+Shift+Right com Settings em foreground movem para o monitor vizinho, preservando tamanho e posição relativa, sem taskbar e sem Alt-Tab. A janela frameless tool window não recebe o atalho nativo do Windows, por isso o hook trata só esse caso.
5. Mockup 1280x720 criado para aprovação antes da mudança visual grande: workspace/vaal-design/settings-1280x720.html, sete páginas clicáveis, nenhuma com rolagem, sidebar de 300 px, main com proporções, tipografia e controles refeitos. Altura menor mantém rolagem só no main, sem cortar controles. A interface maior não foi implementada ainda.

## Medições

Ambiente Linux x86_64 desta VM. Windows não foi medido aqui, prova final é o teste de Leonardo no PC.

| Métrica | Antes, v0.4.156 | Depois, v0.4.159 | Observação |
| --- | --- | --- | --- |
| Testes | 378 verdes | 378 verdes | 333 core, 1 matriz, 44 app |
| cargo test quente | 4655 ms | 2765 ms | Mesma máquina, variação de cache e carga, não é ganho de runtime |
| Dependências normais Linux | 274 linhas únicas | 274 linhas únicas | cargo tree deduplicado |
| Dependências normais Windows | 279 linhas únicas | 279 linhas únicas | Alvo x86_64-pc-windows-msvc |
| Binário release Linux | 15387048 bytes | 15354640 bytes | Menos 32408 bytes, build frio inicial levou 444034 ms |
| Soak automatizado | Não rodado | 20 suítes completas em 39 s, todas verdes | Não é soak de horas, não fingir |
| Startup Windows | Não medido | Não medido | Linux GUI falhou por libxkbcommon-x11 ausente, amostra de startup 21,0 MiB e 30 threads não é idle |
| CPU idle Windows | Não medido | Não medido | Log do PC é a prova |
| RAM Windows | Não medido | Não medido | Sem profiling inventado |
| Threads Windows | Não medido | Não medido | Caps provados por código e teste |
| Latência de busca | GGG domina, log anterior 0,8 a 1,05 s | Sem mudança de caminho de busca | Nenhuma query nova, nenhum cache de preço |

## Testes

1. cargo test --locked --offline --workspace verde, 378 testes.
2. Grupos testados após cada bloco: core, app, ícones, mailbox, identidades Arc, dropdown e Hotkeys, monitor e atalho.
3. Soak curto: 20 execuções da suíte completa, 39 segundos, nenhuma falha.
4. As tags v0.4.157 e v0.4.158 falharam no build Windows do GitHub Actions e não geraram release. Causa encontrada com cargo check para x86_64-pc-windows-gnu: send_event recebia o Arc da mailbox sem referência em código cfg(windows), erro E0308 que o Linux não compila. Corrigido na v0.4.159, check Windows GNU local verde, com shim só para as dependências C no check sem link. Hook, monitor principal, Win+Shift+seta, OCR e login ainda precisam da prova no Windows.

## Problemas restantes

1. Quit continua com process::exit para sair rápido da bandeja, sem coordenação completa de login filho, travel, update e OCR. Mudar isso sem prova pode travar o quit, ficou registrado.
2. Fontes embedded não foram subsetadas além dos subsets já existentes. Risco visual e de glifos sem auditoria de caracteres.
3. Toast pending continua sem expirar por decisão de produto, espera o jogo. Poll de 500 ms mantido.
4. Interface Settings 1280x720 aguarda aprovação do mockup antes de implementar.
5. CPU, RAM, startup e threads no Windows seguem não medidos nesta rodada.

## Arquivos modificados

1. app/src/main.rs
2. app/Cargo.toml
3. crates/core/Cargo.toml
4. crates/core/src/expedition.rs
5. crates/core/src/log.rs
6. crates/core/src/settings.rs
7. crates/core/src/trade.rs
8. crates/core/src/uniques.rs
9. Cargo.lock
10. docs/performance-audit-optimization.md
