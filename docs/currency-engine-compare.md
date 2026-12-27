# Motor currency: Vaal Value, Exiled Exchange 2 e Guia do Exilado

Avaliação de leitura e teste ao vivo, sem implementação. Data da leitura: 2026-12-27.
Liga do teste: Conquerors of Wraeclast, softcore, que é o padrão atual do Vaal Value.
Versão lida no repositório: v0.4.124. O contexto recebido citava a página currency da
v0.4.118, e o código atual já passou dela, então esta avaliação vale para o código de hoje.

Regra de leitura respeitada: o Guia do Exilado tem licença restritiva. Nada de código,
tabela ou texto dele foi copiado aqui. Só o comportamento foi descrito, com palavras próprias.
O Exiled Exchange 2 foi lido como clone de estudo, também sem copiar código.

## Resumo direto

1. Os dois projetos de referência fazem menos do que o Vaal Value já faz no preço principal.
   Nenhum dos dois calcula cluster, sanidade contra poe.ninja, Best, Bulk e Stock como resumo,
   nem escolhe um preço único para o jogador. Eles mostram a tabela de ofertas e deixam a
   leitura para a pessoa. O nosso cluster substancial com profundidade e banda de sanidade é
   uma camada que não existe neles, e é justamente a camada que protege contra oferta isca.
2. Onde eles são mais econômicos é no número de buscas. Os dois fazem uma única busca exchange
   por checagem, pagando em Divine, Exalted e Chaos ao mesmo tempo, tirando a própria moeda
   checada da lista de pagamento. Nós fazemos duas buscas sempre, e ainda incluímos a própria
   moeda como forma de pagamento dela mesma, o que é desperdício puro.
3. Onde eles são mais cuidadosos é em três detalhes de leitura da oferta: descartam anúncio
   com mais de uma oferta, mostram quantos lotes o estoque realmente cumpre, e oferecem filtro
   de estoque mínimo pela pilha do jogador. Nós não fazemos nenhum dos três na tabela.
4. O ponto fraco nosso mais claro apareceu no teste ao vivo com Mirror of Kalandra: mercado
   fino e caro, com só duas ofertas reais dentro da banda, não forma cluster, e aí o preço
   principal cai para o poe.ninja mesmo com oferta viva mais barata na tela. Os dois projetos
   de referência não têm esse problema porque não escolhem preço, mas para nós é um furo real
   da regra atual.
5. O volume por hora nosso vem de um campo do poe.ninja dividido pelo preço unitário. Para
   itens raros o número lido ao vivo é plausível. Para Divine e Chaos o número fica enorme e
   igual nos dois lados do par, o que pede confirmação do significado do campo antes de tratar
   o rótulo por hora como fato para moeda principal.

## De onde vem o preço nos três

### Fonte comum: exchange oficial

Os três usam o mesmo endpoint oficial de troca em massa da GGG, o exchange do trade2, com
corpo no formato novo, status online, lista de moedas de pagamento, item desejado e ordenação
pelo valor de pagamento crescente. Não é a busca instantânea de item, que é outro endpoint,
usado para equipamento e gemas identificadas. Para currency e stackable, ninguém usa busca
instantânea nos três projetos. A diferença está no que cada um faz com a resposta.

A resposta do exchange traz, por anúncio, a oferta com moeda e quantidade de pagamento,
quantidade do item por lote, estoque do vendedor, conta e data de indexação. O preço unitário
é sempre pagamento dividido por lote. A ordenação do servidor é pelo valor bruto de pagamento,
não pelo preço unitário convertido, e esse detalhe manda em quase todas as decisões abaixo,
porque uma página de 100 linhas ordenada por valor bruto mistura denominações e pode esconder
o cluster real, que foi exatamente o problema que motivou a nossa divisão em duas buscas.

### Exiled Exchange 2

