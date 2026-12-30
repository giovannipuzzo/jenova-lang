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
const INV: &str = "func inverse(a: &int, r: &mut int) require a^ > 0 ensure r^ == 100 / a^ { r^ = 100 / a^ }";

#[test]
fn using_appel_et_contrat() {
    accepte(&[("p.last", "using inv func main() { val r = 0 inverse(&5, &mut r) write r, 1 / (r - 19) }"), ("inv.last", INV)], "201");
    accepte(&[("p.last", "# un commentaire\nusing calcul.inv # un autre\nfunc main() { val r = 0 inverse(&5, &mut r) write r }"), ("calcul/inv.last", INV)], "20");
    refuse(&[("p.last", "using inv\nfunc main() {\n val r = 0 inverse(&0, &mut r) }"), ("inv.last", INV)], "ligne 3, colonne 12 : preuve impossible : require `a^ > 0` de `inverse`");
    // sans `using`, le nom reste inconnu, même si le fichier est là
    refuse(&[("p.last", "func main() { val r = 0 inverse(&5, &mut r) }"), ("inv.last", INV)], "fonction inconnue `inverse`");
    // génériques, types et valeurs passent aussi d'un fichier à l'autre
    accepte(&[("p.last", "using g func main() { val a = Paire(1, \"x\") val b = Paire(2, \"y\") echange(&mut a, &mut b) montre(&a) }"),
              ("g.last", "type Paire { n: int, t: text } func echange[T](x: &mut T, y: &mut T) ensure x^ == old y^ and y^ == old x^ { swap x^, y^ } func montre(p: &Paire) { write p.n, p.t }")], "2y");
}

#[test]
fn using_tout_est_prouve() {
    // une bibliothèque n'est jamais crue sur parole, même si rien ne l'appelle ; l'erreur dit dans quel fichier
    refuse(&[("p.last", "using b func main() { }"), ("b.last", "# b\n\nfunc f(a: &int) {\n  write 1 / a^ }")], "dans b.last, ligne 4, colonne 11 : preuve impossible : diviseur");
    refuse(&[("p.last", "using x.b func main() { }"), ("x/b.last", "func f(a: &int) ensure a^ > 0 { }")], "dans x/b.last, ligne 1, ");
    refuse(&[("p.last", "using b func main() { }"), ("b.last", "func f(a: &int) require a^ > 0 and a^ < 0 { }")], "dans b.last, ligne 1, colonne 25 : contrat impossible");
    refuse(&[("p.last", "using b func main() { }"), ("b.last", "func f() { 1 + }")], "dans b.last, ligne 1, colonne 12 : nom attendu");
    refuse(&[("p.last", "using b func main() { }"), ("b.last", "\ntype A { a: A }")], "dans b.last, ligne 2, ");
    refuse(&[("p.last", "using b func main() { f() }"), ("b.last", "func f() { g() } func g() { f() }")], "s'appelle en rond");
    // ce qui suit un octet nul n'est pas ignoré
    refuse(&[("p.last", "using b func main() { }"), ("b.last", "func f() { }\0 func g(a: &int) { write 1 / a^ }")], "dans b.last, ligne 1, colonne 13 : `func` attendu");
    refuse(&[("p.last", "using b\0 func main() { }"), ("b.last", "func main() { }")], "`func` attendu");
}

#[test]
fn using_noms() {
    let b = "func aide() { write \"b\" } func f() { aide() }";
    // chacun ses noms : l'aide de la bibliothèque ne gêne pas celle du programme, et réciproquement
    accepte(&[("p.last", "using b func aide() { write \"p\" } func main() { aide() f() }"), ("b.last", b)], "pb");
    accepte(&[("p.last", "using b type T { a: int } func main() { val t = T(1) write t.a g() }"), ("b.last", "type T { x: text } func g() { val t = T(\"b\") write t.x }")], "1b");
    // deux bibliothèques peuvent avoir un nom en commun, tant que personne ne s'en sert
    let c = "func aide() { write \"c\" } func h() { aide() }";
    accepte(&[("p.last", "using b using c func main() { f() h() }"), ("b.last", b), ("c.last", c)], "bc");
    refuse(&[("p.last", "using b using c func main() { aide() }"), ("b.last", b), ("c.last", c)], "`aide` existe dans `b.last` et dans `c.last`");
    refuse(&[("p.last", "using b using c func f(t: &T) { } func main() { }"), ("b.last", "type T { }"), ("c.last", "type T { }")], "`T` existe dans `b.last` et dans `c.last`");
    // seuls les noms des bibliothèques citées sont visibles, pas ceux qu'elles utilisent elles-mêmes
    accepte(&[("p.last", "using d func main() { k() }"), ("d.last", "using b func k() { f() }"), ("b.last", b)], "b");
    refuse(&[("p.last", "using d func main() { f() }"), ("d.last", "using b func k() { f() }"), ("b.last", b)], "fonction inconnue `f`");
    // deux types du même nom restent deux types
    refuse(&[("p.last", "using b type T { x: int } func main() { val t = T(1) g(&t) }"), ("b.last", "type T { x: int } func g(t: &T) { }")], "argument de mauvais type");
    // le `main` d'une bibliothèque ne lance rien
    accepte(&[("p.last", "using b func main() { f() }"), ("b.last", "func f() { write 1 } func main() { write 2 }")], "1");
    refuse(&[("p.last", "using b func f() { }"), ("b.last", "func main() { write 2 }")], "il manque `func main()`");
}

