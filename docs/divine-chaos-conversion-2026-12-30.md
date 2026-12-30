# Conversão Divine, Exalted e Chaos, Steel Panorama 2026-12-30

Foto do Leonardo: header 1 Divine igual a 368 Exalted, listings de
6 Divine lendo 154 Chaos, listing de 85 Chaos lendo 3.31 Divine,
Suggested 5.5, Quick 5, Fair 6.

## Conta certa

Triângulo vivo poe.ninja Conquerors of Wraeclast conferido em
2026-12-30: 1 Divine perto de 357.6 a 370 Exalted e 13.38 a 13.91
Chaos, logo 1 Chaos perto de 26.65 a 26.73 Exalted.

Com 13.38 Chaos por Divine:

- 6 Divine igual a 80.3 Chaos, perto de 82 na taxa da hora da foto.
- 85 Chaos igual a 6.35 Divine, perto de 6.2 na taxa da hora da foto.
- 91 Chaos igual a 6.80 Divine, 92 Chaos igual a 6.88, 94 Chaos
  igual a 7.03.
- Ordenação da foto estava certa: linhas de 6 Divine antes das de
  85 Chaos, porque 85 Chaos vale mais que 6 Divine.
- Suggested 5.5 Divine abaixo do comparável mais barato de
  6 Divine, Quick 5 e Fair 6 coerentes.

A foto usava 25.7 Chaos por Divine na conversão: 6 vezes 25.7 igual
a 154.2 e 85 dividido por 25.7 igual a 3.31. Era taxa velha de
quando o Chaos valia cerca de metade.

## Causa

O estado compartilhado guardava só a perna Exalted. O header
atualizava para 368, mas a conversão dos listings e do quick view
lia a perna Chaos da cópia velha das settings, 25.7. A busca em si
precificava com o mapa fresco do poe.ninja, por isso ordenação e
Suggested estavam certos e só a conversão visual errava.

## Correção v0.4.183

- Par de taxas atômico: Exalted e Chaos sempre do mesmo snapshot,
  no estado, no progresso da busca, no resultado e nas settings.
- Mapa de taxas parcial nunca mistura perna fresca com perna velha,
  vale o par salvo inteiro.
- Refresh de fundo, Verisium, progresso e resultado escrevem o par
  junto, header sincroniza os dois.
- Taxa salva sem perna Chaos conta como velha e refresca.
- Sem taxa, nenhuma conversão é inventada.

Testes: suíte workspace verde, 357 core, 1 matriz, 48 app, total 406.
Fixture da foto em pricing e par atômico em trade e settings.

Prova pendente no Windows do Leonardo: atualizar para v0.4.183,
Ctrl+D na Steel Panorama ou outra waystone com listings em Divine e
Chaos, conferir 6 Divine perto de 80 Chaos e 85 Chaos perto de
6.3 Divine, header, conversão e quick view batendo.