- Uma busca só, pagando em Divine, Exalted e Chaos, removendo a moeda checada. Para Divine
  Orb paga em Exalted e Chaos, para Chaos Orb paga em Divine e Exalted, para Exalted Orb paga
  em Divine e Chaos, e para qualquer outra stackable paga nas três.
- Separa a página recebida por moeda de pagamento, ordena cada grupo pelo preço unitário
  naquela moeda e mostra 8 linhas por aba, com abas Exalted, Chaos e Divine e o total
  estimado de cada aba no botão.
- O total por aba é chute declarado no próprio comportamento: quando a página veio cheia e a
  aba Exalted ficou com menos de 8 linhas, ele marca a aba como não carregada e só busca de
  novo, pagando só em Exalted, quando a pessoa clica na aba. É uma segunda busca preguiçosa,
  só sob demanda e só para a aba faminta.
- Descarta anúncio com mais de uma oferta, porque a oferta extra pode ser de outro par.
- A tabela mostra preço unitário, razão de lote no formato pagamento por lote, estoque,
  quantos lotes inteiros o estoque cumpre com aviso quando o estoque é menor que um lote,
  data relativa com status da conta e vendedor opcional.
- Filtro de estoque mínimo existe como opção ligada ao tamanho da pilha, desligado por padrão
  salvo configuração do jogador. Quando ligado, manda o mínimo na própria query.
- Nenhum cluster, nenhuma sanidade, nenhum preço escolhido. A aba inicial é a de maior total
  entre a moeda principal configurada e Divine.
- poe.ninja entra por um proxy próprio do projeto, com atualização a cada 31 minutos quando
  houve interesse nos últimos 20 minutos, e serve para taxa de conversão, valor de pilha,
  tendência e preço de referência de item. A denominação de exibição segue a moeda principal
  escolhida, Exalted ou Chaos, e só sobe para Divine perto de 1 Divine, com uma faixa de
  arredondamento em volta de 1 Divine.
- Cache de busca exchange de 300 segundos pela query inteira mais a liga. Rate limit próprio
  que aprende com os cabeçalhos da GGG e recusa enfileirar espera longa, avisando para tentar
  de novo em vez de empilhar pedido.

### Guia do Exilado

- Também uma busca só, pagando em Divine, Exalted e Chaos sem a moeda checada, status online
  ou qualquer um conforme o filtro, ordenação igual, e estoque mínimo opcional pela pilha,
  desligado por padrão, com botão visível na tela para ligar.
- Descarta anúncio com mais de uma oferta, igual ao EE2.
- Converte cada oferta para Divine usando as taxas do poe.ninja, ordena tudo junto pelo valor
  em Divine, guarda até 60 linhas e mostra 12 por moeda de pagamento escolhida nos chips.
  O chip conta quantas linhas da página pagam naquela moeda, não o total do mercado.
- A tabela mostra taxa unitária, valor convertido em Divine quando o pagamento não é Divine,
  razão de lote, estoque, lotes cumpríveis e data, com vendedor opcional.
- poe.ninja é buscado direto, por tipo de economia, com a mesma cadência de 31 minutos e
  interesse de 20 minutos, cache em memória, e um cuidado que nós não temos: quando a liga é
  cotada pelo poe.ninja em Exalted ou Chaos em vez de Divine, ele rebaseia preço, variação,
  sparkline e volume para Divine antes de usar. Sem taxa de Divine conhecida, ele prefere não
  mostrar preço a mostrar preço errado.
- Junto da tabela vai um cartão de referência do poe.ninja com preço, variação de 7 dias,
  volume, sparkline e itens vizinhos de preço parecido, buscado em paralelo sem travar a
  tabela. Se o poe.ninja falhar, a tabela aparece mesmo assim, só sem conversão.
- Denominação de exibição: Divine a partir de 0,8 Divine, abaixo disso a moeda principal
  configurada. A oferta em si continua mostrada na moeda em que o vendedor pede.
- Cache de exchange de 5 minutos, rate limit por tipo de pedido aprendido dos cabeçalhos,
  com espera acima de 1,5 segundo virando aviso em vez de fila, e reserva de vagas para o
  price check não ficar atrás de leituras longas.
