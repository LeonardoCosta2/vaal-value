<p align="center"><img src="assets/readme-banner.svg" alt="Vaal Value, price check for Path of Exile 2" width="900"></p>

# Vaal Value

Price check nativo em Rust para Path of Exile 2. Sem Electron, sem navegador embutido. O app fica na tray, trabalha em background, não aparece na barra de tarefas e só abre quando você chama.

A fonte do app é Alegreya SC, small caps livre sob OFL e bem próxima da Fontin SmallCaps do PoE. A licença de redistribuição da Fontin não é clara para embutir no instalador, por isso ela não vai dentro do app. O banner acima usa a mesma Alegreya SC embutida.

## Instalação

1. Baixe `VaalValue-Setup-<versão>.exe` na release mais recente do GitHub.
2. Instale normalmente. Não precisa de Rust.
3. Ao terminar, o app abre em Settings para configurar.
4. Escolha a liga, confira o idioma e, se quiser, faça login na conta do Path of Exile em Settings, Market.
5. Clique em Start using Vaal Value. Depois disso ele fica na tray.

Atualizar por cima mantém liga e configurações. Start with Windows começa desligado e só liga se você marcar.

## Atalhos

Todos os atalhos só funcionam com o Path of Exile 2 em foco. Fora do jogo, nada acontece. Todos são editáveis em Settings, Hotkeys, e chat commands em Settings, Chat commands.

| Atalho | O que faz |
| --- | --- |
| Ctrl+D | Price check do item sob o mouse |
| Ctrl+Alt+D | Fixa o overlay aberto, pin |
| Alt+W | Abre a wiki do item |
| Alt+E | Lê o pilar de Verisium da Expedition e precifica as recompensas |
| Shift+Space | Abre Settings |
| F5 | Volta para o seu hideout, comando `/hideout` |
| Esc | Fecha overlay e quick preview |
| Clique esquerdo na tray | Abre o price check |
| Clique direito na tray | Menu rápido com Settings e Quit |

Segurar Ctrl segura o overlay aberto mesmo tirando o mouse de dentro. Soltou o Ctrl, ele fecha ao sair. Clicar fora do menu da tray fecha o menu.

## Como usar no item

1. Passe o mouse sobre o item no jogo.
2. Aperte Ctrl+D.
3. O overlay abre ao lado do inventário com imagem oficial, nome, base, Suggested, Quick e Fair, mods com tier e origem, e os anúncios instant buyout ao vivo.
4. Marque ou desmarque mods, ajuste Min e Max, e passe o mouse sobre Search para buscar de novo. Não precisa clicar, entrar no botão já busca. Clicar também funciona.
5. Passe o mouse no olho de um anúncio para abrir o quick preview comparando seu item com o anúncio, runas, defesa total ou DPS, tier dos dois lados e diferença de roll.
6. Se o anúncio for instant e de outro jogador, o quick preview mostra Travel to Hideout no final para ir ao hideout do vendedor comprar. Seu próprio anúncio ganha o selo Yours e não tem botão de viagem.
7. Trade abre a busca exata no site oficial. Wiki e PoEDB abrem as páginas do item. Why this price explica a sugestão.

### Como a busca pensa

- Item raro e magic busca por categoria e mods marcados, nunca pelo nome. Unique busca por nome, base, corrupted e rolls.
- Resistência elemental usa pseudo total por padrão. Separar só desligando o pseudo.
- Essência, crafted, fractured e runas começam desmarcados. Você remarca se quiser filtrar por eles. Exceções que seguram preço, como flat Mana e chaos resistance em body, já começam marcadas.
- Grants Skill é opcional e começa desmarcada. Marcar busca a skill e o nível exatos.
- Body, helmet e boots buscam defesa total, Armour, Evasion e Energy Shield somados do jeito que o item mostra, inclusive defesa mista.
- Waystone busca por tier exato e pseudo, pack size, drop chance, rarity, effectiveness e quantidade de mods. Os mods explícitos ficam recolhidos e opcionais.
- Tablet busca o tipo exato, uses remaining e os mods marcados.
- Wombgift é item, não currency. Busca nome exato e item level.
- Currency de verdade vai pelo exchange em bulk, com preço ao vivo, bulk, stock e valor do stack.
- Sem relaxamento automático e sem showing cheapest. Zero anúncio é zero, o app não inventa preço.

### Base item

