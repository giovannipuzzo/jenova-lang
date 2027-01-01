// Tests de `using` : des fichiers en mémoire, puis de vrais fichiers, puis les bibliothèques fournies dans `biblio/`.
use super::{Mode, lancer_avec, sur_disque};
use std::path::{Path, PathBuf};

// Le premier fichier est le programme. Un nom se cherche d'abord dans le dossier du fichier qui l'utilise, puis à la racine.
fn essaie(fichiers: &[(&str, &str)]) -> Result<String, String> {
    let cherche = |depuis: &Path, nom: &str| [depuis.parent().unwrap().join(nom), PathBuf::from(nom)].into_iter()
        .find_map(|c| fichiers.iter().find(|f| Path::new(f.0) == c).map(|f| (c, f.1.to_string()))).ok_or(format!("`{nom}` introuvable"));
    lancer_avec(Path::new(fichiers[0].0), fichiers[0].1, &[Mode::Temoin, Mode::Machine], false, &cherche).map(|b| String::from_utf8(b.sortie).unwrap())
}
fn accepte(fichiers: &[(&str, &str)], attendu: &str) { assert_eq!(essaie(fichiers).unwrap_or_else(|m| panic!("refusé à tort :\n{m}\n{fichiers:?}")), attendu, "\n{fichiers:?}") }
fn refuse(fichiers: &[(&str, &str)], motif: &str) {
    match essaie(fichiers) { Ok(_) => panic!("accepté à tort (attendu : {motif})\n{fichiers:?}"), Err(m) => assert!(m.contains(motif), "mauvais motif, attendu « {motif} » :\n{m}\n{fichiers:?}") }
}
const INV: &str = "require a^ > 0 ensure r^ == 100 / a^ func inverse(a: &int, r: &mut int) { r^ = 100 / a^ }";

#[test]
fn using_appel_et_contrat() {
    accepte(&[("p.jnv", "using inv func main() { val r = 0 inverse(&5, &mut r) write r, 1 / (r - 19) }"), ("inv.jnv", INV)], "201");
    accepte(&[("p.jnv", "# un commentaire\nusing calcul.inv # un autre\nfunc main() { val r = 0 inverse(&5, &mut r) write r }"), ("calcul/inv.jnv", INV)], "20");
    refuse(&[("p.jnv", "using inv\nfunc main() {\n val r = 0 inverse(&0, &mut r) }"), ("inv.jnv", INV)], "ligne 3, colonne 12 : preuve impossible : require `a^ > 0` de `inverse`");
    // sans `using`, le nom reste inconnu, même si le fichier est là
    refuse(&[("p.jnv", "func main() { val r = 0 inverse(&5, &mut r) }"), ("inv.jnv", INV)], "fonction inconnue `inverse`");
    // génériques, types et valeurs passent aussi d'un fichier à l'autre
    accepte(&[("p.jnv", "using g func main() { val a = Paire(1, \"x\") val b = Paire(2, \"y\") echange(&mut a, &mut b) montre(&a) }"),
              ("g.jnv", "type Paire { n: int, t: text } ensure x^ == old y^ and y^ == old x^ func echange[T](x: &mut T, y: &mut T) { swap x^, y^ } write func montre(p: &Paire) { write p.n, p.t }")], "2y");
}

#[test]
fn using_tout_est_prouve() {
    // une bibliothèque n'est jamais crue sur parole, même si rien ne l'appelle ; l'erreur dit dans quel fichier
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "# b\n\nwrite func f(a: &int) {\n  write 1 / a^ }")], "dans b.jnv, ligne 4, colonne 11 : preuve impossible : diviseur");
    refuse(&[("p.jnv", "using x.b func main() { }"), ("x/b.jnv", "ensure a^ > 0 func f(a: &int) { }")], "dans x/b.jnv, ligne 1, ");
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "require a^ > 0 and a^ < 0 func f(a: &int) { }")], "dans b.jnv, ligne 1, colonne 9 : contrat impossible");
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "func f() { 1 + }")], "dans b.jnv, ligne 1, colonne 12 : nom attendu");
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "\ntype A { a: A }")], "dans b.jnv, ligne 2, ");
    refuse(&[("p.jnv", "using b func main() { f() }"), ("b.jnv", "func f() { g() } func g() { f() }")], "s'appelle en rond");
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "\nfunc f() { write 1 }")], "dans b.jnv, ligne 2, colonne 12 : `f` affiche du texte sans l'annoncer");
    refuse(&[("p.jnv", "using b func g() { f() } func main() { }"), ("b.jnv", "write func f() { write 1 }")], "ligne 1, colonne 20 : `g` affiche du texte en appelant `f`");
    // ce qui suit un octet nul n'est pas ignoré
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "func f() { }\0 write func g(a: &int) { write 1 / a^ }")], "dans b.jnv, ligne 1, colonne 13 : `func` attendu");
    refuse(&[("p.jnv", "using b\0 func main() { }"), ("b.jnv", "func main() { }")], "`func` attendu");
}

