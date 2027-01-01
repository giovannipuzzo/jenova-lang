# Journal des versions

Jénova est un prototype : tant que le numéro commence par 0, un changement peut bloquer d'anciens programmes.

- **Le numéro du milieu** monte pour une nouveauté, ou pour un changement qui bloque d'anciens programmes.
- **Le dernier numéro** monte pour une correction ou un gain de vitesse : rien à changer dans les programmes.
- Le README, les graphiques et les couleurs ne changent pas le numéro.

`jenova --version` donne le numéro du compilateur. Les versions d'avant 0.12.0 ont été numérotées après coup, à partir de l'historique du dépôt.

## 0.12.0 (1er janvier 2027)

- **Bloque d'anciens programmes.** Une fonction qui affiche du texte, elle-même ou par un appel, l'annonce avec `write`, seul avant `func`. Une annonce en trop est refusée aussi.
  À faire : ajouter `write` avant `func` là où le message le demande. `main` n'annonce rien.
- `jenova --version` donne le numéro de version.

## 0.11.0 (1er janvier 2027)

- `jenova --impact` donne aussi les programmes à lancer avant et après un changement, et les autres fichiers qui citent le nom.

## 0.10.0 (1er janvier 2027)

- `jenova --impact nom` dit quels fichiers ouvrir pour changer une fonction ou un type.

## 0.9.0 (1er janvier 2027)

- **Bloque d'anciens programmes.** Les preuves s'écrivent avant ce qu'elles décrivent.
  À faire : placer `require`, `ensure` et `down` avant `func`, `keep` et `down` avant `while`.

## 0.8.0 (1er janvier 2027)

- **Bloque d'anciens programmes.** `biblio.opArithmétiques` s'appelle `biblio.Arithmétiques`.
  À faire : changer la ligne `using`.

## 0.7.0 (1er janvier 2027)

- **Bloque d'anciens programmes.** Les deux tris sont réunis dans `biblio.sorting`.
  À faire : écrire `using biblio.sorting`, puis `notimesorted` à la place de `trie_sans_saut` et `timsorted` à la place de `trie`.

## 0.6.0 (30 décembre 2026)

- Bibliothèque `biblio.opArithmétiques` : Fibonacci exact, son reste, ou tous ses chiffres.

## 0.5.2 (30 décembre 2026)

- Un `if` qui change jusqu'à quatre variables se traduit sans saut.

## 0.5.1 (30 décembre 2026)

- Appels de fonctions plus rapides : les quatre premiers arguments passent par les registres.

## 0.5.0 (30 décembre 2026)

- **Bloque d'anciens programmes.** Last Galerian Program devient Jénova.
  À faire : lancer `jenova` au lieu de `lgp`, et renommer les fichiers `.last` en `.jnv`.

## 0.4.0 (30 décembre 2026)

- **Bloque d'anciens programmes.** `biblio.timsort` s'appelle `biblio.timsorted`, et `biblio.sans_saut_sort` s'appelle `biblio.notimesorted`.
  À faire : changer la ligne `using`.

## 0.3.0 (30 décembre 2026)

- Bibliothèque `biblio.sans_saut_sort` : un quicksort sans saut, au résultat prouvé trié.
- Un `if` qui ne change qu'une variable se traduit sans saut.

## 0.2.0 (30 décembre 2026)

- Mot clé `using`, pour se servir d'une bibliothèque, prouvée comme le reste.
- Bibliothèque `biblio.timsort` : un tri fusion inspiré de Timsort.

## 0.1.0 (28 décembre 2026)

- Première version publiée, sous le nom Last Galerian Program : chaque programme est prouvé avant de tourner, avec la gestion mémoire de Rust et du code machine x86-64.