#[test]
fn using_chargement() {
    refuse(&[("p.last", "\nusing  rien\nfunc main() { }")], "ligne 2, colonne 8 : `rien.last` introuvable");
    refuse(&[("p.last", "using b func main() { }"), ("b.last", "using rien")], "dans b.last, ligne 1, colonne 7 : `rien.last` introuvable");
    refuse(&[("p.last", "func main() { } using b"), ("b.last", "")], "`using` se place en tête");
    refuse(&[("p.last", "using func main() { }")], "nom attendu, `func` trouvé");
    refuse(&[("p.last", "using b. func main() { }")], "nom attendu, `func` trouvé");
    refuse(&[("p.last", "using \"b\" func main() { }")], "nom attendu");
    refuse(&[("p.last", "using ..b func main() { }")], "nom attendu"); // jamais plus haut que le dossier
    refuse(&[("p.last", "func main() { val using = 1 }")], "nom attendu");
    // un fichier vide, un fichier cité deux fois, des fichiers qui se citent en rond, un fichier qui se cite lui-même
    accepte(&[("p.last", "using b using b func main() { write 1 }"), ("b.last", "")], "1");
    accepte(&[("p.last", "using b using b func main() { f() }"), ("b.last", "func f() { write 1 }")], "1");
    accepte(&[("p.last", "using b func main() { f() } func g() { write 2 }"), ("b.last", "using p func f() { write 1 g() }")], "12");
    accepte(&[("p.last", "using p func main() { f() } func f() { write 1 }")], "1");
    // le même fichier atteint par deux chemins n'est chargé qu'une fois : ses types restent les mêmes
    accepte(&[("p.last", "using a using b func main() { val t = T(3) f(&t) }"), ("a.last", "type T { x: int }"), ("b.last", "using a func f(t: &T) { write t.x }")], "3");
    // une bibliothèque cherche les siennes dans son propre dossier d'abord
    accepte(&[("p.last", "using x.b func main() { f() }"), ("x/b.last", "using c func f() { g() }"), ("x/c.last", "func g() { write 1 }"), ("c.last", "func g() { write 2 }")], "1");
    // des limites de fichiers à tous les décalages des blocs de 64 octets du lexer
    for n in 0..130 {
        let (b, c) = (format!("{}func f() {{ write {n} }}", " ".repeat(n)), format!("func g() {{ write 7 }}{}", "#".repeat(n)));
        accepte(&[("p.last", &format!("using c using b func main() {{ f() g() }} #{}", "=".repeat(n))), ("b.last", &b), ("c.last", &c)], &format!("{n}7"));
    }
}

#[test]
fn using_vrais_fichiers() {
    let d = std::env::temp_dir().join(format!("lgp_using_{}", std::process::id()));
    std::fs::create_dir_all(d.join("é/x")).unwrap();
    let ecrit = |n: &str, t: &[u8]| std::fs::write(d.join(n), t).unwrap();
    ecrit("p.last", b""); ecrit("é/b.last", "using x.c func f() { g() }".as_bytes()); ecrit("é/x/c.last", b"using d func g() { h() }"); ecrit("é/x/d.last", b"func h() { write 5 }"); ecrit("binaire.last", &[0xFF, 0xFE]);
    let va = |src: &str| lancer_avec(&d.join("p.last").canonicalize().unwrap(), src, &[Mode::Temoin, Mode::Machine], false, &sur_disque).map(|b| String::from_utf8(b.sortie).unwrap());
    let r = [va("using é.b func main() { f() }"), va("using é.rien func main() { }"), va("using binaire func main() { }"), va("using é func main() { }")];
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(r[0], Ok("5".into()));
    for (k, m) in [(1, "`é/rien.last` introuvable"), (2, "`binaire.last`"), (3, "`é.last` introuvable")] { assert!(r[k].as_ref().is_err_and(|e| e.contains(m)), "{:?}", r[k]) }
}

