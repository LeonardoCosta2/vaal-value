# Pendentes da auditoria, um por um, 2026-12-28

Pedido de Leonardo: arrumar os pendentes da auditoria completa
testando um por um para nao quebrar nada. Cada item virou commit
proprio com teste isolado antes do seguinte. Versao unica
v0.4.177 com os sete itens, prova final no Windows dele.

## 1. Denominacao secundaria do exchange, bae8d42

Listing em Exalted nao tinha conversao e Divine grande lia
milhares de Chaos. Agora a secundaria e a primeira legivel
entre 1 e 999: Divine le Chaos, Chaos le Exalted, Exalted le
Chaos, Chaos grande le Divine. Sem taxa, sem conversao
inventada. Risco baixo, so texto subordinado entre parenteses.

## 2. Pagina extra incompleta sinalizada, acae52e

Pagina de fetch ou exchange que falhava ao lado de paginas que
chegaram sumia em silencio e o preco lia Live como amostra
completa. Agora SearchResult carrega sample_incomplete e o
status diz Live. Some listing pages failed, sample incomplete.
Toda pagina falhando continua erro ou fallback, nunca parcial.

## 3. Cancelamento de geracao antiga, a5e0091

Trocar de item nao parava a busca velha, que seguia gastando
POST, fetch e paginas extras da GGG. Checkpoint cooperativo
entre requests: geracao substituida nao comeca o proximo POST,
par de fetch, pagina extra ou pagina de exchange. HTTP em voo
nao aborta, isso e limite honesto. Erro Cancelled nunca vira
status na tela porque a geracao ja nao e a atual.

## 4. Settings debounce e self test, a8b046a

Editar campo escrevia settings.json a cada frame mudado. Agora
a copia viva atualiza na hora e o disco salva apos 600ms de
edicao parada, com flush ao fechar Settings. O self test lia
os bindings editados e marcava READY mesmo sem estarem ativos:
agora mostra os bindings que o hook instalou na abertura e
avisa que edicao aplica apos reiniciar.

## 5. Hook fila leve, 50b32b7

O callback WH_KEYBOARD_LL logava, formatava, spawnava thread e
travava estado em alguns caminhos. Agora ele so le atomicos,
casa o snapshot imutavel de bindings e faz try_send de um job
pequeno. Quatro workers pre-criados executam log, status,
dispatch, Esc hide, Win+Shift+seta e Ctrl+C manual, fila
limitada de 64 com contador de descartes logado pelo worker.
Foreground quente usa cache atomico de hwnd mais pid do PoE2,
revalidado por pid a cada tecla, snapshot completo so em
janela nova. Teste de fonte garante callback sem log, spawn,
lock de estado e send_event. Risco maior dos sete: caminho
Windows nao compila nesta maquina, sem mingw nem lib.exe, a
prova de compilacao e o build Windows do Actions da tag e a
prova de comportamento e Leonardo no jogo.

## 6. Gem lineage exata, b1addca

O numero principal lineage era a taxa generica poe.ninja por
nome, sem nivel, quality, sockets nem corrupted, podendo ficar
acima do comparavel fresco mais barato. Agora o estimate
instant fresco e o headline e a taxa generica e so fallback
sem amostra utilizavel. O estimate lineage exige variante
exata: mesmo nome, level, quality, sockets, corrupted e twice
corrupted. Gem comum mantem a regra aprovada de min, nivel 21
segue comparavel ao 20.

## 7. Djinn Barya por Area Level e trials, 148a91e

Fixture real de clipboard, classe Trial Coins, raridade
Currency, Area Level 66, Number of Trials 3. O parser guardava
nada disso e a busca caia no slug generico djinn-barya de bulk
exchange, id sem prova oficial e sem linha no poe.ninja
Currency ou Fragments na leitura de 2026-12-28. Agora parser
guarda area_level e number_of_trials, Djinn nunca e currency
exchange, e a busca e type exato Djinn Barya, status securable,
misc area_level com min no nivel do item e max no topo da
faixa de trials: 24 a 44 um trial, 45 a 59 dois, 60 a 74 tres,
75 a 80 quatro. Area 80 nunca mistura com 75. Sem filtro
corrupted, mirrored ou sanctified inventado para moeda de
trial, flavour nunca vira filtro. Limite honesto: a chave
area_level e a do filtro Miscellaneous Area Level por evidencia
publica consistente, payload oficial direto nao foi lido nesta
rodada por rate limit da GGG, prova ao vivo pendente. Se a
chave estiver errada, a busca retorna erro visivel, nunca preco
generico silencioso. Inscribed Ultimatum tem o mesmo padrao e
fica fora sem fixture e decisao proprias.

## Testes

Suite completa verde antes do bump: 351 core, 1 matriz, 46 app,
total 398. Cada item rodou seu teste isolado no commit dele.

## Prova Windows para Leonardo

Atualizar para v0.4.177 e testar um por um: Ctrl+D normal,
troca rapida de item, Esc com quick view e overlay, Alt+E
Verisium, Alt+W com item aberto, W andando com Alt de loot sem
wiki, F5 hideout, pin segurando Ctrl 2 segundos, Ctrl+Alt+D,
Win+Shift+seta em Settings, editar binding e conferir self
test, lineage com listagens, Djinn Barya se tiver uma.