- Nenhum cluster, nenhuma sanidade, nenhum preço escolhido, igual ao EE2.

### Vaal Value hoje

- Duas buscas exchange por checagem de currency, sempre: uma pagando em Chaos e Exalted,
  outra pagando só em Divine. A divisão nasceu de caso real, em que a página única ordenada
  por valor bruto encheu de ofertas de denominação mínima e o cluster real de 5 Chaos nunca
  entrou na página, deixando o poe.ninja velho mandando no preço.
- As duas respostas são fundidas antes da escolha de preço. O cluster é calculado sobre a
  resposta completa, não sobre a tabela cortada, o que está certo.
- Cluster substancial: ofertas dentro de 3 por cento de preço agrupam, o grupo precisa de
  5 ou mais vendedores, ou 3 ou mais com profundidade de estoque de 10 ou mais contando no
  máximo 10 por vendedor, para uma baleia sozinha não fingir mercado. Um cluster vizinho até
  25 por cento mais caro com pelo menos 1,5 vez a profundidade vence o mais barato fino,
  porque o preço modal é o que vende de verdade e o fino fica piscando a cada checagem.
- Sanidade contra poe.ninja: só oferta entre metade e o dobro da referência entra no cluster.
  Sem cluster dentro da banda e com referência existente, o poe.ninja fica. Sem referência,
  cai para a terceira oferta mais barata depois de remover isca isolada muito abaixo da
  terceira.
- Só oferta cumprível precifica no cluster, ou seja, estoque maior ou igual ao lote. A
  profundidade usa estoque dividido pelo lote.
- Denominação segue o mercado: o preço principal sai na moeda da oferta do cluster vencedor,
  então item que negocia em Chaos lê em Chaos e item que negocia em Divine lê em Divine.
  Quando quem manda é o poe.ninja, a denominação vira regra de magnitude, Divine a partir de
  1 Divine e Exalted abaixo disso, nunca Chaos nessa rota. Em outra parte do código, a regra
  geral de exibição usa Divine a partir de 2, Exalted no meio e Chaos só para valor bem
  pequeno. São duas regras de magnitude diferentes convivendo.
- Best, Bulk e Stock seguem a oferta do cluster vencedor, com o maior estoque entre as
  ofertas daquele preço e moeda. A tabela mostra 5 linhas, Price, Bulk, Stock e Listed,
  ordenadas por valor em Divine por unidade depois de remover isca isolada abaixo de 35 por
  cento da terceira linha.
- Volume por hora e variação de 7 dias vêm da linha do poe.ninja: volume é o campo de volume
  em moeda principal dividido pelo preço unitário em moeda principal. Sem campo, nada é
  inventado e a linha some.
- poe.ninja é buscado direto em 13 tipos de economia em paralelo, com cache de 31 minutos
  do mapa de taxas. O preço de referência é lido como Divine por unidade sempre, sem
  rebasear quando a liga é cotada em outra moeda principal.
- Sem cache de exchange: cada checagem paga as duas buscas de novo. Rate limit é fila serial
  de todos os pedidos ao trade, gate duro durante restrição real de 429 com Retry-After, e
  uma única nova tentativa só quando a espera é de 5 segundos ou menos. Não há espaçamento
  inventado nem modelo preventivo de orçamento pelos cabeçalhos, por decisão sua repetida.
- A tabela aceita anúncio com várias ofertas e lê todas elas, diferente dos dois projetos.
  A tabela também não exige estoque cumprível, não mostra lotes cumpríveis e não tem filtro
  de estoque mínimo pela pilha. O total matched exibido é o total só da primeira busca, a de
  Chaos e Exalted, não a soma das duas nem o total por denominação.

## Teste ao vivo