#[test]
fn using_noms() {
    let b = "write func aide() { write \"b\" } write func f() { aide() }";
    // chacun ses noms : l'aide de la bibliothèque ne gêne pas celle du programme, et réciproquement
    accepte(&[("p.jnv", "using b write func aide() { write \"p\" } func main() { aide() f() }"), ("b.jnv", b)], "pb");
    accepte(&[("p.jnv", "using b type T { a: int } func main() { val t = T(1) write t.a g() }"), ("b.jnv", "type T { x: text } write func g() { val t = T(\"b\") write t.x }")], "1b");
    // deux bibliothèques peuvent avoir un nom en commun, tant que personne ne s'en sert
    let c = "write func aide() { write \"c\" } write func h() { aide() }";
    accepte(&[("p.jnv", "using b using c func main() { f() h() }"), ("b.jnv", b), ("c.jnv", c)], "bc");
    refuse(&[("p.jnv", "using b using c func main() { aide() }"), ("b.jnv", b), ("c.jnv", c)], "`aide` existe dans `b.jnv` et dans `c.jnv`");
    refuse(&[("p.jnv", "using b using c func f(t: &T) { } func main() { }"), ("b.jnv", "type T { }"), ("c.jnv", "type T { }")], "`T` existe dans `b.jnv` et dans `c.jnv`");
    // seuls les noms des bibliothèques citées sont visibles, pas ceux qu'elles utilisent elles-mêmes
    accepte(&[("p.jnv", "using d func main() { k() }"), ("d.jnv", "using b write func k() { f() }"), ("b.jnv", b)], "b");
    refuse(&[("p.jnv", "using d func main() { f() }"), ("d.jnv", "using b write func k() { f() }"), ("b.jnv", b)], "fonction inconnue `f`");
    // deux types du même nom restent deux types
    refuse(&[("p.jnv", "using b type T { x: int } func main() { val t = T(1) g(&t) }"), ("b.jnv", "type T { x: int } func g(t: &T) { }")], "argument de mauvais type");
    // le `main` d'une bibliothèque ne lance rien
    accepte(&[("p.jnv", "using b func main() { f() }"), ("b.jnv", "write func f() { write 1 } func main() { write 2 }")], "1");
    refuse(&[("p.jnv", "using b func f() { }"), ("b.jnv", "func main() { write 2 }")], "il manque `func main()`");
}