#[test]
fn using_exemple() { // le programme montré dans le README, avec la vraie bibliothèque
    accepte(&[("p.last", include_str!("using.last")), ("biblio/timsorted.last", TIMSORTED)], "1000 divisé par la plus haute : 66\n9 12 15\n");
    refuse(&[("p.last", &include_str!("using.last").replace("  trie(v)\n", "")), ("biblio/timsorted.last", TIMSORTED)], "diviseur"); // sans le tri, la division n'est plus prouvée
}

// ── biblio/timsorted.last et biblio/notimesorted.last ──
const TIMSORTED: &str = include_str!("biblio/timsorted.last");
const NOTIMESORTED: &str = include_str!("biblio/notimesorted.last");
fn liste(v: &[i64]) -> String { v.iter().map(|x| if *x == i64::MIN { "minint".into() } else { x.to_string() }).collect::<Vec<_>>().join(", ") }

fn petites_listes(nom: &str, texte: &str, appel: &str) { // toutes les listes de 0 à 6 valeurs, à l'ordre près : ce sont les cas de l'insertion
    let mut src = format!("using biblio.{nom} func essai(v: &mut vec int) {{ {appel}(v) val i = 0 while i < v.len keep 0 <= i {{ write v[i], \" \" i = i + 1 }} write \"\\n\" }} func main() {{ val v = vec int essai(&mut v)\n");
    let mut attendu = "\n".to_string();
    for n in 1..=6u32 {
        for k in 0..(n as i64).pow(n) {
            let v: Vec<i64> = (0..n).map(|i| k / (n as i64).pow(i) % n as i64).collect();
            if n == 6 && k % 23 != 0 { continue } // une sur 23 : assez pour ce coût
            src += &format!("essai(&mut [{}])\n", liste(&v));
            let mut t = v; t.sort(); attendu += &t.iter().map(|x| format!("{x} ")).collect::<String>(); attendu.push('\n');
        }
    }
    accepte(&[("p.last", &(src + "}")), (&format!("biblio/{nom}.last"), texte)], &attendu);
}
#[test]
fn timsorted_petites_listes() { petites_listes("timsorted", TIMSORTED, "trie") }
#[test]
fn notimesorted_petites_listes() { petites_listes("notimesorted", NOTIMESORTED, "trie_sans_saut") }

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
    let mut src = format!("{tete} func essai(v: &mut vec int) {{ {appel} val i = 0 while i < v.len keep 0 <= i {{ write v[i], \" \" i = i + 1 }} write \"\\n\" }} func main() {{\n");
    let mut attendu = String::new();
    for mut v in formes() { src += &format!("essai(&mut [{}])\n", liste(&v)); v.sort(); attendu += &v.iter().map(|x| format!("{x} ")).collect::<String>(); attendu.push('\n') }
    src.push('}');
    accepte(&[&[("p.last", &src[..])], biblio].concat(), &attendu);
}

#[test]
fn timsorted_comme_rust() { comme_rust("using biblio.timsorted", "trie(v)", &[("biblio/timsorted.last", TIMSORTED)]) }

#[test]
fn notimesorted_comme_rust() { comme_rust("using biblio.notimesorted", "trie_sans_saut(v)", &[("biblio/notimesorted.last", NOTIMESORTED)]) }

#[test]
fn quicksort_de_la_course_comme_rust() { comme_rust(include_str!("course/tri.last").split("func main()").next().unwrap(), "val n = v.len tri(v, &0, &n)", &[]) }

