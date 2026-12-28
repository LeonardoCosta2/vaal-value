# Consulta lenta em 2026-12-28

Log do PC de Leonardo, America/Sao_Paulo. Tempos em ms, mediana, p90 e máximo.

| Versão | Buscas | Search POST | Fetch páginas | Price ready |
|---|---:|---:|---:|---:|
| antes da 0.4.163 | 24 | 1045, 1485, 1625 | 554, 1038, 1227 | 1482, 2308, 2721 |
| 0.4.163 | 8 | 1590, 1868, 1868 | 1130, 1425, 1425 | 2643, 3294, 3294 |
| 0.4.164 | 23 | 1490, 1931, 2581 | 1052, 1423, 2011 | 2419, 3316, 4593 |
| 0.4.165 | 9 | 1235, 2559, 2559 | 1022, 1839, 1839 | 2200, 4400, 4400 |
| 0.4.166 | 9 | 1967, 2183, 2183 | 1340, 1851, 1851 | 3309, 4035, 4035 |
| 0.4.168 | 2 | 2718, 2871, 2871 | 2212, 2278, 2278 | 4930, 5149, 5149 |

Não houve busca registrada na 0.4.167 antes da atualização para a 0.4.168.

## Causa provada

Fila local zero em todas as buscas recentes. Prepare zero. Rates wait zero. Search mais fetch explicam praticamente todo o price ready. As duas buscas da 0.4.168 foram 2565 mais 2146 igual 4711 e 2871 mais 2278 igual 5149. Headers sem restrição ativa, conta 1 de 3 em 5 segundos e fetch 2 de 6 em 4 segundos nas respostas recentes. Rota Cloudflare GIG.

A mesma consulta de Ritual Tablet piorou ao longo do dia, de cerca de 1015 ms de search e 564 ms de fetch para 2871 e 2278. Isso prova degradação da resposta GGG, rota ou carga naquele período, não fila, rates, clipboard ou espera de 800 ms do link de chat. A espera do link só entra se a primeira cópia falhar, e não apareceu nessas buscas.

## Contribuição nossa corrigida na 0.4.169

1. Parse repetido removido. Páginas extras decidiam pela contagem de vendedores reconstruindo mods, tiers, origens e ranges de todos os anúncios, depois o parse final repetia. Agora contagem leve por vendedor, moeda e valor, parse completo uma vez.
2. Log quente compacto. Saiu auditoria por anúncio, query JSON inteira, headers e corpo em sucesso e lista completa de inputs da estimativa. Log tinha flush por linha e mutex global. Sucesso mantém label, HTTP, versão, bytes, fila, network e rate state. Erro mantém headers e corpo curto.
3. Prioridade da busca viva. Arte, trend, skill, runas, líquidos de anointment e refresh de rates do header esperam a busca automática terminar. Overlay manual esperando filtros continua pre-carregando arte.
4. Ícones depois do preço caem de quatro para dois downloads simultâneos. No log, 22 jobs da busca anterior ainda rodavam quando a próxima começou, 17 rodaram e 5 cancelaram.

Sem cache de preço, sem busca especulativa, sem resultado provisório, sem mudar query, amostra de 20, páginas extras até 100 ou gate de 429 real.

## Limite honesto

Se a GGG continuar respondendo search em 2,6 a 2,9 segundos e fetch em 2,1 a 2,3 segundos, o total continua perto de 5 segundos. A correção tira trabalho e tráfego nosso do caminho, não promete tempo da GGG. Prova final é repetir no Windows e comparar search, fetch, fila e rates no log novo.
