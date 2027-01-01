# Jénova

Un petit langage de programmation qui **prouve chaque programme avant de le lancer**, gère la mémoire comme Rust et produit directement du code machine. Ses fichiers finissent en `.jnv`.

> [!WARNING]
> **Jénova est un langage expérimental, un prototype.** Il sert à explorer une idée, pas à écrire de vrais logiciels. La syntaxe peut changer d'une version à l'autre (voir le [journal des versions](CHANGELOG.md)), il n'y a ni vraie bibliothèque standard ni nombres à virgule, et le compilateur lui-même n'est pas prouvé : il peut contenir des erreurs. Voir [les limites](#limites).

## L'idée

Une fonction annonce ce qu'elle exige (`require`) et ce qu'elle promet (`ensure`). Le compilateur vérifie les deux par le calcul, avant d'exécuter la moindre instruction. Les preuves s'écrivent toujours juste avant ce qu'elles décrivent : avant `func` pour une fonction, avant `while` pour une boucle.

```nim
require n^ > 0                         # ce que l'appelant doit garantir
ensure r^ == somme^ / n^               # ce que la fonction promet
func moyenne(somme: &int, n: &int, r: &mut int) { r^ = somme^ / n^ }

func main() {
  val notes = [12, 17, 15]
  val s = 0
  val i = 0
  keep 0 <= i and 0 <= s and s <= 20 * i
  keep all k in 0..notes.len: 0 <= notes[k] and notes[k] <= 20
  while i < notes.len {
    s = s + notes[i]
    i = i + 1
  }
  val r = 0
  moyenne(&s, &notes.len, &mut r)
  write "moyenne : ", r, "\n"
}
```

Ce programme écrit `moyenne : 14`. Si la liste `notes` est vide (`val notes = vec int`), il ne démarre pas :

```
ligne 16, colonne 3 : preuve impossible : require `n^ > 0` de `moyenne`
  |   moyenne(&s, &notes.len, &mut r)
  |   ^
```

## Ce que Jénova apporte par rapport à C, C++ et Rust

La différence tient surtout au **moment** où une erreur est découverte. « Refusé » veut dire que le programme ne démarre pas.

| Erreur dans le programme | C et C++ | Rust (sans `unsafe`) | Jénova |
|---|---|---|---|
| Indice hors d'un tableau | comportement indéfini | arrêt pendant l'exécution | **refusé** |
| Division par zéro | comportement indéfini, souvent un plantage | arrêt pendant l'exécution | **refusé** |
| Débordement d'un entier signé | comportement indéfini | arrêt en mode debug, valeur fausse en mode release | **refusé** |
| Boucle ou récursion sans fin | non détecté | non détecté | **refusé** |
| Fonction qui ne tient pas sa promesse | non détecté | non détecté | **refusé** (`ensure`) |
| Mémoire utilisée après sa libération | comportement indéfini | refusé | **refusé** |
| Deux threads qui écrivent au même endroit | comportement indéfini | refusé | **refusé** |
| Threads qui s'attendent pour toujours | possible | possible | **refusé** |
| `RefCell` empruntée deux fois | sans équivalent | arrêt pendant l'exécution | **refusé** |
| Cycle de pointeurs partagés, jamais libéré | possible (`shared_ptr`) | possible (`Rc`) | **refusé** |

La colonne C et C++ décrit le langage seul. Des outils séparés, comme Frama-C pour C ou Kani et Creusot pour Rust, permettent aussi de prouver des programmes. Dans Jénova, la preuve fait partie du langage et n'est jamais facultative.

**Face à C et C++**
- La mémoire est libérée toute seule, sans `free`, sans `delete` et sans ramasse-miettes.
- Il n'existe ni pointeur nul, ni variable non initialisée, ni `unsafe`.
- Tout argument passe par référence, et l'appel le montre : `&x` se lit, `&mut x` peut être modifié.

**Face à Rust**
- Les bornes, les divisions et les débordements sont prouvés à l'avance. Il ne reste donc aucun de ces contrôles pendant l'exécution.
- Il n'y a pas de durée de vie à écrire (`'a`) : une référence reçue ne peut pas sortir de l'appel.
- Les contrats font partie de la signature : on sait ce qu'une fonction exige sans lire son corps.

**Ce que C, C++ et Rust font mieux**
- À peu près tout le reste : bibliothèques, outils, documentation, processeurs pris en charge, années d'usage réel.
- Leurs compilateurs optimisent davantage (voir les mesures).
- Ils acceptent des programmes justes que Jénova refuse, faute de réussir à les prouver. Ici, il faut souvent aider le prouveur avec un `keep` ou un `require`.

## Performances

Mesures du 30 décembre 2026. Quatre mesures différentes, à ne pas mélanger :

- **Même quicksort, écrit à la main :** tous les langages suivent le même algorithme. On compare les langages.
- **Tri fourni :** chacun utilise le tri qu'il a déjà. On compare ce qu'on obtient dans la vraie vie.
- **Les deux tris de Jénova :** l'ordre de départ de la liste change. On voit lequel choisir.
- **Cinq autres programmes :** Jénova face à Rust, ailleurs que dans les tris.

### Même quicksort, écrit à la main

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/quicksort-sombre.svg">
  <img alt="Même quicksort, écrit à la main, 5 millions de nombres : C 248,9 ms, Rust 253,7 ms, Jénova 257,8 ms, Kova sans contrôles 266,6 ms, C++ 268,4 ms, Java 325,3 ms, Kova 352,1 ms, Python 5 054,2 ms" src="images/quicksort-clair.svg">
</picture>

Jénova est à 4 % de C et à 2 % de Rust. En plus, il a prouvé avant de lancer que le tri ne sort jamais du tableau, ne déborde pas et se termine. Pour ce quicksort, il ne prouve pas que le résultat est trié : cela, c'est contrôlé en comparant les résultats de tous les langages.

[Kova](https://github.com/kovalang-org/kova) apparaît deux fois. Dans son réglage normal, il vérifie les indices et les débordements pendant l'exécution, ce que Jénova n'a pas à faire puisqu'il les a prouvés avant. Une option de Kova retire ces contrôles : il n'est alors plus qu'à 3,4 % de Jénova, mais un indice faux devient un comportement indéfini, comme en C.

Java met 26 % de temps de plus que Jénova. Lui aussi vérifie les indices pendant l'exécution, et il compile le programme pendant qu'il tourne.

### Tri fourni

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/tri_fourni-sombre.svg">
  <img alt="Tri fourni, 5 millions de nombres : Rust sort_unstable 55,6 ms, Jénova notimesorted 89,3 ms, Kova sort 141,1 ms, Java Arrays.sort 289,9 ms, C++ std::sort 294,6 ms, Jénova timsorted 314,8 ms, C qsort 436,2 ms, Python list.sort 1 083,4 ms" src="images/tri_fourni-clair.svg">
</picture>

Jénova a deux tris, écrits en Jénova dans [une de ses bibliothèques](#les-deux-tris-de-jénova). Sur des nombres au hasard, `notimesorted` est 1,6 fois plus rapide que le tri de Kova et 3,2 fois plus que celui de Java, mais celui de Rust le bat de 1,6 fois. `timsorted` arrive juste derrière C++.

Le graphique ne compte pas la preuve de la bibliothèque, refaite à chaque lancement : environ 0,2 s sur tous les cœurs, 0,37 s sur un seul. En comptant 0,2 s, `notimesorted` serait au niveau de Java et de C++, et `timsorted` passerait derrière C.

### Les deux tris de Jénova

La vitesse d'un tri dépend beaucoup de l'ordre de départ, et ces deux-là se complètent. Ils sont dans le même fichier, [`biblio/sorting.jnv`](biblio/sorting.jnv).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/formes-sombre.svg">
  <img alt="Les deux tris de Jénova. Dans l'ordre : Jénova notimesorted, Jénova timsorted, Rust sort_unstable, Rust sort. au hasard : 90,9, 314,6, 54,3, 91,6 ms ; presque triée : 76,5, 46,9, 54,0, 117,3 ms ; 10 listes triées bout à bout : 55,5, 18,1, 52,1, 39,9 ms ; déjà triée : 69,1, 2,3, 1,7, 2,0 ms ; triée à l'envers : 70,5, 4,0, 3,1, 3,4 ms" src="images/formes-clair.svg">
</picture>

- **`notimesorted`** est un quicksort pour les listes en désordre. Il déplace chaque nombre sans se demander s'il le faut : le processeur n'a rien à deviner, donc jamais à recommencer.
- **`timsorted`** est un tri fusion inspiré de [timsort](https://fr.wikipedia.org/wiki/Timsort). Il repère les parties déjà triées et les fusionne. C'est le plus rapide des quatre sur une liste presque triée ou faite de plusieurs listes triées, et le plus lent au hasard.

« Presque triée » veut dire ici qu'un nombre sur mille n'est pas à sa place. Ces temps sont ceux de l'exécution seule.

### Cinq autres programmes

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/programmes-sombre.svg">
  <img alt="Cinq autres programmes, Jénova puis Rust. Boucle de calcul : 235,2, 253,2 ms ; Nombres premiers : 455,1, 456,2 ms ; Produit de matrices : 292,3, 299,8 ms ; push et pop : 61,5, 64,7 ms ; Fibonacci récursif : 98,0, 124,7 ms" src="images/programmes-clair.svg">
</picture>

Jénova est plus rapide que Rust de 21 % pour Fibonacci, de 7 % sur la boucle de calcul et de 5 % pour `push` et `pop`. Sur les nombres premiers et les matrices, les deux sont à égalité, à 3 % près. Son temps comprend les preuves et la production du code machine. Fibonacci rend son résultat par un `&mut` dans les deux langages ; le renvoyer avec `->`, comme on le fait d'habitude en Rust, ne va pas plus vite.

### Conditions

- **Machine :** Intel Core i9-14900KF, Windows 11. Tout tourne sur un seul cœur, sauf Java.
- **Compilateurs :** MSVC 14.51 (`/O2`) pour C et C++, rustc 1.100.1 (`opt-level=3`), Kova 0.3.1 (`--release`), Java 21.0.8 (OpenJDK de Microsoft, réglages d'origine), Python 3.15.2. GCC, Clang et les Java plus récents n'ont pas été essayés et pourraient donner d'autres temps.
- **Méthode :** médiane de 11 passages (3 pour Python, 9 pour les deux tris de Jénova), mêmes données et même résultat exigé partout. Le temps des deux tris de Jénova est celui de l'exécution, affiché par `jenova`.
- **Java :** il compile à côté du programme pendant que le tri tourne, d'où ses autres cœurs. Limité à un seul, il mettrait 341 ms au lieu de 325 pour le quicksort et 328 ms au lieu de 290 pour `Arrays.sort`. Quand le même programme trie plusieurs listes de suite, `Arrays.sort` descend vers 255 ms.
- **Écriture en Kova :** cinq variantes du même quicksort ont été essayées. Elles vont de 323 à 351 ms avec tous les contrôles, et de 266 à 307 ms sans. Le graphique montre la traduction la plus directe.
- **Portée :** un seul ordinateur et des nombres au hasard. Seul le graphique des deux tris de Jénova essaie d'autres ordres de départ.

Pour refaire les mesures sous Windows, avec Python et Visual Studio installés (Kova et Java sont mesurés s'ils sont présents) :

```powershell
python course\mesure.py
python course\autres\autres.py
python course\formes.py
```

Les relevés sont dans [`course/resultats.csv`](course/resultats.csv) et [`course/formes.csv`](course/formes.csv), et [`course/graphiques.py`](course/graphiques.py) en tire les graphiques.

## Essayer

Il suffit de Rust, dans une version récente (testé avec la 1.100.1). Jénova n'a aucune dépendance.

```powershell
git clone https://github.com/giovannipuzzo/jenova-lang
cd jenova-lang
rustc --edition 2024 -O jenova.rs -o jenova.exe
.\jenova.exe demo.jnv
```

| Commande | Effet |
|---|---|
| `jenova fichier.jnv` | prouve, compile en mémoire et lance |
| `jenova fichier.jnv --verifier` | prouve seulement |
| `jenova fichier.jnv --temoin` | lance dans l'interpréteur qui recontrôle tout, lentement |
| `jenova --impact nom [nom…]` | dit quels fichiers ouvrir pour changer ces fonctions ou ces types |
| `jenova --version` | donne le numéro de version |

[`demo.jnv`](demo.jnv) montre presque tout le langage en 110 lignes, et [`using.jnv`](using.jnv) l'emploi d'une bibliothèque.

**Couleurs dans VS Code :**

```powershell
code --install-extension .\jenova.vsix
```

Sur GitHub, qui ne connaît pas Jénova, les fichiers `.jnv` empruntent les couleurs du langage Nim : c'est proche, mais seule l'extension VS Code colore tout le langage (`ret`, par exemple).

## Faire travailler une IA sur un grand projet

`--impact` dit quels fichiers ouvrir pour un changement, ou pour plusieurs à la fois. L'IA n'a donc pas à lire tout le projet. Par exemple, pour changer `timsorted` et `bilan` dans ce dépôt (chaque `[…]` remplace des lignes du même genre) :

```text
> .\jenova.exe --impact timsorted bilan

timsorted, dans biblio/sorting.jnv, lignes 107 à 156
  appelée par :
    main, dans course/fusion.jnv, lignes 4 à 24 : ligne 15
    bilan, dans using.jnv, lignes 9 à 17 : ligne 12
  appelle :
    […]
  cité aussi dans :
    […]
    biblio.rs, lignes 108, 111, 129, 157, 167 et 4 autres
    […]

bilan, dans using.jnv, lignes 9 à 17
  appelée par :
    main, dans using.jnv, lignes 4 à 7 : ligne 6
  appelle :
    timsorted, dans biblio/sorting.jnv
      ensure v.len == old v.len
      ensure all k in 1..v.len: v[k - 1] <= v[k]
      func timsorted(v: &mut vec int)
  cité aussi dans :
    […]

À ouvrir : biblio/sorting.jnv, using.jnv
Si le nom, les arguments ou le contrat changent, aussi : course/fusion.jnv
3 fichiers .jnv sur 12 ; les autres n'ont pas à être lus.
À lancer avant et après, pour comparer le résultat : course/fusion.jnv, using.jnv
```

- **Où chercher :** la commande regarde le dossier où l'on est et ses sous-dossiers.
- **Quoi lire :** la réponse donne les lignes de chaque fonction, et le contrat de celles qu'elle appelle. Il est donc inutile d'ouvrir leurs fichiers.
- **Ce que le contrat ne dit pas :** si seul le corps d'une fonction change, les preuves des autres restent valables, mais le contrat ne dit pas tout : il annonce qu'un texte est affiché, pas lequel. La dernière ligne donne les programmes qui finissent par appeler la fonction : les lancer avant et après, puis comparer, montre la différence.
- **Autres fichiers :** « cité aussi dans » donne les lignes du README, des scripts ou des tests où le nom apparaît.
- **Nom inconnu :** avec un mot de la demande, comme `jenova --impact pivot`, la réponse dit quelles fonctions en parlent.
- **Même nom dans plusieurs fichiers :** `sorting.timsorted` désigne celle de `sorting.jnv`.
- **Projet en chantier :** la commande marche aussi quand des fichiers ne se compilent plus.

Sur un projet fabriqué de 5 050 fichiers `.jnv` et 1 000 autres, la réponse arrive en un tiers de seconde environ.

Pour qu'une IA le fasse à chaque demande, la règle est écrite dans [`AGENTS.md`](AGENTS.md), que lit Codex, et reprise par [`CLAUDE.md`](CLAUDE.md), que lit Claude Code. Dans un autre projet Jénova, copier ces deux fichiers, sans la partie « Dans ce dépôt ».

**Limites :** comparer des résultats ne montre que les cas que les programmes essaient vraiment. Hors des fichiers `.jnv`, la commande cherche le mot, sans savoir s'il désigne bien la fonction. Elle n'y lit ni les images, ni les dossiers cachés, `node_modules`, `target` et `__pycache__`, et signale sans les lire les textes de plus de 4 Mo.

## Le langage en bref

| Pour… | On écrit |
|---|---|
| déclarer une variable | `val x = 5` |
| lire ou écrire à travers une référence | `r^` |
| exiger, promettre | `require`, `ensure`, avant `func` |
| aider à prouver une boucle | `keep` (reste vrai à chaque tour), `down` (baisse à chaque tour), avant `while` |
| prouver qu'une fonction qui s'appelle elle-même finit | `down` (baisse à chaque appel), avant `func` |
| annoncer qu'une fonction affiche du texte | `write`, seul, avant `func` |
| parler de tout un tableau | `all k in 0..v.len: v[k] >= 0` |
| parler de la valeur à l'entrée | `old v.len` |
| sortir d'une fonction | `ret`, sans valeur : le résultat passe par un `&mut` |
| modifier un tableau ou un texte | `push`, `pop`, `swap`, `append` |
| se servir d'une bibliothèque | `using biblio.sorting`, en tête du fichier |
| lancer des threads et les attendre | `par { f(&a) g(&b) }` |
| ouvrir une donnée partagée | `lock x = m { … }` |

| Types | |
|---|---|
| Valeurs | `int` (64 bits signé), `bool`, `text` |
| Sur le tas, un seul propriétaire | `vec T`, `box T`, `text` |
| Partagés | `rc T`, `arc T` entre threads |
| Modifiables à travers un partage | `cell T`, `refcell T`, `mutex T` |
| Références | `&T`, `&mut T` |
| À soi | `type Paire[A, B] { a: A, b: B }` |

La grammaire complète est en tête de [`jenova.rs`](jenova.rs).

### Une fonction dit si elle affiche du texte

Le contrat d'une fonction l'annonce avec `write`, avant `func`. Sans lui, la fonction n'affiche rien, ni elle, ni celles qu'elle appelle :

```nim
require 0 <= n^ and n^ <= reste^
ensure reste^ == old reste^ - n^
func retire(reste: &mut int, n: &int) { reste^ = reste^ - n^ }

require 0 <= n^ and n^ <= reste^
write                                  # cette fonction affiche du texte
func vend(reste: &mut int, n: &int) {
  retire(reste, n)
  write "vendu : ", n^, "\n"
}

func main() {
  val stock = 500
  vend(&mut stock, &30)
}
```

Un affichage oublié dans `retire` après un essai est donc refusé, avant de lancer le programme :

```text
ligne 3, colonne 62 : `retire` affiche du texte sans l'annoncer : écrire `write` avant `func`
  | func retire(reste: &mut int, n: &int) { reste^ = reste^ - n^ write "essai" }
  |                                                              ^
```

Une annonce fausse est refusée aussi : on peut toujours croire le contrat. Seul `main` n'a rien à annoncer. Le contrat dit qu'un texte est affiché, mais pas lequel.

## Les bibliothèques

Une bibliothèque est un simple fichier `.jnv`. `using` donne accès à ses fonctions et à ses types :

```nim
using biblio.sorting

func main() {
  val notes = [15, 9, 12]
  bilan(&mut notes)
}

require v.len == 3
write
func bilan(v: &mut vec int) {
  timsorted(v)
  if v[0] > 0 { write 1000 / v[2], "\n" }
}
```

La division est acceptée parce que `timsorted` promet une liste triée : si la première note dépasse 0, la dernière aussi, quelle que soit la liste reçue. Sans l'appel à `timsorted`, le programme est refusé.

- **Où Jénova cherche :** `using biblio.sorting` désigne `biblio/sorting.jnv`, d'abord à côté du fichier qui l'utilise, puis à côté de `jenova.exe`.
- **Aucune confiance aveugle :** la bibliothèque est prouvée à chaque lancement, comme le reste du programme.
- **Des noms séparés :** deux fichiers peuvent avoir chacun leur fonction `f`. Un programme voit les noms des bibliothèques qu'il cite lui-même, pas ceux des bibliothèques qu'elles citent. Si deux d'entre elles offrent le même nom, l'appel est refusé.

### Trier : `biblio.sorting`

Elle contient deux tris, chacun pour un `vec int` :

| | `notimesorted(&mut v)` | `timsorted(&mut v)` |
|---|---|---|
| À choisir pour | une liste en désordre | une liste déjà en partie triée |
| Mémoire de travail | aucune | la moitié de la liste, plus une petite pile ; rien jusqu'à 20 éléments, ni si la liste est déjà triée, ou triée à l'envers sans doublon |
| Pire cas | une liste faite exprès peut le rendre très lent | toujours rapide |

- **Prouvé pour les deux :** le résultat est trié et de même longueur, aucun indice ne sort de la liste, rien ne déborde, le tri se termine.
- **Testé, pas prouvé :** les nombres sont bien les mêmes qu'au départ. Jénova n'a pas de mot pour le dire.

### Calculer : `biblio.Arithmétiques`

Elle ne contient pour l'instant que la suite de Fibonacci ; d'autres calculs pourront la rejoindre.

```nim
using biblio.Arithmétiques

func main() {
  val r = 0
  fibonacci(&50, &mut r)
  write r, "\n"
  fibonacci_reste(&1000000000000, &1000000007, &mut r)
  write r, "\n"
  val v = vec int
  fibonacci_grand(&300, &mut v)
  ecrit_grand(&v)
}
```

| Fonction | Ce qu'elle calcule | Méthode |
|---|---|---|
| `fibonacci(&n, &mut r)` | F(n) exact, pour n de 0 à 92 : au-delà, un `int` est trop petit | boucle simple |
| `fibonacci_reste(&n, &d, &mut r)` | le reste de F(n) divisé par d, aussi grand que soit n | la plus rapide des trois : boucle simple, Fast Doubling ou formule de Binet |
| `fibonacci_grand(&n, &mut v)` | F(n) avec tous ses chiffres, dans un `vec int` | Fast Doubling |
| `ecrit_grand(&v)` | écrit ce grand nombre | |

- **Vitesse :** F(100 000) et ses 20 899 chiffres prennent 3,9 ms. Le reste de F(n) par 1 000 000 007, pour n = un million de milliards, prend 0,6 µs. La preuve de la bibliothèque, refaite à chaque lancement, ajoute environ 8 ms.
- **Binet n'est pas pour tous les diviseurs :** la formule sert pour 1 000 000 009 seulement, où elle est exacte. Pour 1 000 000 007, par exemple, elle est impossible.
- **Prouvé :** rien ne déborde, aucun indice ne sort d'une liste, et le calcul se termine.
- **Testé, pas prouvé :** le résultat est bien Fibonacci. Les tests le comparent à d'autres façons de calculer.

Dans les deux bibliothèques, un commentaire en tête de chaque fonction importante explique la technique employée.

## Comment ça marche

1. **Contrats :** tous les `require` et `ensure` sont vérifiés, sans lire le corps des fonctions. Un contrat impossible à respecter arrête tout ici.
2. **Lecture** des corps, avec un analyseur lexical SIMD.
3. **Preuves :** possession, emprunts, bornes, débordements, fin des boucles. Chaque fonction se prouve seule, donc sur tous les cœurs à la fois.
4. **Code machine** x86-64, écrit en mémoire. Un `if` qui ne fait que donner une valeur simple à des variables, jusqu'à quatre et `else` compris, s'y traduit sans saut : le processeur n'a rien à deviner. Le tri `notimesorted`, dans [`biblio/sorting.jnv`](biblio/sorting.jnv), en tire sa vitesse. Les quatre premiers arguments d'un appel voyagent dans les registres du processeur, et un `&mut int` en revient de même quand la fonction ne fait que le lire et le modifier : un `&mut` est seul à voir sa valeur, donc l'aller-retour par la mémoire ne sert à rien. Fibonacci en va deux fois plus vite.
5. **Exécution**, seulement si tout est prouvé.

| Fichier | Rôle |
|---|---|
| [`jenova.rs`](jenova.rs) | grammaire et enchaînement des étapes |
| [`lecture.rs`](lecture.rs) | analyse lexicale, syntaxe, types |
| [`preuves.rs`](preuves.rs) | le prouveur |
| [`verif.rs`](verif.rs) | possession, emprunts, contrats, terminaison |
| [`machine.rs`](machine.rs) | code machine x86-64 |
| [`temoin.rs`](temoin.rs) | interpréteur de contrôle |
| [`impact.rs`](impact.rs) | la commande `--impact`, et ses tests |
| [`biblio/sorting.jnv`](biblio/sorting.jnv) | les deux tris, en Jénova |
| [`biblio/Arithmétiques.jnv`](biblio/Arithm%C3%A9tiques.jnv) | Fibonacci, en Jénova |
| [`tests.rs`](tests.rs), [`limites.rs`](limites.rs), [`hasard.rs`](hasard.rs), [`biblio.rs`](biblio.rs) | tests |
| [`CHANGELOG.md`](CHANGELOG.md) | ce que chaque version change, et comment mettre à jour un programme |

Le compilateur fait environ 3 800 lignes de Rust, sans compter les tests.

## Tests

```powershell
rustc --edition 2024 -O --test jenova.rs -o tests.exe
.\tests.exe
```

Il y a 100 tests. Certains fabriquent des programmes au hasard et essaient toutes les courtes suites d'instructions possibles. Chaque programme accepté tourne deux fois, en code machine et dans l'interpréteur de contrôle, et les deux résultats doivent être identiques. D'autres soumettent au prouveur des énoncés au hasard et cherchent un contre-exemple à chaque « prouvé », ou glissent 79 erreurs dans les deux bibliothèques et vérifient que chacune est refusée.

## Limites

- **Prouveur incomplet :** il refuse parfois un programme juste. Le contenu des `cell`, `refcell` et `mutex` n'est pas suivi.
- **Compilateur non prouvé :** les tests ont déjà révélé des failles de sécurité mémoire et une fuite, corrigées depuis. D'autres peuvent rester.
- **Pas de fichier `.exe` :** le code machine est refait en mémoire à chaque lancement.
- **Testé sous Windows x86-64 seulement :** du code existe pour Linux x86-64, mais il n'a jamais été essayé. Sur un autre processeur, c'est l'interpréteur, bien plus lent, qui prend le relais.
- **Deux bibliothèques fournies seulement :** les tris et Fibonacci. Il n'y a ni nombres à virgule, ni fichiers, ni saisie au clavier, ni réseau. `using` ne charge que du Jénova, pas une bibliothèque écrite en C ou en Rust.
- **Un seul `lock` à la fois**, pour rendre les blocages impossibles.
- **Pile ou mémoire épuisée :** le programme s'arrête en cours de route, avec un message.
- **Messages d'erreur** en français uniquement.

## Le nom

C'est un hommage à Jénova, du jeu *Final Fantasy VII*. Le nom vient aussi de « Giova », comme on appelle souvent Giovanni en Sicile : c'est le prénom derrière ce langage.

Ce projet personnel n'a aucun lien avec les auteurs ni les éditeurs du jeu, ni avec [Projekt J.E.N.O.V.A](https://github.com/Jenova-Framework/J.E.N.O.V.A), un outil pour écrire du C++ dans le moteur de jeu Godot.

Jusqu'au 30 décembre 2026, le langage s'appelait Last Galerian Program (LGP) et ses fichiers finissaient en `.last`.
