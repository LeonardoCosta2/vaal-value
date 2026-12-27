# Verisium com barra de rolagem

Data: 2026-12-27. Pergunta do Leonardo: painel de recompensas com barra de rolagem e muitos itens, o que fazemos. Nada implementado, só investigação e proposta.

## Hoje, nosso Alt+E

Uma tecla, uma foto da tela do jogo, OCR do texto visível, match contra nomes conhecidos, preço ao vivo, lista ordenada do melhor total para o pior, selo BEST PICK no maior total. Evidência: `run_expedition` em `app/src/main.rs`, `match_rewards` e `sort_rewards` em `crates/core/src/expedition.rs`, selo em `expedition_ui`.

Detalhes que importam para rolagem:

- Só lê o que está visível na foto. Item fora da área rolada não existe para a leitura.
- Segunda captura só quando reconhece menos de 2 recompensas, e ela substitui a primeira se achar mais. Não junta leituras.
- Apertar Alt+E de novo depois de rolar começa leitura nova e substitui a lista anterior. Os cards anteriores ficam na tela durante a nova leitura, mas o resultado novo troca tudo, sem acumular.
- Não detecta barra de rolagem, não avisa leitura parcial, não pede para rolar.
- BEST PICK é o melhor entre os visíveis reconhecidos, mas o selo não diz isso. Se o melhor item está fora da tela, o selo aponta errado com cara de certeza.
- Dedup dentro de uma leitura já existe: mesmo nome fica com a maior quantidade. Isso ajuda a juntar leituras depois sem duplicar, mas hoje não é usado entre leituras.

## Hoje, Guia do Exilado Remnant

Mesma limitação, provado no clone de estudo. Uma tecla, uma foto, sem clique e sem timer relendo a tela, comentário no topo de `rewards-scan.cjs`. Segunda leitura é da mesma foto, só nomes, para fogo atrás do livro. Preço ao lado da linha visível e melhor recompensa entre as linhas lidas, `bestReward` em `remnant-match.ts`. Apertar de novo substitui o resultado, `onShow` limpa estado. Sem detecção de rolagem, sem juntar leituras, sem aviso parcial.

Conclusão: os dois têm o mesmo furo. Quem rola e aperta de novo perde a primeira parte. Quem não rola pode pegar Best pick errado.

## Proposta

1. Detectar rolagem na foto. Barra fina na borda da lista do painel, posição do thumb diz se está no topo, meio ou fim. Se não der para detectar com certeza, tratar lista cheia até a borda inferior como suspeita de parcial. Nunca afirmar completo sem prova.
2. Leitura parcial honesta. Selo vira BEST VISIBLE, status diz Partial list, scroll and press Alt+E again. Pill de etapas ganha etapa Scroll quando parcial.
3. Juntar leituras da mesma abertura. Segunda leitura após rolar acumula na lista, dedup por nome e quantidade igual ao dedup atual, quantidade diferente do mesmo nome mantém as duas linhas ou a maior com marca, decisão na implementação com teste. Preço reaproveita, só precifica item novo.
4. Cobertura. Thumb no fim e última linha repetida da leitura anterior fecha a lista. Aí selo volta a BEST PICK final. Fechar overlay, trocar de painel ou passar tempo curto limpa o acumulado, para não misturar dois pilares.
5. Sem rolagem automática. App não manda scroll nem clique no jogo. Leonardo rola, aperta Alt+E, a gente junta. Igual regra de não mexer no input do jogo.

Risco principal: detectar barra errado em resolução ou escala diferente. Mitigação: parcial é só aviso e selo, nunca esconde preço nem bloqueia escolha. Errar para parcial é seguro, errar para completo é o furo atual.

## Decisão pedida

Aprovar as cinco, ou começar só por aviso parcial e BEST VISIBLE, que já elimina o erro silencioso sem juntar leituras.

## Implementado em 2026-12-27, v0.4.126

Leonardo aprovou tudo, rolagem manual dele, app nunca manda scroll ou clique no jogo. Pill de etapas Photo, OCR, Second read, Prices e Scroll em parcial. Segunda leitura dos nomes quando reconhece menos de 4 ou empata nome, juntando sem substituir leitura boa. Empate fuzzy e quantidade não lida ficam sem preço, selo No price, not guessed. Nomes em português reconhecem para o nome canônico em inglês, OCR tenta en-US, pt-BR e perfil. Posição da linha na captura marca ponto na faixa lateral da lista, preço continua ao lado do nome no card, overlay não desenha sobre o jogo nem rouba foco ou mouse. Barra de rolagem detectada na captura, posição topo, meio ou fim, lista cheia sem barra é suspeita parcial, parcial lê BEST VISIBLE e pede rolar e apertar Alt+E de novo, leituras da mesma abertura juntam sem duplicar reaproveitando preço e só precificando item novo, barra no fim fecha BEST PICK, fechar overlay limpa acumulado. Prova final é teste do Leonardo no Windows em Remnant com rolagem.