#[test]
fn les_deux_tris_ensemble() { // des noms différents : un même programme peut se servir des deux
    let p = |c: &str| format!("using biblio.timsorted using biblio.notimesorted func main() {{ val v = [5, 3, 9] val w = [8, 2, 4] trie(&mut v) trie_sans_saut(&mut w) {c} }}");
    let b = [("biblio/timsorted.last", TIMSORTED), ("biblio/notimesorted.last", NOTIMESORTED)];
    accepte(&[&[("p.last", &p("if v[0] > v[2] or w[0] > w[1] or w[1] > w[2] { write 1 / 0 } write v[0], v[1], v[2], w[0], w[1], w[2]")[..])], &b[..]].concat(), "359248");
    refuse(&[&[("p.last", &p("if v[0] > w[0] { write 1 / 0 }")[..])], &b[..]].concat(), "diviseur");
}

#[test]
fn timsorted_preuve_utile() {
    // ce que le contrat promet sert à l'appelant : la première case est la plus petite des deux
    let p = |c: &str| format!("using biblio.timsorted func main() {{ val v = [5, 3, 9] trie(&mut v) {c} }}");
    accepte(&[("p.last", &p("if v[0] > v[1] or v[1] > v[2] or v[0] > v[2] { write 1 / 0 } write v[0], v[1], v[2]")), ("biblio/timsorted.last", TIMSORTED)], "359");
    refuse(&[("p.last", &p("if v[0] == v[1] { write 1 / 0 }")), ("biblio/timsorted.last", TIMSORTED)], "diviseur");
}

