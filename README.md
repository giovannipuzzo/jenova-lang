# Last Galerian Program (LGP)

Un petit langage de programmation qui **prouve chaque programme avant de le lancer**, gère la mémoire comme Rust et produit directement du code machine. Ses fichiers finissent en `.last`.

> [!WARNING]
> **LGP est un langage expérimental, un prototype.** Il sert à explorer une idée, pas à écrire de vrais logiciels. La syntaxe peut changer sans prévenir, il n'y a ni bibliothèque standard ni nombres à virgule, et le compilateur lui-même n'est pas prouvé : il peut contenir des erreurs. Voir [les limites](#limites).

## L'idée

Une fonction annonce ce qu'elle exige (`require`) et ce qu'elle promet (`ensure`). Le compilateur vérifie les deux par le calcul, avant d'exécuter la moindre instruction.

```nim
func moyenne(somme: &int, n: &int, r: &mut int)
  require n^ > 0                       # ce que l'appelant doit garantir
  ensure r^ == somme^ / n^             # ce que la fonction promet
{ r^ = somme^ / n^ }

func main() {
  val notes = [12, 17, 15]
  val s = 0
  val i = 0
  while i < notes.len
    keep 0 <= i and 0 <= s and s <= 20 * i
    keep all k in 0..notes.len: 0 <= notes[k] and notes[k] <= 20
  {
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
ligne 18, colonne 3 : preuve impossible : require `n^ > 0` de `moyenne`
  |   moyenne(&s, &notes.len, &mut r)
  |   ^
```

## Ce que LGP apporte par rapport à C, C++ et Rust

La différence tient surtout au **moment** où une erreur est découverte. « Refusé » veut dire que le programme ne démarre pas.

| Erreur dans le programme | C et C++ | Rust (sans `unsafe`) | LGP |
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

La colonne C et C++ décrit le langage seul. Des outils séparés, comme Frama-C pour C ou Kani et Creusot pour Rust, permettent aussi de prouver des programmes. Dans LGP, la preuve fait partie du langage et n'est jamais facultative.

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
- Ils acceptent des programmes justes que LGP refuse, faute de réussir à les prouver. Ici, il faut souvent aider le prouveur avec un `keep` ou un `require`.

## Performances

Mesures du 28 décembre 2026. Dans tous les graphiques, plus la barre est courte, plus c'est rapide.

### Le même quicksort dans chaque langage

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/quicksort-sombre.svg">
  <img alt="Même quicksort écrit à la main, 5 millions de nombres : C 250,6 ms, LGP 257,8 ms, Rust 258,6 ms, Kova sans contrôles 272,0 ms, C++ 274,7 ms, Kova 353,4 ms" src="images/quicksort-clair.svg">
</picture>

LGP est à 3 % de C et à égalité avec Rust. En plus, il a prouvé avant de lancer que le tri ne sort jamais du tableau, ne déborde pas et se termine. Il ne prouve pas que le résultat est trié : cela, c'est contrôlé en comparant les résultats de tous les langages.

[Kova](https://github.com/kovalang-org/kova) apparaît deux fois. Dans son réglage normal, il vérifie les indices et les débordements pendant l'exécution, ce que LGP n'a pas à faire puisqu'il les a prouvés avant. Une option de Kova retire ces contrôles : il n'est alors plus qu'à 5,5 % de LGP, mais un indice faux devient un comportement indéfini, comme en C.

### Cinq autres programmes

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/programmes-sombre.svg">
  <img alt="LGP puis Rust : boucle de calcul 240,3 et 250,7 ms ; nombres premiers 481,0 et 457,9 ms ; produit de matrices 336,4 et 299,9 ms ; push et pop 74,6 et 64,3 ms ; Fibonacci récursif 188,3 et 125,8 ms" src="images/programmes-clair.svg">
</picture>

LGP gagne sur un programme et perd sur quatre, de 5 % pour les nombres premiers à 50 % pour Fibonacci. Son temps comprend les preuves et la production du code machine.

### Le tri fourni avec chaque langage

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/tri_fourni-sombre.svg">
  <img alt="Tri fourni, 5 millions de nombres : Rust 54,4 ms, Kova 142,8 ms, LGP avec un quicksort à la main 257,8 ms, C++ 294,4 ms, C 441,5 ms, Python 1 143,2 ms" src="images/tri_fourni-clair.svg">
</picture>

Dans la vraie vie, on utilise le tri fourni. Celui de Rust est 4,7 fois plus rapide que le quicksort écrit en LGP, et celui de Kova 1,8 fois, car ils emploient un autre algorithme. LGP n'a pas de tri fourni.

### Conditions

- **Machine :** Intel Core i9-14900KF, Windows 11, un seul cœur.
- **Compilateurs :** MSVC 14.51 (`/O2`) pour C et C++, rustc 1.100.1 (`opt-level=3`), Kova 0.3.1 (`--release`), Python 3.15.2. GCC et Clang n'ont pas été essayés et pourraient donner d'autres temps.
- **Méthode :** médiane de 11 passages (3 pour Python), mêmes données et même résultat exigé partout.
- **Écriture en Kova :** cinq variantes du même quicksort ont été essayées. Elles vont de 323 à 351 ms avec tous les contrôles, et de 266 à 307 ms sans. Le graphique montre la traduction la plus directe.
- **Portée :** un seul ordinateur et des nombres au hasard. Une liste déjà triée ou pleine de doublons pourrait changer l'ordre.

Pour refaire les mesures sous Windows, avec Python et Visual Studio installés (Kova est mesuré s'il est présent) :

```powershell
python course\mesure.py
python course\autres\autres.py
```

Les relevés sont dans [`course/resultats.csv`](course/resultats.csv), et [`course/graphiques.py`](course/graphiques.py) en tire les images.

## Essayer

Il suffit de Rust, dans une version récente (testé avec la 1.100.1). LGP n'a aucune dépendance.

```powershell
git clone https://github.com/giovannipuzzo/last-galerian-program
cd last-galerian-program
rustc --edition 2024 -O lgp.rs -o lgp.exe
.\lgp.exe demo.last
```

| Commande | Effet |
|---|---|
| `lgp fichier.last` | prouve, compile en mémoire et lance |
| `lgp fichier.last --verifier` | prouve seulement |
| `lgp fichier.last --temoin` | lance dans l'interpréteur qui recontrôle tout, lentement |

[`demo.last`](demo.last) montre presque tout le langage en 120 lignes.

**Couleurs dans VS Code :**

```powershell
code --install-extension .\last-galerian-program.vsix
```

Sur GitHub, qui ne connaît pas LGP, les fichiers `.last` empruntent les couleurs du langage Nim : c'est proche, mais seule l'extension VS Code colore tout le langage (`ret`, par exemple).

## Le langage en bref

| Pour… | On écrit |
|---|---|
| déclarer une variable | `val x = 5` |
| lire ou écrire à travers une référence | `r^` |
| exiger, promettre | `require`, `ensure` |
| aider à prouver une boucle | `keep` (reste vrai à chaque tour), `down` (baisse à chaque tour) |
| parler de tout un tableau | `all k in 0..v.len: v[k] >= 0` |
| parler de la valeur à l'entrée | `old v.len` |
| sortir d'une fonction | `ret`, sans valeur : le résultat passe par un `&mut` |
| modifier un tableau ou un texte | `push`, `pop`, `swap`, `append` |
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

La grammaire complète est en tête de [`lgp.rs`](lgp.rs).

## Comment ça marche

1. **Contrats :** tous les `require` et `ensure` sont vérifiés, sans lire le corps des fonctions. Un contrat impossible à respecter arrête tout ici.
2. **Lecture** des corps, avec un analyseur lexical SIMD.
3. **Preuves :** possession, emprunts, bornes, débordements, fin des boucles. Chaque fonction se prouve seule, donc sur tous les cœurs à la fois.
4. **Code machine** x86-64, écrit en mémoire.
5. **Exécution**, seulement si tout est prouvé.

| Fichier | Rôle |
|---|---|
| [`lgp.rs`](lgp.rs) | grammaire et enchaînement des étapes |
| [`lecture.rs`](lecture.rs) | analyse lexicale, syntaxe, types |
| [`preuves.rs`](preuves.rs) | le prouveur |
| [`verif.rs`](verif.rs) | possession, emprunts, contrats, terminaison |
| [`machine.rs`](machine.rs) | code machine x86-64 |
| [`temoin.rs`](temoin.rs) | interpréteur de contrôle |
| [`tests.rs`](tests.rs), [`limites.rs`](limites.rs), [`hasard.rs`](hasard.rs) | tests |

Le compilateur fait environ 3 200 lignes de Rust, sans compter les tests.

## Tests

```powershell
rustc --edition 2024 -O --test lgp.rs -o tests.exe
.\tests.exe
```

Il y a 49 tests. Certains fabriquent des programmes au hasard et essaient toutes les courtes suites d'instructions possibles. Chaque programme accepté tourne deux fois, en code machine et dans l'interpréteur de contrôle, et les deux résultats doivent être identiques.

## Limites

- **Prouveur incomplet :** il refuse parfois un programme juste. Le contenu des `cell`, `refcell` et `mutex` n'est pas suivi.
- **Compilateur non prouvé :** les tests ont déjà révélé des failles de sécurité mémoire et une fuite, corrigées depuis. D'autres peuvent rester.
- **Pas de fichier `.exe` :** le code machine est refait en mémoire à chaque lancement.
- **Testé sous Windows x86-64 seulement :** du code existe pour Linux x86-64, mais il n'a jamais été essayé. Sur un autre processeur, c'est l'interpréteur, bien plus lent, qui prend le relais.
- **Pas de bibliothèque :** ni nombres à virgule, ni fichiers, ni saisie au clavier, ni réseau, ni découpage en plusieurs fichiers.
- **Un seul `lock` à la fois**, pour rendre les blocages impossibles.
- **Pile ou mémoire épuisée :** le programme s'arrête en cours de route, avec un message.
- **Messages d'erreur** en français uniquement.

## Le nom

C'est un hommage à *Galerians*, un jeu sorti sur la première PlayStation. Ce projet personnel n'a aucun lien avec les auteurs ni les éditeurs du jeu.
