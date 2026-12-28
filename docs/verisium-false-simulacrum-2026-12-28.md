# Verisium, Simulacrum falso em 2026-12-28

## Foto e log

Foto do Leonardo: BEST VISIBLE Simulacrum 9.8 Divine, Armourer's Scrap x6, Blacksmith's Whetstone x6, Arcanist's Etcher x6, lista parcial com etapa Scroll. O pilar nao tinha Simulacrum.

Log do PC, horario UTC:

- 22:18:24 scan anterior, scroll Bottom, 7 recompensas de runa, parcial falso.
- 22:18:45 Alt+E novo, captura 2560x1440, OCR 35 linhas, scroll Top.
- 22:18:46 reconhecidas 4: Simulacrum x1 total 9.8, Armourer's Scrap x6, Blacksmith's Whetstone x6, Arcanist's Etcher x6. Parcial verdadeiro, scroll Top.
- 22:18:51 Alt+E de novo, mesmo resultado.

Nao foi merge antigo. O scan anterior estava completo, parcial falso, entao o acumulado nao entrava. Nao foi segunda leitura, porque 4 recompensas sem empate nao disparam segunda leitura. O Simulacrum entrou no reconhecimento da captura nova.

O OCR bruto nao fica no log, por privacidade. Entao nao da para provar em qual texto da tela a palavra Simulacrum estava. Da para provar o mecanismo que aceitou.

## Causa

Tres falhas juntas:

1. Pool de candidatos sem universo. O reconhecimento usava todos os 606 nomes vivos do poe.ninja, de 13 tipos de economia, incluindo Fragments, Delirium, Ritual, Breach, Abyss e Essences. Simulacrum e fragmento de Delirium, preco 9.80 Divine no poe.ninja, igual a foto. Preco ao vivo nunca foi prova de que o item pode ser recompensa do pilar.
2. Captura de tela inteira com match por substring. Qualquer linha da tela contendo o nome virava recompensa: chat, loot no chao, texto de mapa, tooltip, quest. Linha de recompensa de verdade e nome mais quantidade, nada mais.
3. Join da tela inteira. Nome quebrado em linhas era procurado no texto todo junto, entao texto distante e sem relacao podia montar um nome que nunca foi uma linha.

Merge de scroll tambem era fraco: duas linhas baratas em comum provavam mesmo pilar. Pilar novo no topo com duas linhas de qualidade em comum herdava as linhas caras do pilar anterior parcial.

## Correcao geral, v0.4.179

- Universo de recompensa: nome vivo so reconhece se for familia de recompensa do pilar. Lista estatica, gemas Kalguuran e lineage, aliases em portugues, runas genericas Lesser e Greater, Ancient Rune of, Rune of, Warding Rune of, runa de boss com "'s Rune of", e sufixos Alloy, Saga, Boon, Flux, Crest of, Starlit Ore, Uncut Gem e Emergent. Fragmento, splinter, essence, omen, catalyst e reliquary key nunca reconhecem.
- Formato de linha: a linha do OCR precisa ser o nome mais marcador de quantidade opcional. Frase que menciona o nome nao e linha de recompensa. Vale para nome exato, fuzzy, uncut gem, Thaumaturgic Flux e gema Kalguuran. Empate fuzzy continua sem preco, quantidade nao lida continua sem preco.
- Nome quebrado so junta linhas adjacentes, com quantidade de qualquer uma das duas. Texto distante nao monta nome.
- Merge de scroll estrito: acumula so com leitura rolada para baixo, Middle ou Bottom, com pelo menos duas linhas em comum, ou releitura que nao adiciona nada novo. Pilar novo no topo substitui, nunca herda. BEST VISIBLE e Alt+E apos rolar continuam iguais.
- Outcomes que faltavam na lista estatica entraram: Lesser Jeweller's Orb, Verisium Pile, Random Currency, Krillson's Bay Key e Unique por slot, sem preco inventado.
- Remocao da frase de nivel corrigida: "Level 20 Uncut Skill Gem" nao perde mais o nome, a remocao antiga apagava o resto da linha.

## Testes

Fixture da foto: Simulacrum, Simulacrum Splinter, essence, omen e reliquary key no pool e no OCR, sobram so as tres linhas x6. Frase com Divine Orb e nome montado de linhas distantes nao reconhecem, nome quebrado em linhas adjacentes reconhece com quantidade. Merge: topo com duas linhas em comum nao acumula, Bottom e Middle acumulam, releitura sem novidade mantem, uma linha em comum nao acumula.

Suite completa verde: 354 core, 1 matriz, 46 app, total 401. Cargo.lock sincronizado em 0.4.179.

## Prova pendente

Windows do Leonardo: atualizar para v0.4.179, Alt+E no mesmo tipo de pilar parcial e conferir que Simulacrum nao aparece, rolar no jogo e Alt+E de novo para acumular ate BEST PICK, e abrir pilar novo sem fechar o painel para conferir que nao herda linha do anterior.