#[test]
fn using_chargement() {
    refuse(&[("p.jnv", "\nusing  rien\nfunc main() { }")], "ligne 2, colonne 8 : `rien.jnv` introuvable");
    refuse(&[("p.jnv", "using b func main() { }"), ("b.jnv", "using rien")], "dans b.jnv, ligne 1, colonne 7 : `rien.jnv` introuvable");
    refuse(&[("p.jnv", "func main() { } using b"), ("b.jnv", "")], "`using` se place en tête");
    refuse(&[("p.jnv", "using func main() { }")], "nom attendu, `func` trouvé");
    refuse(&[("p.jnv", "using b. func main() { }")], "nom attendu, `func` trouvé");
    refuse(&[("p.jnv", "using \"b\" func main() { }")], "nom attendu");
    refuse(&[("p.jnv", "using ..b func main() { }")], "nom attendu"); // jamais plus haut que le dossier
    refuse(&[("p.jnv", "func main() { val using = 1 }")], "nom attendu");
    // un fichier vide, un fichier cité deux fois, des fichiers qui se citent en rond, un fichier qui se cite lui-même
    accepte(&[("p.jnv", "using b using b func main() { write 1 }"), ("b.jnv", "")], "1");
    accepte(&[("p.jnv", "using b using b func main() { f() }"), ("b.jnv", "write func f() { write 1 }")], "1");
    accepte(&[("p.jnv", "using b func main() { f() } write func g() { write 2 }"), ("b.jnv", "using p write func f() { write 1 g() }")], "12");
    accepte(&[("p.jnv", "using p func main() { f() } write func f() { write 1 }")], "1");
    // le même fichier atteint par deux chemins n'est chargé qu'une fois : ses types restent les mêmes
    accepte(&[("p.jnv", "using a using b func main() { val t = T(3) f(&t) }"), ("a.jnv", "type T { x: int }"), ("b.jnv", "using a write func f(t: &T) { write t.x }")], "3");
    // une bibliothèque cherche les siennes dans son propre dossier d'abord
    accepte(&[("p.jnv", "using x.b func main() { f() }"), ("x/b.jnv", "using c write func f() { g() }"), ("x/c.jnv", "write func g() { write 1 }"), ("c.jnv", "write func g() { write 2 }")], "1");
    // des limites de fichiers à tous les décalages des blocs de 64 octets du lexer
    for n in 0..130 {
        let (b, c) = (format!("{}write func f() {{ write {n} }}", " ".repeat(n)), format!("write func g() {{ write 7 }}{}", "#".repeat(n)));
        accepte(&[("p.jnv", &format!("using c using b func main() {{ f() g() }} #{}", "=".repeat(n))), ("b.jnv", &b), ("c.jnv", &c)], &format!("{n}7"));
    }
}

#[test]
fn using_vrais_fichiers() {
    let d = std::env::temp_dir().join(format!("jenova_using_{}", std::process::id()));
    std::fs::create_dir_all(d.join("é/x")).unwrap();
    let ecrit = |n: &str, t: &[u8]| std::fs::write(d.join(n), t).unwrap();
    ecrit("p.jnv", b""); ecrit("é/b.jnv", "using x.c write func f() { g() }".as_bytes()); ecrit("é/x/c.jnv", b"using d write func g() { h() }"); ecrit("é/x/d.jnv", b"write func h() { write 5 }"); ecrit("binaire.jnv", &[0xFF, 0xFE]);
    let va = |src: &str| lancer_avec(&d.join("p.jnv").canonicalize().unwrap(), src, &[Mode::Temoin, Mode::Machine], false, &sur_disque).map(|b| String::from_utf8(b.sortie).unwrap());
    let r = [va("using é.b func main() { f() }"), va("using é.rien func main() { }"), va("using binaire func main() { }"), va("using é func main() { }")];
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(r[0], Ok("5".into()));
    for (k, m) in [(1, "`é/rien.jnv` introuvable"), (2, "`binaire.jnv`"), (3, "`é.jnv` introuvable")] { assert!(r[k].as_ref().is_err_and(|e| e.contains(m)), "{:?}", r[k]) }
}

#[test]
fn using_exemple() { // le programme montré dans le README, avec la vraie bibliothèque
    accepte(&[("p.jnv", include_str!("using.jnv")), ("biblio/sorting.jnv", SORTING)], "1000 divisé par la plus haute : 66\n9 12 15\n");
    refuse(&[("p.jnv", &include_str!("using.jnv").replace("  timsorted(v)\n", "")), ("biblio/sorting.jnv", SORTING)], "diviseur"); // sans le tri, la division n'est plus prouvée
}

// ── biblio/sorting.jnv : les deux tris, `timsorted` et `notimesorted` ──
const SORTING: &str = include_str!("biblio/sorting.jnv");
fn liste(v: &[i64]) -> String { v.iter().map(|x| if *x == i64::MIN { "minint".into() } else { x.to_string() }).collect::<Vec<_>>().join(", ") }

fn petites_listes(tri: &str) { // toutes les listes de 0 à 6 valeurs, à l'ordre près : ce sont les cas de l'insertion
    let mut src = format!("using biblio.sorting write func essai(v: &mut vec int) {{ {tri}(v) val i = 0 keep 0 <= i while i < v.len {{ write v[i], \" \" i = i + 1 }} write \"\\n\" }} func main() {{ val v = vec int essai(&mut v)\n");
    let mut attendu = "\n".to_string();
    for n in 1..=6u32 {
        for k in 0..(n as i64).pow(n) {
            let v: Vec<i64> = (0..n).map(|i| k / (n as i64).pow(i) % n as i64).collect();
            if n == 6 && k % 23 != 0 { continue } // une sur 23 : assez pour ce coût
            src += &format!("essai(&mut [{}])\n", liste(&v));
            let mut t = v; t.sort(); attendu += &t.iter().map(|x| format!("{x} ")).collect::<String>(); attendu.push('\n');
        }
    }
    accepte(&[("p.jnv", &(src + "}")), ("biblio/sorting.jnv", SORTING)], &attendu);
}
#[test]
fn timsorted_petites_listes() { petites_listes("timsorted") }
#[test]
fn notimesorted_petites_listes() { petites_listes("notimesorted") }