Método: primeiro poe.ninja, depois uma busca exchange por currency no formato dos dois
projetos de referência, pagando nas três moedas menos a própria, espaçado de 7 segundos entre
buscas. A busca de Preserved Jawbone recebeu 429 com espera de 20 segundos e o teste parou
ali, como pedido. Mirror of Kalandra já tinha respondido antes, numa tentativa anterior em
que as respostas grandes falharam na leitura local e só a dele, pequena, passou. Nenhum preço
abaixo foi inventado: tudo é leitura da resposta ou do poe.ninja naquele momento.

Taxas do poe.ninja no momento: 1 Divine igual a 374,2 Exalted e igual a 24,87 Chaos, moeda
principal da liga em Divine.

| Item | poe.ninja, Divine por unidade | Variação 7 dias | Volume bruto do campo | Volume dividido pelo preço |
| --- | ---: | ---: | ---: | ---: |
| Divine Orb | 1 | mais 10,43 por cento | 267480 | 267480 por hora no nosso rótulo |
| Chaos Orb | 0,0402 | menos 9,45 por cento | 267480 | cerca de 6,65 milhões por hora |
| Exalted Orb | 0,002672 | menos 20,98 por cento | 12320 | cerca de 4,61 milhões por hora |
| Preserved Jawbone | 0,008265 | menos 37,37 por cento | 61,47 | cerca de 7437 por hora |
| Mirror of Kalandra | 2204 | mais 70 por cento | 94414 | cerca de 42,8 por hora |

Leitura do volume: para Preserved Jawbone e Mirror o resultado é plausível como itens por
hora. Para Divine e Chaos o campo bruto é exatamente igual nos dois, 267480, o que indica
volume do par contado dos dois lados, e o resultado em itens por hora fica grande demais para
aceitar sem confirmar a janela e a unidade do campo. O campo também traz a moeda de maior
volume e a taxa dela, que hoje nós ignoramos. Antes de confiar no rótulo por hora para moeda
principal, vale confirmar a semântica no próprio poe.ninja ou comparar com o número que a
página dele mostra para o mesmo item.

### Divine Orb

Busca pagando em Exalted e Chaos: total 24, página com 24 anúncios, 4 deles com mais de uma
oferta, que EE2 e Guia descartariam e nós lemos.

- Pagando em Chaos, 8 ofertas na página: 25, 25, 30, 30, 31, depois 45, 60 e 300 Chaos por
  Divine. Contra a taxa do poe.ninja de 24,87, as duas de 25 são o mercado fino e 30 a 31 é
  onde há mais estoque.
- Pagando em Exalted, 12 ofertas: 330, 330, 360, 369, 370, 370 com estoque de 965, 400, 400.
  Contra 374,2 do poe.ninja, o cluster substancial dentro da banda pela nossa regra cai em
  360 Exalted, com 4 vendedores e profundidade alta, e seria o nosso preço principal para
  Divine Orb, abaixo da referência. É defensável como preço de venda rápida, mas mostra que
  para a própria moeda principal o cluster pode puxar o preço para o lado barato fino, porque
  330 ficou fora do grupo por pouco, já que 330 vezes 1,03 não alcança 360.
- EE2 mostraria as duas abas com 8 linhas cada e nenhum preço escolhido. O Guia ordenaria
  tudo convertido e mostraria 12 da moeda escolhida. Nós mostramos preço único, Best, Bulk e
  Stock, e 5 linhas misturadas.

### Chaos Orb

Busca pagando em Divine e Exalted: total 61, página com 61 anúncios, 5 com mais de uma oferta.

- Pagando em Divine, 37 ofertas, quase todas em lote grande: 1 Divine por 20 Chaos, 10 por
  200, 1 por 17, 10 por 151, 1 por 15, 2 por 30, e uma isca de 1 Divine por 1 Chaos no meio
  da página por causa da ordenação por valor bruto. O preço unitário real fica entre 0,05 e
  0,0714 Divine, acima dos 0,0402 do poe.ninja, porque quem vende Chaos pedindo Divine cobra
  o lote.