Marque Base item quando quiser precificar a base para craft, não o item rolado.

- Item normal busca base normal pelo nome da base e item level.
- Item magic busca base magic com no máximo 1 prefixo e 1 sufixo marcados.
- Item raro com Base item marcado procura base normal ou magic, nunca anúncio raro.
- Skill concedida só entra se você marcar, porque base com nível de skill pode valer muito sozinha.
- Waystone, tablet, currency, gem e wombgift não têm Base item.

### Suggested, Quick e Fair

O Suggested é calculado uma vez da amostra comparável ao vivo, seguindo o mercado filtrado, sem precificar barato demais. Anúncio inflado, velho e bait isolado sai da conta. Anúncio fresco pesa mais que anúncio parado. Quick fica abaixo do Suggested para vender rápido, Fair é o valor justo de mercado. Com poucos anúncios comparáveis a sugestão aparece com confiança baixa. Sem comparável, sem preço inventado.

## Como usar no pilar de Verisium

1. Abra o pilar de Verisium da Expedition no jogo, com as escolhas visíveis.
2. Aperte Alt+E.
3. O app captura a tela do jogo, lê os nomes das recompensas com o OCR do Windows e consulta preço ao vivo na hora.
4. Cada escolha aparece com ícone, quantidade e valor total. A melhor escolha fica destacada em verde com o selo Best.
5. Escolha a recompensa destacada, ou a que você precisa para o seu craft.

O preço vem primeiro do exchange oficial ao vivo. O poe.ninja só entra se o oficial não encontrar. Isso evita preço atrasado, como alloy aparecendo mais barato do que está no jogo.

Reconhece as recompensas da Expedition: currencies e orbs de todos os tiers, alloys, sagas, crests, starlit ore, fluxes inclusive Thaumaturgic Flux por nível, verisium, logbook, triskelion, runas inclusive Aldur e Warding, uncut skill, support e spirit gems por nível, e as skills Kalguuran e lineage supports como item, precificadas pelo nome exato no trade instant. Boon permanente aparece como permanente, para pegar. Linha sem preço mostra price unavailable, nunca número inventado.

Se reconhecer menos de 2 escolhas, abra o pilar por completo e aperte Alt+E de novo.

## Login e mercado

Settings, Market, Log in to Path of Exile abre a janela oficial de login, Steam funciona. A sessão fica só na sua máquina, criptografada com DPAPI no Windows, nunca vai para log. Logado, as buscas caem no bucket da sua conta e o Travel to Hideout funciona. Log out apaga a sessão.

Se o trade cair, o app mostra o último preço conhecido com idade e confiança baixa. Se o poe.ninja cair, só a conversão fica velha. Os dois fora, Market unavailable. Preço nunca é inventado.

Rate limit é só o real da GGG. O app não tem espera própria, banner de cooldown nem contagem. Uma busca, fetch de 10 anúncios, fila serializada.

## Settings

General, Price check, Hotkeys, Market, Chat commands, Updates e About. Dropdowns próprios do app, janela arrastável, sem barra de rolagem vertical, logo na sidebar e versão no rodapé. A liga escolhida fica salva e só muda quando você trocar.

Chat commands: ligue uma tecla a um texto de chat. F5 com `/hideout` já vem pronto. A tecla cola o comando e envia rápido, sem dar para ver o chat abrir. Nada envia sem você apertar a tecla.

## Updates e bug

O app confere o GitHub ao abrir, avisa a versão nova e o que mudou, e instala no lugar mantendo settings. Report bug abre issue no GitHub. Sem servidor para manter.

## Build no Windows

Instale Rust em https://rustup.rs, depois:

```
cargo build --release -p vaal-value
cargo test
```

Binário: `target/release/vaal-value.exe`.

## Instalador

Script Inno Setup em `installer/vaal-value.iss`. O GitHub Actions em `.github/workflows/release.yml` compila testes e instalador Windows nas tags de release e publica `VaalValue-Setup-<versão>.exe`. O instalador registra em Aplicativos instalados e Painel de Controle, com ícone Vaal Cultivation Orb, e desinstala limpo.

## Nota de arte

Arte de Path of Exile pertence à Grinding Gear Games. O ícone Vaal Cultivation Orb é usado como ícone do app por decisão do produto. Antes de qualquer lançamento comercial, trocar por arte original no mesmo formato ou pedir permissão.