fn formes() -> Vec<Vec<i64>> { // toutes les formes de listes, autour des seuils 16, 20 et 40 et au-delà
    let mut g = 0x9E37_79B9_7F4A_7C15u64;
    let mut alea = move || { g ^= g << 13; g ^= g >> 7; g ^= g << 17; (g >> 1) as i64 };
    let mut listes: Vec<Vec<i64>> = vec![];
    for n in [2, 3, 15, 16, 17, 19, 20, 21, 22, 31, 32, 33, 40, 41, 42, 47, 48, 64, 65, 100, 255, 256, 257, 700] {
        let l = n as i64;
        listes.push((0..l).collect()); listes.push((0..l).rev().collect()); listes.push(vec![7; n]); // triée, à l'envers, constante
        listes.push((0..n).map(|_| alea()).collect()); listes.push((0..n).map(|_| alea() % 4).collect()); // au hasard, pleine de doublons
        listes.push((0..l).map(|k| k % (l / 3 + 1)).collect()); listes.push((0..l).map(|k| (l / 2 - k).abs()).collect()); // plusieurs triées bout à bout, un creux
        listes.push((0..l).map(|k| if k % 11 == 5 { alea() % l } else { k }).collect()); // presque triée
        listes.push((0..l).map(|k| if alea() % 2 == 0 { i64::MIN + k } else { i64::MAX - k }).collect()); // les extrêmes
    }
    for d in 2..14 { listes.push((2..d + 14).rev().flat_map(|n| (0..n).map(move |k| k * d)).collect()) } // suites de plus en plus courtes : la pile est au plus haut
    listes
}
fn comme_rust(tete: &str, appel: &str, biblio: &[(&str, &str)]) { // `appel` trie v ; le résultat est comparé à celui de Rust
    let mut src = format!("{tete} write func essai(v: &mut vec int) {{ {appel} val i = 0 keep 0 <= i while i < v.len {{ write v[i], \" \" i = i + 1 }} write \"\\n\" }} func main() {{\n");
    let mut attendu = String::new();
    for mut v in formes() { src += &format!("essai(&mut [{}])\n", liste(&v)); v.sort(); attendu += &v.iter().map(|x| format!("{x} ")).collect::<String>(); attendu.push('\n') }
    src.push('}');
    accepte(&[&[("p.jnv", &src[..])], biblio].concat(), &attendu);
}

#[test]
fn timsorted_comme_rust() { comme_rust("using biblio.sorting", "timsorted(v)", &[("biblio/sorting.jnv", SORTING)]) }

#[test]
fn notimesorted_comme_rust() { comme_rust("using biblio.sorting", "notimesorted(v)", &[("biblio/sorting.jnv", SORTING)]) }

#[test]
fn quicksort_de_la_course_comme_rust() { comme_rust(include_str!("course/tri.jnv").split("func main()").next().unwrap(), "val n = v.len tri(v, &0, &n)", &[]) }

#[test]
fn les_deux_tris_ensemble() { // un seul `using` donne les deux
    let p = |c: &str| format!("using biblio.sorting func main() {{ val v = [5, 3, 9] val w = [8, 2, 4] timsorted(&mut v) notimesorted(&mut w) {c} }}");
    accepte(&[("p.jnv", &p("if v[0] > v[2] or w[0] > w[1] or w[1] > w[2] { write 1 / 0 } write v[0], v[1], v[2], w[0], w[1], w[2]")), ("biblio/sorting.jnv", SORTING)], "359248");
    refuse(&[("p.jnv", &p("if v[0] > w[0] { write 1 / 0 }")), ("biblio/sorting.jnv", SORTING)], "diviseur");
}