- Pagando em Exalted, 19 ofertas: duas iscas de 1 Exalted por 1 Chaos, depois 14, 15, 15, 15
  em lote de 300 por 20 com estoque 600, 17, 17. O cluster substancial é 15 Exalted, que
  convertido dá 0,0401 Divine, praticamente igual ao poe.ninja. É o nosso preço principal
  esperado e está certo, na denominação em que o mercado realmente negocia Chaos, que é
  Exalted, não Divine.
- Este é o caso em que a nossa divisão em duas buscas se paga: na página única, 37 das 61
  linhas são ofertas em Divine de lote grande e isca, e o cluster de 15 Exalted só aparece
  porque a página ainda coube. Com total maior, ele seria empurrado para fora, como já
  aconteceu com outros itens.

### Exalted Orb

Busca pagando em Divine e Chaos: total 62, página com 62 anúncios, 2 com mais de uma oferta.

- Pagando em Divine, 46 ofertas: 1 Divine por 280 Exalted, 1 por 160, 2 por 301, 4 por 600,
  4 por 600, 1 por 120, e isca de 1 por 1. O melhor lote real, 280 por Divine, é bem pior que
  os 374,2 do poe.ninja, porque esse é o lado de quem quer Divine e entrega Exalted em lote.
- Pagando em Chaos, 14 ofertas: 5 Chaos por 35 Exalted e 20 por 140, que dão 7 Exalted por
  Chaos, depois 7 por 10, e uma fileira de iscas de 1 Chaos por 1 Exalted com estoque alto.
- Nenhum cluster substancial dentro da banda nessa página única, então pela nossa regra o
  poe.ninja fica e o preço principal lê 1 Exalted, que é o esperado para a própria moeda.
  Com as nossas duas buscas separadas, a página de Chaos e Exalted traria mais ofertas em
  Chaos e a de Divine traria só ofertas em Divine, mas o resultado final para Exalted Orb
  provavelmente continuaria sendo a referência. Aqui a segunda busca é gasto sem ganho.
- Detalhe importante de leitura: preço de compra e preço de venda no exchange não são o
  mesmo número. Para Exalted Orb, comprar pagando Chaos sai perto de 7 por Chaos, e vender
  pedindo Divine sai perto de 280 por Divine. Os dois projetos de referência não explicam
  isso, só mostram a tabela. O nosso preço único esconde essa diferença, o que é bom para
  leitura rápida e ruim quando a pessoa quer saber por quanto vende a pilha dela.

### Preserved Jawbone

Não houve leitura exchange ao vivo: a busca recebeu 429, espera de 20 segundos, e o teste
parou sem repetir, como pedido. O que dá para afirmar é só o poe.ninja: 0,008265 Divine por
unidade, que convertido dá cerca de 3,09 Exalted ou 0,206 Chaos por unidade, variação de
menos 37,37 por cento em 7 dias e volume plausível de cerca de 7437 por hora pelo nosso
cálculo. A query que seria montada nos três lados é a mesma forma: nós pagaríamos em Chaos e
Exalted numa busca e Divine na outra, EE2 e Guia pagariam nas três numa busca só. Pela
magnitude, a busca em Divine é quase inútil para esse item, porque ninguém precifica jawbone
de 3 Exalted em Divine sem cair em oferta de denominação mínima, e é exatamente o tipo de
caso em que a nossa segunda busca gasta rate limit sem trazer cluster.

### Mirror of Kalandra

Busca pagando em Divine, Exalted e Chaos: total 2, página com 2 anúncios, nenhum com mais de
uma oferta. As duas ofertas pagam em Divine: 1990 Divine com estoque 1 e 2000 Divine com
estoque 1. Nenhuma oferta em Exalted ou Chaos.

- poe.ninja diz 2204 Divine. As duas ofertas vivas estão dentro da banda de sanidade, entre
  metade e o dobro, e são mais baratas que a referência.
