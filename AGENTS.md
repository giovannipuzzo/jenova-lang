# Règle pour l'IA : n'ouvrir que les bons fichiers

À chaque demande, d'un ou de plusieurs changements, dans un petit ou un grand projet :

1. **Faire la liste** des fonctions et des types à changer.
2. **Localiser**, avant d'ouvrir le moindre fichier `.jnv`. Une seule commande pour toute la liste, depuis le dossier du projet :

   ```
   jenova --impact nom1 nom2 nom3
   ```

   Si un nom n'est pas connu, donner à sa place un mot de la demande : la réponse dit quelles fonctions en parlent. Relancer ensuite avec leurs noms.
3. **Ouvrir** seulement les fichiers « À ouvrir », aux lignes indiquées. Les contrats des fonctions appelées et les champs des types utilisés sont déjà dans la réponse.
4. **Garder le résultat d'avant.** Lancer les programmes de la ligne « À lancer avant et après » et garder ce qu'ils écrivent sur la sortie standard.
5. **Suivre les conséquences.** Si un nom, des arguments, un contrat ou des champs changent, ouvrir aussi les fichiers de la ligne « Si … changent, aussi ». Si le contrat d'une autre fonction doit changer à son tour, relancer la commande avec elle. Ajouter ou retirer un affichage change aussi le contrat : `write`, avant `func`.
6. **Mettre à jour le reste.** Sous « cité aussi dans » se trouvent le README, les scripts et les tests qui parlent de la fonction : regarder ces lignes, pas le fichier entier.
7. **Prouver** chaque fichier `.jnv` de ces listes : `jenova fichier.jnv --verifier`. Jénova s'arrête à la première erreur : corriger, puis relancer.
8. **Comparer.** Relancer les programmes de l'étape 4. Une différence que la demande n'explique pas est une erreur : un contrat ne dit pas tout, par exemple quel texte est affiché.

Hors des fichiers `.jnv`, `--impact` cherche le mot, sans savoir s'il désigne bien la fonction.

## Dans ce dépôt

Le compilateur est en Rust. Ouvrir seulement la ligne qui correspond à la demande :

| Changement | Fichiers |
|---|---|
| écriture du langage, mots réservés | `lecture.rs`, la grammaire en tête de `jenova.rs`, `vscode/syntaxes/jenova.tmLanguage.json` |
| possession, emprunts, contrats, fin des boucles | `verif.rs` |
| ce que le prouveur sait démontrer | `preuves.rs` |
| vitesse ou code machine | `machine.rs`, et `temoin.rs` si le résultat change |
| commandes, `using`, messages d'erreur | `jenova.rs` |
| commande `--impact` | `impact.rs` |
| nouveauté, ou changement qui bloque d'anciens programmes | monter `VERSION` dans `jenova.rs` et l'expliquer en haut de `CHANGELOG.md` |
| tris, calculs | `jenova --impact`, puis `biblio/` |

Ici, la commande s'écrit `.\jenova.exe`. Compiler : `rustc --edition 2024 -O jenova.rs -o jenova.exe`. Tester : `rustc --edition 2024 -O --test jenova.rs -o tests.exe`, puis `.\tests.exe`.