#[test]
fn timsorted_preuve_utile() {
    // ce que le contrat promet sert à l'appelant : la première case est la plus petite des deux
    let p = |c: &str| format!("using biblio.sorting func main() {{ val v = [5, 3, 9] timsorted(&mut v) {c} }}");
    accepte(&[("p.jnv", &p("if v[0] > v[1] or v[1] > v[2] or v[0] > v[2] { write 1 / 0 } write v[0], v[1], v[2]")), ("biblio/sorting.jnv", SORTING)], "359");
    refuse(&[("p.jnv", &p("if v[0] == v[1] { write 1 / 0 }")), ("biblio/sorting.jnv", SORTING)], "diviseur");
}

#[test]
fn timsorted_sabote() { // chaque erreur glissée dans la bibliothèque doit être refusée avant de lancer quoi que ce soit
    let erreurs = [
        ("v[j] < t[i] { v[o]", "v[j] > t[i] { v[o]"), ("if j < b^ and v[j] < t[i]", "if v[j] < t[i]"), ("v[j] < t[i] { v[o] = v[j] j = j + 1 }", "v[j] < t[i] { v[o] = v[j] j = j + 2 }"),
        ("else { v[o] = t[i] i = i + 1 }", "else { v[o] = t[i] }"), ("val o = a^ ", "val o = a^ + 1 "), ("t[j - 1] < v[i - 1]", "t[j - 1] > v[i - 1]"), ("if a^ < i and t[j - 1]", "if a^ <= i and t[j - 1]"),
        ("i = i - 1 v[o] = v[i] }", "v[o] = v[i] i = i - 1 }"), ("{ t[i] = v[a^ + i] i = i + 1 }", "{ t[i] = v[i] i = i + 1 }"), ("{ t[i] = v[m^ + i] i = i + 1 }", "{ i = i + 1 }"),
        ("v[j - 1] > x {", "v[j - 1] < x {"), ("    v[j] = x\n", ""), ("while j > a^ and v[j - 1] > x", "while j >= a^ and v[j - 1] > x"), ("{ v[j] = v[j - 1] j = j - 1 }", "{ v[j - 1] = v[j] j = j - 1 }"),
        ("if v[m^ - 1] <= v[m^] { ret }", "if v[a^] <= v[m^] { ret }"), ("if m^ - a^ <= b^ - m^ {", "if m^ - a^ >= b^ - m^ {"), ("swap v[g], v[d] g = g + 1", "g = g + 1"), ("while g < d {", "while g < d - 1 {"),
        ("if j < v.len and v[j] < v[j - 1] {", "if v[j] < v[j - 1] {"), ("  b^ = j\n", "  b^ = v.len\n"), ("val t = [0; n / 2]", "val t = [0; n / 3]"), ("{ m = pop s fusionne(v, &mut t, &g, &m, &b) }", "{ m = pop s }"),
        ("fusionne(v, &mut t, &g, &m, &b)", "fusionne(v, &mut t, &m, &g, &b)"), ("fusionne(v, &mut t, &g, &m, &b)", "fusionne(v, &mut t, &0, &m, &b)"), ("{ encore = 0 }", "{ }"), ("if b == n or p <= b - m", "if p <= b - m"),
        ("insere(v, &a, &b, &c) b = c", "b = c"), ("insere(v, &a, &b, &c) b = c", "insere(v, &0, &b, &c) b = c"), ("    push s, a\n", ""), ("  if b == n { ret }  ", "  if b > 1 { ret }  "), ("if n <= 20 { insere(v, &0, &b, &n) ret }", "if n <= 20 { ret }"),
    ];
    sabote("sorting", SORTING, "val v = [2, 1] timsorted(&mut v)", &erreurs);
}
#[test]
fn notimesorted_sabote() {
    sabote("sorting", SORTING, "val v = [2, 1] notimesorted(&mut v)", &[
        ("    if x < p { l = l + 1 }", "    if x > p { l = l + 1 }"), ("    if x < p { l = l + 1 }", "    l = l + 1"), ("    if x < p { l = l + 1 }", "    if x < p { l = l + 2 }"), ("if x <= p { l = l + 1 }", "if x >= p { l = l + 1 }"), ("if x <= p { l = l + 1 }", "l = l + 1"),
        ("    v[l] = x\n    if x < p", "    if x < p"), ("    v[i] = v[l]\n    v[l] = x\n    if x < p", "    v[l] = x\n    if x < p"), ("    if x < p { l = l + 1 }\n    i = i + 1", "    if x < p { l = l + 1 }"), ("  swap v[a^], v[l - 1]\n", ""), ("  swap v[a^], v[l - 1]\n", "  if l < b^ { swap v[a^], v[l] }\n"),
        ("if l == a^ + 1 {", "if l == a^ + 2 {"), ("tranche(v, a, &(l - 1), bas, &p)", "tranche(v, a, &l, bas, &p)"), ("tranche(v, a, &(l - 1), bas, &p)", "tranche(v, a, &(l - 2), bas, &p)"), ("tranche(v, a, &(l - 1), bas, &p)", "tranche(v, a, &(l - 1), bas, bas)"), (" else { tranche(v, a, &(l - 1), bas, &p) }", ""),
        ("  tranche(v, &l, b, &p, haut)\n", ""), ("  tranche(v, &l, b, &p, haut)\n", "  tranche(v, &(l + 1), b, &p, haut)\n"), ("  tranche(v, &l, b, &p, haut)\n", "  tranche(v, a, b, bas, haut)\n"), ("if b^ - a^ < 2 { ret }", "if b^ - a^ < 3 { ret }"), ("if b^ - a^ < 2 { ret }", "if b^ - a^ < 0 { ret }"), ("if b^ - a^ > 40 {", "if b^ - a^ > 2 {"),
        ("val d = m + (b^ - a^) / 4", "val d = m + (b^ - a^)"), ("  swap v[a^], v[m]\n", "  v[a^] = m\n"), ("  swap v[a^], v[m]\n", "  swap v[a^], v[m - a^]\n"), ("tranche(v, &0, &n, &minint, &maxint)", "tranche(v, &1, &n, &minint, &maxint)"), ("tranche(v, &0, &n, &minint, &maxint)", "tranche(v, &0, &n, &0, &maxint)"),
    ]);
}
fn sabote(nom: &str, texte: &str, main: &str, erreurs: &[(&str, &str)]) {
    let fichier = format!("biblio/{nom}.jnv");
    let essai = |(bon, faux): &(&str, &str)| {
        assert_eq!(texte.matches(bon).count(), 1, "le sabotage vise une seule place : {bon}");
        let r = essaie(&[("p.jnv", &format!("using biblio.{nom} func main() {{ {main} }}")), (&fichier, &texte.replace(bon, faux))]);
        if r.as_ref().is_err_and(|m| m.starts_with(&format!("dans {fichier}, ligne ")) && m.contains("preuve impossible")) { None } else { Some(format!("{bon} -> {faux} : {r:?}")) }
    };
    let rates: Vec<_> = std::thread::scope(|s| erreurs.chunks(4).map(|c| s.spawn(|| c.iter().filter_map(essai).collect::<Vec<_>>())).collect::<Vec<_>>().into_iter().flat_map(|f| f.join().unwrap()).collect());
    assert!(rates.is_empty(), "{} sabotages sur {} mal reçus : {rates:#?}", rates.len(), erreurs.len());
}