- Pela nossa regra atual, duas ofertas não formam cluster substancial, existe referência,
  então o cluster retorna nada e o preço principal cai para o poe.ninja, 2204 Divine, mesmo
  com 1990 e 2000 vivos na tabela logo abaixo. Para item raro e caro, isso mostra preço
  velho e mais alto que o mercado real, que é o oposto do que a sanidade deveria fazer.
- EE2 e Guia mostrariam as duas linhas e pronto, sem preço escolhido para errar. O nosso
  Best, Bulk e Stock seguiria a oferta do preço principal quando ela existe na tabela, e como
  2204 não existe em nenhuma linha, cairia para a contagem de linhas, o que pode deixar o
  resumo e o preço principal contando histórias diferentes na mesma tela.

## O que podemos fazer, proposta sem implementar

Em ordem de valor por risco, para você aprovar item a item. Nada aqui foi implementado.

1. Mercado fino e caro usa oferta viva dentro da banda. Quando não há cluster, mas há poucas
   ofertas cumpríveis dentro da banda de sanidade, o preço principal deveria sair dessas
   ofertas, por exemplo a segunda mais barata ou a mediana das poucas, e não do poe.ninja.
   O caso Mirror, 1990 e 2000 contra 2204 de referência, é o teste perfeito. A banda continua
   protegendo contra isca, porque oferta fora de metade ao dobro continua fora.
2. Parar de pagar a própria moeda. Divine Orb não precisa de busca pagando em Divine, Chaos
   Orb não precisa de Chaos no pagamento, Exalted Orb não precisa de Exalted. Isso corta
   ruído da página e, nos casos de moeda principal, pode cortar uma busca inteira.
3. Segunda busca só quando ela pode mudar o preço. Hoje são sempre duas. A proposta é busca
   principal primeiro, na denominação que a magnitude da referência indica, e a segunda só
   quando a primeira não formou cluster, ou veio cheia com a denominação provável faminta,
   no espírito da aba preguiçosa do EE2, mas automático e com teto de duas buscas. Para item
   barato como Preserved Jawbone, a busca em Divine nem sairia. Para item caro, a de Chaos e
   Exalted talvez nem saísse. Isso economiza rate limit justamente onde o 429 machuca.
4. Descartar anúncio com mais de uma oferta na leitura de currency, igual aos dois projetos.
   No teste, foram 4 de 24, 5 de 61 e 2 de 62 anúncios. Hoje lemos todas as ofertas deles, o
   que pode contar o mesmo vendedor duas vezes no cluster e misturar par errado na tabela.
5. Tabela só com oferta cumprível, ou com aviso de lote não cumprível. Mostrar lotes
   cumpríveis, estoque dividido pelo lote arredondado para baixo, como coluna ou junto do
   Stock, porque estoque 965 com lote 1 e estoque 2 com lote 200 contam histórias opostas e
   hoje a tabela mostra só o estoque bruto.
6. Filtro de estoque mínimo pela pilha, opcional e desligado por padrão, mandando o mínimo
   na query. Serve para quem quer vender a pilha inteira de uma vez e quer ver só quem tem
   estoque para isso. Os dois projetos têm, com o mesmo padrão desligado.
7. Total matched honesto. Ou soma das buscas que realmente saíram, ou total por denominação
   nos chips, deixando claro que é total da página e do mercado naquela denominação. Hoje o
   número é só da primeira busca e pode subestimar o mercado de item caro, que negocia em
   Divine.
8. Denominação de fallback seguindo o mercado, não só magnitude. Quando o poe.ninja manda
   porque não houve cluster, olhar a denominação mais comum das ofertas cumpríveis dentro da
   banda e exibir nela, em vez de sempre Exalted abaixo de 1 Divine. E unificar a regra de
   magnitude da rota currency com a regra geral de exibição, para não existirem dois limiares
   diferentes, 1 Divine num lugar e 2 Divine no outro.