#[test]
fn timsorted_sabote() { // chaque erreur glissée dans la bibliothèque doit être refusée avant de lancer quoi que ce soit
    let erreurs = [
        ("v[j] < t[i] { v[o]", "v[j] > t[i] { v[o]"), ("if j < b^ and v[j] < t[i]", "if v[j] < t[i]"), ("v[j] < t[i] { v[o] = v[j] j = j + 1 }", "v[j] < t[i] { v[o] = v[j] j = j + 2 }"),
        ("else { v[o] = t[i] i = i + 1 }", "else { v[o] = t[i] }"), ("val o = a^ ", "val o = a^ + 1 "), ("t[j - 1] < v[i - 1]", "t[j - 1] > v[i - 1]"), ("if a^ < i and t[j - 1]", "if a^ <= i and t[j - 1]"),
        ("i = i - 1 v[o] = v[i] }", "v[o] = v[i] i = i - 1 }"), ("{ t[i] = v[a^ + i] i = i + 1 }", "{ t[i] = v[i] i = i + 1 }"), ("{ t[i] = v[m^ + i] i = i + 1 }", "{ i = i + 1 }"),
        ("v[j - 1] > x\n", "v[j - 1] < x\n"), ("    v[j] = x\n", ""), ("while j > a^ and v[j - 1] > x", "while j >= a^ and v[j - 1] > x"), ("{ v[j] = v[j - 1] j = j - 1 }", "{ v[j - 1] = v[j] j = j - 1 }"),
        ("if v[m^ - 1] <= v[m^] { ret }", "if v[a^] <= v[m^] { ret }"), ("if m^ - a^ <= b^ - m^ {", "if m^ - a^ >= b^ - m^ {"), ("swap v[g], v[d] g = g + 1", "g = g + 1"), ("while g < d\n", "while g < d - 1\n"),
        ("if j < v.len and v[j] < v[j - 1] {", "if v[j] < v[j - 1] {"), ("  b^ = j\n", "  b^ = v.len\n"), ("val t = [0; n / 2]", "val t = [0; n / 3]"), ("{ m = pop s fusionne(v, &mut t, &g, &m, &b) }", "{ m = pop s }"),
        ("fusionne(v, &mut t, &g, &m, &b)", "fusionne(v, &mut t, &m, &g, &b)"), ("fusionne(v, &mut t, &g, &m, &b)", "fusionne(v, &mut t, &0, &m, &b)"), ("{ encore = 0 }", "{ }"), ("if b == n or p <= b - m", "if p <= b - m"),
        ("insere(v, &a, &b, &c) b = c", "b = c"), ("insere(v, &a, &b, &c) b = c", "insere(v, &0, &b, &c) b = c"), ("    push s, a\n", ""), ("  if b == n { ret }  ", "  if b > 1 { ret }  "), ("if n <= 20 { insere(v, &0, &b, &n) ret }", "if n <= 20 { ret }"),
    ];
    sabote("timsorted", TIMSORTED, "trie", &erreurs);
}
#[test]
fn notimesorted_sabote() {
    sabote("notimesorted", NOTIMESORTED, "trie_sans_saut", &[
        ("    if x < p { l = l + 1 }", "    if x > p { l = l + 1 }"), ("    if x < p { l = l + 1 }", "    l = l + 1"), ("    if x < p { l = l + 1 }", "    if x < p { l = l + 2 }"), ("if x <= p { l = l + 1 }", "if x >= p { l = l + 1 }"), ("if x <= p { l = l + 1 }", "l = l + 1"),
        ("    v[l] = x\n    if x < p", "    if x < p"), ("    v[i] = v[l]\n    v[l] = x\n    if x < p", "    v[l] = x\n    if x < p"), ("    if x < p { l = l + 1 }\n    i = i + 1", "    if x < p { l = l + 1 }"), ("  swap v[a^], v[l - 1]\n", ""), ("  swap v[a^], v[l - 1]\n", "  if l < b^ { swap v[a^], v[l] }\n"),
        ("if l == a^ + 1 {", "if l == a^ + 2 {"), ("tranche(v, a, &(l - 1), bas, &p)", "tranche(v, a, &l, bas, &p)"), ("tranche(v, a, &(l - 1), bas, &p)", "tranche(v, a, &(l - 2), bas, &p)"), ("tranche(v, a, &(l - 1), bas, &p)", "tranche(v, a, &(l - 1), bas, bas)"), (" else { tranche(v, a, &(l - 1), bas, &p) }", ""),
        ("  tranche(v, &l, b, &p, haut)\n", ""), ("  tranche(v, &l, b, &p, haut)\n", "  tranche(v, &(l + 1), b, &p, haut)\n"), ("  tranche(v, &l, b, &p, haut)\n", "  tranche(v, a, b, bas, haut)\n"), ("if b^ - a^ < 2 { ret }", "if b^ - a^ < 3 { ret }"), ("if b^ - a^ < 2 { ret }", "if b^ - a^ < 0 { ret }"), ("if b^ - a^ > 40 {", "if b^ - a^ > 2 {"),
        ("val d = m + (b^ - a^) / 4", "val d = m + (b^ - a^)"), ("  swap v[a^], v[m]\n", "  v[a^] = m\n"), ("  swap v[a^], v[m]\n", "  swap v[a^], v[m - a^]\n"), ("tranche(v, &0, &n, &minint, &maxint)", "tranche(v, &1, &n, &minint, &maxint)"), ("tranche(v, &0, &n, &minint, &maxint)", "tranche(v, &0, &n, &0, &maxint)"),
    ]);
}
fn sabote(nom: &str, texte: &str, appel: &str, erreurs: &[(&str, &str)]) {
    let fichier = format!("biblio/{nom}.last");
    let essai = |(bon, faux): &(&str, &str)| {
        assert_eq!(texte.matches(bon).count(), 1, "le sabotage vise une seule place : {bon}");
        let r = essaie(&[("p.last", &format!("using biblio.{nom} func main() {{ val v = [2, 1] {appel}(&mut v) }}")), (&fichier, &texte.replace(bon, faux))]);
        if r.as_ref().is_err_and(|m| m.starts_with(&format!("dans {fichier}, ligne ")) && m.contains("preuve impossible")) { None } else { Some(format!("{bon} -> {faux} : {r:?}")) }
    };
    let rates: Vec<_> = std::thread::scope(|s| erreurs.chunks(4).map(|c| s.spawn(|| c.iter().filter_map(essai).collect::<Vec<_>>())).collect::<Vec<_>>().into_iter().flat_map(|f| f.join().unwrap()).collect());
    assert!(rates.is_empty(), "{} sabotages sur {} mal reçus : {rates:#?}", rates.len(), erreurs.len());
}

#[test]
fn timsorted_premiere_erreur() { // les preuves longues se partagent les cœurs : l'erreur montrée reste la première du source, à chaque fois
    let deux = TIMSORTED.replace("{ m = pop s fusionne(v, &mut t, &g, &m, &b) }", "{ m = pop s }").replace("j = j - 1 v[o] = t[j]", "j = j - 1");
    assert_eq!(TIMSORTED.lines().zip(deux.lines()).filter(|(a, b)| a != b).count(), 2, "les deux sabotages doivent avoir eu lieu");
    let premiere = 1 + TIMSORTED[..TIMSORTED.find("while encore == 1").unwrap()].matches('\n').count();
    for _ in 0..5 { refuse(&[("p.last", "using biblio.timsorted func main() { val v = [2, 1] trie(&mut v) }"), ("biblio/timsorted.last", &deux)], &format!("dans biblio/timsorted.last, ligne {premiere},")) }
}