#[test]
fn timsorted_premiere_erreur() { // les preuves longues se partagent les cœurs : l'erreur montrée reste la première du source, à chaque fois
    let deux = SORTING.replace("{ m = pop s fusionne(v, &mut t, &g, &m, &b) }", "{ m = pop s }").replace("j = j - 1 v[o] = t[j]", "j = j - 1");
    assert_eq!(SORTING.lines().zip(deux.lines()).filter(|(a, b)| a != b).count(), 2, "les deux sabotages doivent avoir eu lieu");
    let premiere = 1 + SORTING[..SORTING.find("while encore == 1").unwrap()].matches('\n').count();
    for _ in 0..5 { refuse(&[("p.jnv", "using biblio.sorting func main() { val v = [2, 1] timsorted(&mut v) }"), ("biblio/sorting.jnv", &deux)], &format!("dans biblio/sorting.jnv, ligne {premiere},")) }
}

// ── biblio/Arithmétiques.jnv ──
// Jénova prouve qu'elle ne déborde pas et qu'elle finit, pas que ce qu'elle calcule est Fibonacci : on le compare ici à d'autres calculs.
const ARITHMETIQUES: &str = include_str!("biblio/Arithmétiques.jnv");
fn arithmetiques(programme: &str) -> Result<String, String> { essaie(&[("p.jnv", &format!("using biblio.Arithmétiques {programme}")), ("biblio/Arithmétiques.jnv", ARITHMETIQUES)]) }
fn calcule(programme: &str, attendu: &str) { let r = arithmetiques(programme).unwrap_or_else(|m| panic!("refusé à tort :\n{m}\n{programme}")); assert!(r == attendu, "{programme}\nattendu {attendu}\nobtenu  {r}") }
fn additions(n: usize) -> String { // F(n) écrit en décimal, un chiffre par case, par additions seulement
    let (mut a, mut b) = (vec![0u8], vec![1u8]);
    for _ in 0..n { let mut r = 0; let s: Vec<u8> = (0..b.len()).map(|i| { let s = a.get(i).unwrap_or(&0) + b[i] + r; r = s / 10; s % 10 }).collect(); a = b; b = s; if r > 0 { b.push(r) } }
    a.iter().rev().map(|c| (b'0' + c) as char).collect()
}
fn matrice(n: i64, d: i64) -> i64 { // F(n) % d par les puissances de la matrice (1 1 ; 1 0) : ni boucle simple, ni Fast Doubling, ni Binet
    let d = d as u128;
    let fois = |x: [u128; 4], y: [u128; 4]| [x[0] * y[0] + x[1] * y[2], x[0] * y[1] + x[1] * y[3], x[2] * y[0] + x[3] * y[2], x[2] * y[1] + x[3] * y[3]].map(|z| z % d);
    let (mut r, mut m, mut n) = ([1, 0, 0, 1].map(|z| z % d), [1, 1, 1, 0].map(|z| z % d), n);
    while n > 0 { if n & 1 == 1 { r = fois(r, m) } m = fois(m, m); n >>= 1 }
    r[1] as i64
}

