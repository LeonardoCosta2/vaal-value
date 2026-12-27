# Verisium no Guia do Exilado, é real?

Data: 2026-12-27. Só leitura do clone de estudo, licença restritiva, nenhum código copiado. Nada implementado.

## Resposta curta

É real e está ligado na UI, mas vem desligado por padrão e sem hotkey. Não é mockup nem dado estático. Também não é só Verisium: é um scan de recompensas com três telas, Remnant de Runeshape Combinations, Ritual e Well. A parte que interessa aqui é o Remnant.

## Evidência no Guia

- Config padrão: rewardsScan enabled false, minExalted 50, hotkey rewardsScan vazia. O jogador liga em Settings e escolhe a tecla. Runeshape F9 é outra tela, a de combinações de runa.
- Hotkey registrada só com enabled e tecla definida, chama scanOnce e prepara OCR antes do primeiro uso.
- Captura: uma foto da janela do jogo por tecla, sem timer lendo tela, sem clique. Recorta a região do painel, OCR do Windows via PowerShell residente, inglês ou português conforme nome do jogo.
- Classificação da tela separa remnant, ritual e well. No Remnant, segunda leitura só dos nomes quando efeito de fogo atrás do livro atrapalha.
- Dados: runeshape-rewards.json com 197 recompensas, 124 Runes, 43 Currency, 26 Expedition, 4 UncutGems. Nome e categoria, quantidades possíveis no arquivo mas o preço usa a quantidade lida na tela.
- Casamento: linha no formato quantidade x nome, nome mais próximo com até 15 por cento de letras erradas, nível de gem ou Flux tem que bater exato, empate não decide. Quantidade não lida mantém nome sem preço, nunca inventa.
- Preço: só poe.ninja, páginas Currency, Ritual, Verisium e as categorias das recompensas. Total é unitário vezes quantidade, melhor recompensa destacada só com mais de uma precificada. Exibição Divine acima de 1, Exalted abaixo. Cache poe.ninja com idade máxima e refresh em background enquanto há interesse, falha mantém preço antigo por um tempo.
- UI: overlay sem pegar mouse, preço ao lado da lista na posição da linha, pill de progresso com etapas, erro fecha sozinho em 4,5 segundos, hora da leitura.
- Demo existe separada com preços falsos só para demonstração, caminho real não usa demo fora de hash demo.

## Comparação com nosso Alt+E

Nosso ganha em preço: exchange oficial primário com banda de sanidade de 0,5x a 2x sobre poe.ninja, poe.ninja fallback, denominação seguindo mercado, gem Kalguuran e lineage como item por trade instant, Boon sem preço com aviso, uncut e Thaumaturgic Flux por nível, lista estática ampla de nomes do pillar mais nomes vivos do ninja, fuzzy e nome quebrado em duas linhas, quantidade em vários formatos.

Guia ganha em leitura e apresentação: OCR residente preparado antes, segunda leitura dos nomes no Remnant, preço desenhado ao lado da linha na tela em vez de lista separada ordenada, pill de etapas, nomes em português, empate de nome não decide em vez de chutar, nível tem que bater exato no casamento fuzzy.

Guia perde em preço: só poe.ninja com cache, sem exchange oficial, sem banda, sem denominação de mercado, sem gem item por trade. Alloy e Saga ele busca nas páginas Ritual e Verisium do ninja, nós já vimos ninja atrasado contra exchange no caso Prismatic Alloy.

## Extraível como comportamento, sem implementar

1. Preço ao lado da linha reconhecida, mantendo nossa lista ordenada como resumo.
2. Segunda leitura só dos nomes quando a primeira reconhecer pouco.
3. Empate fuzzy não decide, mostra sem preço em vez de chutar nome.
4. Pill de etapas durante OCR e preço.
5. Nomes em português se um dia o app tiver PT.

Não extrair: preço só poe.ninja com cache, desligado por padrão sem hotkey, demo com preço falso.

## Implementado em 2026-12-27, v0.4.126

As cinco melhorias extraíveis entraram no nosso Alt+E com preço nosso mantido, exchange oficial primário e poe.ninja fallback. Detalhe e rolagem manual em verisium-scroll.md.