9. Rebasear poe.ninja quando a liga é cotada em outra moeda principal. Hoje lemos o preço de
   referência como Divine por unidade sempre. Em começo de liga, quando o poe.ninja cota em
   Exalted, isso erra a referência, a banda de sanidade e o volume ao mesmo tempo. O Guia
   resolve isso convertendo tudo para Divine na entrada e preferindo não mostrar preço quando
   a taxa não é conhecida. Vale adotar o comportamento, com palavras e código nossos.
10. Confirmar a semântica do volume antes de confiar no rótulo por hora para moeda principal.
    Comparar o nosso número com o que a página do poe.ninja mostra para Divine, Chaos,
    Preserved Jawbone e Mirror no mesmo momento, e usar também a moeda de maior volume que o
    campo já traz. Se o campo for volume do par ou janela diferente de uma hora, o rótulo
    muda ou o cálculo muda, mas não fica um número enorme sem explicação.
11. Cache curto de exchange, avaliado com cuidado. EE2 e Guia usam 5 minutos. Para nós, que
    vendemos leitura viva, 5 minutos é muito. Um cache de 30 a 60 segundos para a mesma
    currency na mesma liga cortaria o gasto de quem aperta Ctrl mais D repetido no mesmo item,
    que é um padrão real de uso e de 429. É decisão sua, porque troca frescor por fôlego.
12. Preço de venda da pilha separado do preço de compra, como leitura opcional. O teste de
    Exalted Orb mostrou os dois lados bem diferentes. Hoje mostramos quanto a pilha vale pelo
    preço principal. Uma linha discreta com o melhor lote cumprível para vender a pilha
    inteira, quando existir, responderia a pergunta que o jogador realmente faz com currency
    na mão. Isso é funcionalidade nova, não correção, e entra só se você quiser.

## Funcionalidades extras encontradas, para avaliar depois

Além de currency, o que os dois projetos têm e pode valer uma avaliação separada, sem
compromisso de fazer:

- EE2: valor de pilha como leitura própria, itens relacionados, tendência de preço com
  sparkline, previsão de preço, resolvedor de item não identificado, busca em stash, busca
  de item por nome, mapa e nivelamento, bloco de notas, cronômetro e alarmes. Para o Vaal
  Value, os candidatos naturais são itens relacionados e tendência, porque já temos parte da
  base com poe.ninja.
- Guia: uma área de economia inteira, com conversor de moeda, tabela de cotações, histórico,
  detalhe por item com gráfico, leitura de flip entre pares, leitura de aposta em currency,
  patrimônio, preços da stash, busca ao vivo, upgrader de item, craft com preço, anoints,
  runas, gems, loot filter, passive tree e guias. Para nós, os candidatos naturais são
  conversor rápido de moeda, cotações principais sempre visíveis e patrimônio simples, sempre
  lembrando que a licença dele é restritiva e só o comportamento pode inspirar, nunca código,
  tabela ou texto.
- Os dois: vendedor opcional na tabela, status online e AFK na linha, link para abrir a mesma
  busca no site oficial, e filtro online, qualquer um ou liga. Nós já temos parte disso fora
  da página currency. Na página currency, status e vendedor não aparecem hoje.

## Riscos e limites desta avaliação

- O teste ao vivo é uma foto de um momento, com uma busca por item no formato de página
  única. Ele não prova como as nossas duas buscas se comportam juntas em cada item, porque
  repetir no nosso formato dobraria o gasto e o teste já bateu em 429 no quarto item.
- Preserved Jawbone ficou sem leitura exchange ao vivo por causa do 429. Qualquer afirmação
  sobre o cluster dele hoje seria invenção, e por isso não há nenhuma aqui.
- As respostas grandes falharam na primeira tentativa de leitura local, então Divine, Chaos e
  Exalted foram relidos com outra ferramenta, espaçados. Mirror veio da primeira tentativa.
  Os horários entre leituras diferem em minutos, e preço de exchange anda rápido.
- A semântica exata do campo de volume do poe.ninja não foi confirmada nesta avaliação. O
  número dividido pelo preço é o nosso cálculo atual, descrito como tal, não como fato
  confirmado da fonte.