#[test]
fn fibonacci_dans_un_int() {
    let attendu: String = (0..=92).map(|n| additions(n) + " ").collect();
    assert!(attendu.ends_with(" 7540113804746346429 "));
    calcule("func main() { val n = 0 keep 0 <= n while n <= 92 { val r = -1 fibonacci(&n, &mut r) write r, \" \" n = n + 1 } }", &attendu);
}
#[test]
fn fibonacci_reste_exact() { // tous les petits n, là où la méthode change, puis jusqu'au plus grand `int`
    let ns: Vec<i64> = (0..140).chain((7..63).flat_map(|p| [(1 << p) - 1, 1 << p, (1 << p) + 1])).chain([999, 1_000_000, 100_000_000, 123_456_789_012_345, i64::MAX - 1, i64::MAX]).collect();
    let ds = [1, 2, 3, 5, 10, 97, 999_999_999, 1_000_000_000, 1_000_000_007, 1_000_000_008, 1_000_000_009, 1_000_000_010, (1 << 31) - 1, 1 << 31];
    assert_eq!((matrice(30, 1_000_000), matrice(92, i64::MAX)), (832_040, 7_540_113_804_746_346_429));
    let attendu: String = ds.iter().flat_map(|&d| ns.iter().map(move |&n| format!("{} ", matrice(n, d)))).collect();
    calcule(&format!("func main() {{ val ds = [{}] val ns = [{}] val i = 0 keep 0 <= i while i < ds.len {{ val j = 0 keep 0 <= j and 0 <= i and i < ds.len while j < ns.len {{
        val r = -1 if ns[j] >= 0 and ds[i] >= 1 and ds[i] <= 2147483648 {{ fibonacci_reste(&ns[j], &ds[i], &mut r) }} write r, \" \" j = j + 1 }} i = i + 1 }} }}", liste(&ds), liste(&ns)), &attendu);
}
#[test]
fn fibonacci_grand_exact() { // tous les chiffres, zéros intérieurs compris, à chaque changement de longueur
    let ns: Vec<usize> = (0..=260).chain([431, 432, 1000, 1999, 2000, 4783, 9999]).collect();
    let attendu: String = ns.iter().map(|&n| additions(n) + "\n").collect();
    assert!(attendu.contains("\n354224848179261915075\n")); // F(100)
    let v: Vec<i64> = ns.iter().map(|&n| n as i64).collect();
    calcule(&format!("func main() {{ val ns = [{}] val v = [7, 7, 7] val j = 0 keep 0 <= j while j < ns.len {{ if ns[j] >= 0 {{ fibonacci_grand(&ns[j], &mut v) ecrit_grand(&v) write \"\\n\" }} j = j + 1 }} }}", liste(&v)), &attendu);
}
#[test]
fn arithmetiques_contrats() {
    let refuse = |c: &str, motif: &str| { let r = arithmetiques(&format!("func main() {{ val r = 0 val v = vec int {c} }}")); assert!(r.as_ref().is_err_and(|m| m.contains(motif)), "{c} : {r:?}") };
    for c in ["fibonacci(&-1, &mut r)", "fibonacci(&93, &mut r)"] { refuse(c, "de `fibonacci`") }
    for c in ["fibonacci_reste(&-1, &7, &mut r)", "fibonacci_reste(&5, &0, &mut r)", "fibonacci_reste(&5, &-7, &mut r)", "fibonacci_reste(&5, &2147483649, &mut r)"] { refuse(c, "de `fibonacci_reste`") }
    refuse("fibonacci_grand(&-1, &mut v)", "de `fibonacci_grand`");
    for c in ["ecrit_grand(&v)", "ecrit_grand(&[1000000000])", "ecrit_grand(&[-1])"] { refuse(c, "de `ecrit_grand`") }
    // ce que les contrats promettent sert à l'appelant
    calcule("func main() { val r = 0 fibonacci_reste(&10, &7, &mut r) write r, 10 / (7 - r) val v = vec int fibonacci_grand(&50, &mut v) write \" \", 1000000000 / (1 + v[0]), v.len }", "610 12");
    refuse("fibonacci_reste(&10, &7, &mut r) write 1 / r", "diviseur");
}
#[test]
fn arithmetiques_exemple() { // l'exemple du README, tel qu'il y est écrit
    let p = include_str!("README.md").split("```nim\n").find(|b| b.starts_with("using biblio.Arithmétiques")).unwrap().split("```").next().unwrap();
    accepte(&[("p.jnv", p), ("biblio/Arithmétiques.jnv", ARITHMETIQUES)], &format!("{}\n{}\n{}", additions(50), matrice(1_000_000_000_000, 1_000_000_007), additions(300)));
}
#[test]
fn arithmetiques_sabote() { // un débordement, un indice de trop, une division en moins ou un calcul sans fin : tout est refusé avant de lancer
    sabote("Arithmétiques", ARITHMETIQUES, "val r = 0 fibonacci(&5, &mut r)", &[
        ("if a <= maxint - b { s = a + b }", "s = a + b"), ("if u >= 0 { s = u }", "if u > 0 { s = u }"), ("val b = 1 % m", "val b = 1"), ("val t = 2 * b^ - a^", "val t = 2 * b^ + a^"), ("  ramene(&mut t, d)\n", ""), ("  ramene(&mut z, d)\n", ""),
        ("val x = a^ * t % d^", "val x = a^ * t"), ("reste_double(&(n^ / 2), d, a, b)", "reste_double(n, d, a, b)"), ("if t^ < 0 { t^ = u }", ""), ("if n^ == 0 { a^ = 0 b^ = 1 % d^ ret }", ""), ("(x - y + 1000000009)", "(x - y)"), ("    e = e / 2\n", ""),
        ("if i < b.len { s = s + b[i] }", "s = s + b[i]"), ("if i < a.len { s = s - a[i] }", "s = s - a[i]"), ("if s >= 1000000000 { s = s - 1000000000 r = 1 }\n    a[i] = s", "a[i] = s"), ("if s < 0 { s = s + 1000000000 r = -1 }", ""), ("z[i + j] = t - r * 1000000000", "z[i + j] = t"),
        ("while j < y.len and i + j < z.len", "while j < y.len"), ("while r > 0 and j < z.len", "while r > 0"), ("while z.len > 1 and z[z.len - 1] == 0", "while z[z.len - 1] == 0"), ("grand_double(&(n^ / 2), a, b)", "grand_double(&(n^ / 2 + 1), a, b)"), ("    i = i - 1\n    val p", "    val p"),
    ]);
}
#[test]
fn arithmetiques_avec_les_tris() { // les deux bibliothèques dans un même programme
    let p = "using biblio.sorting using biblio.Arithmétiques func main() { val v = [5, 3, 9] val w = [8, 2, 4] val r = 0 timsorted(&mut v) notimesorted(&mut w) fibonacci(&12, &mut r) write v[0], w[0], r }";
    accepte(&[("p.jnv", p), ("biblio/sorting.jnv", SORTING), ("biblio/Arithmétiques.jnv", ARITHMETIQUES)], "32144");
}
