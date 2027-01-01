// Une série de tests par limite levée. Chaque programme accepté tourne deux fois : dans la machine témoin,
// qui contrôle chaque accès, puis en code machine ; les deux sorties doivent être identiques.
use super::{Mode, lancer, lecture::{Lexer, MARGE, debut}, tests::{accepte, ko, ok, refuse}};

#[test]
fn lexer_simd() {
    // mots, blancs, commentaires et textes à cheval sur les blocs de 64 octets, à tous les décalages
    for n in 0..140 {
        let (b, m) = (" ".repeat(n), "a".repeat(n + 1));
        accepte(&format!("{b}func main() {{ val {m} = 12 #{m} }}\n write {m}, \"{m}\" }}"), &["12", &m]);
        accepte(&format!("func main() {{{b}val x_9é={b}1\nwrite x_9é>=1 and {b}x_9é!=2 }}"), &["true"]);
    }
    refuse(&format!("func main() {{ {} write 1 @ }}", " ".repeat(70)), "`@` trouvé");
    refuse(&format!("func main() {{ write 1 {}", "\n".repeat(200)), "bloc jamais fermé");
}

// Le même découpage, un octet après l'autre, comme le faisait le lexer d'origine.
fn mots_un_a_un(src: &str) -> Vec<&str> { let mut v = vec![]; un_a_un(src, |m| v.push(m)); v }
fn compte_un_a_un(src: &str) -> (usize, u64) { let (mut n, mut c) = (0, 0u64); un_a_un(src, |m| { n += 1; let a = m.as_ptr() as usize - src.as_ptr() as usize; c = c.wrapping_add(debut(src.as_bytes(), a, a + m.len())) }); (n, c) }
fn un_a_un<'a>(src: &'a str, mut mot: impl FnMut(&'a str)) {
    let (s, mut i) = (src.as_bytes(), 0);
    let du_mot = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 128;
    loop {
        while matches!(s[i], b' ' | b'\n' | b'\r' | b'\t' | b'#') { if s[i] == b'#' { while !matches!(s[i], b'\n' | 0) { i += 1 } } else { i += 1 } }
        let a = i;
        match s[i] {
            0 => return,
            c if du_mot(c) => while du_mot(s[i]) { i += 1 },
            b'"' => { let mut j = i + 1; while !matches!(s[j], b'"' | b'\n' | 0) { j += if s[j] == b'\\' && s[j + 1] != 0 { 2 } else { 1 } } i = if s[j] == b'"' { j + 1 } else { i + 1 } }
            c => i += if matches!(c, b'<' | b'>' | b'=' | b'!') && s[i + 1] == b'=' || c == b'.' && s[i + 1] == b'.' { 2 } else { 1 },
        }
        mot(&src[a..i]);
    }
}
fn source_au_hasard(graine: u64, n: usize) -> String { // fini par la marge attendue
    let (mut x, mut s) = (graine | 1, String::new());
    let mut de = |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 9) as usize % n };
    for _ in 0..n {
        match de(9) {
            0 | 1 => s += &"mot_é9"[..[1, 2, 3, 4, 6, 7][de(6)]].repeat(1 + de(3) * de(30)), 2 | 3 => s += &" \n\t\r"[de(4)..][..1].repeat(1 + de(3) * de(40)),
            4 => s += ["<=", ">=", "==", "!=", "..", "<", "=", "!", "."][de(9)], 5 => s += ["(", "}", "^", "&", ",", "@", ":", "-"][de(8)], 6 => s += &format!("#{}\n", "é \"x# ".repeat(de(12))),
            7 => s += &format!("\"{}\"", ["a", "# ", "\\\"", "\\n", "é"][de(5)].repeat(de(40))), _ => s += ["\"", "\\", "42", "#"][de(4)],
        }
    }
    s + &"\0".repeat(MARGE)
}

#[test]
fn lexer_simd_identique() { // mêmes mots que l'autre, sur des sources quelconques, même absurdes
    for g in 1..4000 { let s = source_au_hasard(g * 0x9E37_79B9, 60); assert_eq!(Lexer::tous(&s), mots_un_a_un(&s), "{s:?}") }
    // un long texte plein de `=` : ce qui le suit ne doit rien garder du bloc où il a commencé
    for p in 0..64 { for n in 60..200 { let s = format!("{}\"{}\"==x{}", " ".repeat(p), "=".repeat(n), "\0".repeat(MARGE)); assert_eq!(Lexer::tous(&s), mots_un_a_un(&s), "{s:?}") } }
    let demo = include_str!("demo.jnv").to_string() + &"\0".repeat(MARGE);
    assert_eq!(Lexer::tous(&demo), mots_un_a_un(&demo));
}

#[test]
#[ignore = "mesure : ./tests.exe vitesse_du_lexer --ignored --nocapture"]
fn vitesse_du_lexer() {
    let src = match std::env::var("SOURCE") { Ok(f) => std::fs::read_to_string(f).unwrap(), _ => include_str!("demo.jnv").repeat(3000) } + &"\0".repeat(MARGE);
    let mesure = |f: &dyn Fn() -> (usize, u64)| (0..25).map(|_| { let t = std::time::Instant::now(); let n = std::hint::black_box(f()); (t.elapsed(), n) }).min().unwrap();
    let (simd, un) = (mesure(&|| Lexer::compte(&src)), mesure(&|| compte_un_a_un(&src)));
    assert_eq!(simd.1, un.1);
    let debit = |t: std::time::Duration| src.len() as f64 / 1e6 / t.as_secs_f64();
    eprintln!("{} Mo, {} mots : SIMD {:?} ({:.0} Mo/s), octet par octet {:?} ({:.0} Mo/s)", src.len() / 1_000_000, simd.1.0, simd.0, debit(simd.0), un.0, debit(un.0));
}

#[test]
fn preuves_non_lineaires() {
    accepte("require 0 <= a^ and a^ <= 1000 and 0 <= b^ and b^ <= 1000 ensure 0 <= r^ and r^ <= 1000000 func f(a: &int, b: &int, r: &mut int) { r^ = a^ * b^ } func main() { val r = 0 f(&20, &30, &mut r) write r }", &["600"]);
    accepte("require -99 < a^ and a^ < 99 and -99 < b^ and b^ < 99 ensure (a^ + b^) * (a^ + b^) == a^ * a^ + 2 * a^ * b^ + b^ * b^ ensure a^ * a^ >= 0 func f(a: &int, b: &int) { } func main() { }", &[]);
    refuse("require -99 < a^ and a^ < 99 and -99 < b^ and b^ < 99 ensure (a^ + b^) * (a^ + b^) == a^ * a^ + a^ * b^ + b^ * b^ func f(a: &int, b: &int) { } func main() { }", "ensure");
    refuse("ensure a^ * b^ >= 0 func f(a: &int, b: &int) { } func main() { }", "ensure");
    // une égalité connue se reporte dans les produits
    accepte("require a^ == b^ + 1 ensure a^ * a^ == b^ * b^ + 2 * b^ + 1 func f(a: &int, b: &int) { } func main() { }", &[]);
    // division par une variable : x == q * y + r
    accepte("require x^ >= 0 and y^ > 0 ensure x^ == q^ * y^ + r^ and 0 <= r^ and r^ < y^ func f(x: &int, y: &int, q: &mut int, r: &mut int) { q^ = x^ / y^ r^ = x^ % y^ }
             func main() { val q = 0 val r = 0 f(&17, &5, &mut q, &mut r) write q, \" \", r }", &["3 2"]);
    // somme de Gauss
    accepte("require 0 <= n^ and n^ <= 1000000 ensure 2 * s^ == n^ * (n^ + 1) func somme(n: &int, s: &mut int) { val i = 0 s^ = 0 keep 0 <= i and i <= n^ and 2 * s^ == i * (i + 1) while i < n^ { i = i + 1 s^ = s^ + i } }
             func main() { val s = 0 somme(&100, &mut s) write s }", &["5050"]);
}

#[test]
fn contenu_des_vec() {
    ok("val v = [7; 3] v[1] = 4 write 1 / (v[1] - 3), 10 / v[0]", &["1", "1"]);
    ko("val v = [7; 3] v[1] = 4 write 1 / (v[1] - 4)", "diviseur");
    ko("val v = [7; 3] v[1] = 0 write 1 / v[1]", "diviseur");
    // l'indice écrit est inconnu : la case lue a pu changer
    refuse("require 0 <= i^ and i^ < v.len and v.len == 3 write func f(v: &mut vec int, i: &int) { v[0] = 1 v[i^] = 0 write 1 / v[0] } func main() { }", "diviseur");
    accepte("require 0 < i^ and i^ < v.len and v.len == 3 ensure v.len == 3 write func f(v: &mut vec int, i: &int) { v[0] = 1 v[i^] = 0 write 1 / v[0] } func main() { val v = [5; 3] f(&mut v, &2) write v[0], v[1], v[2] }", &["1", "1", "5", "0"]);
    // `all` : dans un contrat, un invariant, et chez l'appelant
    let carres = "require v.len <= 1000000 ensure v.len == old v.len ensure all k in 0..v.len: v[k] == k * k func carres(v: &mut vec int)
        { val i = 0 keep 0 <= i and i <= v.len and v.len == old v.len keep all k in 0..i: v[k] == k * k while i < v.len { v[i] = i * i i = i + 1 } }\n";
    accepte(&format!("{carres}func main() {{ val v = [0; 9] carres(&mut v) write v[8], 1 / (v[5] - 24) }}"), &["64", "1"]);
    refuse(&format!("{carres}func main() {{ val v = [0; 9] carres(&mut v) write 1 / (v[5] - 25) }}"), "diviseur");
    refuse(&(carres.replace("v[i] = i * i", "v[i] = i") + "func main() { }"), "après un tour de boucle");
    refuse(&(carres.replace("k in 0..v.len: v[k] == k * k", "k in 0..v.len: v[k] == k") + "func main() { }"), "ensure");
    // sans invariant sur le contenu, la boucle l'oublie
    refuse("ensure all k in 0..v.len: v[k] == 0 func z(v: &mut vec int) { val i = 0 keep 0 <= i while i < v.len { v[i] = 0 i = i + 1 } } func main() { }", "ensure");
    // recherche : l'absence est prouvée
    accepte("ensure -1 <= ou^ and ou^ < v.len ensure ou^ == -1 or v[ou^] == x^ ensure ou^ != -1 or (all k in 0..v.len: v[k] != x^) func cherche(v: &vec int, x: &int, ou: &mut int)
             { val i = 0 keep 0 <= i and i <= v.len keep all k in 0..i: v[k] != x^ while i < v.len { if v[i] == x^ { ou^ = i ret } i = i + 1 } ou^ = -1 }
             func main() { val v = [3, 8, 5] val o = 0 cherche(&v, &8, &mut o) write o cherche(&v, &9, &mut o) write o }", &["1", "-1"]);
    accepte("require 0 <= i^ and i^ < v.len and 0 <= j^ and j^ < v.len ensure v.len == old v.len and v[i^] == old v[j^] and v[j^] == old v[i^] func echange(v: &mut vec int, i: &int, j: &int) { swap v[i^], v[j^] }
             func main() { val v = [1, 2, 3] echange(&mut v, &0, &2) write v[0], v[1], v[2] echange(&mut v, &1, &1) write v[1] }", &["3", "2", "1", "2"]);
    ok("val v = [true; 2] v[1] = false if v[0] and not v[1] { write 1 } else { write 1 / 0 }", &["1"]);
    // le contrat d'une fonction ne dit rien du contenu : on ne sait plus rien
    refuse("ensure v.len == old v.len func f(v: &mut vec int) { } func main() { val v = [1; 2] f(&mut v) write 1 / v[0] }", "diviseur");
    // écriture à travers un emprunt d'élément
    ok("val v = [1, 2] val r = &mut v[0] r^ = 5 write 1 / (v[0] - 4)", &["1"]);
    ok("val v = [1, 2] val r = &mut v r[0] = 5 write 1 / (v[0] - 4)", &["1"]);
    ok("val v = [1, 2] if v[0] == 1 { v[1] = 3 } else { v[1] = 4 } write 1 / v[1], v[1]", &["0", "3"]);
}

#[test]
fn terminaison() {
    ok("val i = 0 while i < 3 { i = i + 1 } while i > 0 { i = i - 1 } write i", &["0"]);
    ok("val i = 0 keep 0 <= i and i <= 6 and i % 2 == 0 while i != 6 { i = i + 2 } write i", &["6"]);
    ko("val i = 0 while i < 3 { write i }", "la boucle se termine");
    ko("val i = 0 while i < 3 { i = i - 1 }", "64 bits");
    ko("val i = 0 while i < 3 { if i == 1 { i = 0 } else { i = i + 1 } }", "la boucle se termine");
    ko("while true { }", "la boucle se termine");
    ok("val i = 5 keep i >= 0 down i while true { if i == 0 { ret } write i i = i - 1 }", &["54321"]);
    ko("val i = 5 keep i >= 0 while true { if i == 0 { ret } i = i - 1 }", "ajouter `down`");
    ko("val i = 5 down 3 while i > 0 { i = i - 1 }", "la boucle se termine");
    ko("val i = 5 down i while i > -9 { i = i - 1 }", "la boucle se termine"); // `down` deviendrait négatif
    ok("val a = 9 val b = 4 keep 0 <= a and a <= 9 and 0 <= b and b <= 4 down 2 * a + b while a + b > 0 { if a > 0 { a = a - 1 b = 1 } else { b = b - 1 } } write a, b", &["0", "0"]);
    // récursion : la mesure doit baisser à chaque appel
    let fact = "down n^ require 0 <= n^ and n^ <= 20 func fact(n: &int, r: &mut int) { r^ = 1 if n^ > 1 { val s = 0 fact(&(n^ - 1), &mut s) if -99999999 < s and s < 99999999 { r^ = n^ * s } } }\n";
    accepte(&format!("{fact}func main() {{ val r = 0 fact(&5, &mut r) write r }}"), &["120"]);
    refuse(&format!("{}func main() {{ }}", fact.replace("down n^ ", "")), "donner une mesure avec `down`");
    refuse(&format!("{}func main() {{ }}", fact.replace("n^ - 1", "n^")), "la récursion se termine");
    refuse("down n^ func a(n: &int) { b(n) } down n^ func b(n: &int) { a(n) } func main() { }", "la récursion se termine");
    accepte("down n^ require n^ >= 0 func pair(n: &int, r: &mut bool) { if n^ == 0 { r^ = true } else { impair(&(n^ - 1), r) } }
             down n^ require n^ >= 0 func impair(n: &int, r: &mut bool) { if n^ == 0 { r^ = false } else { pair(&(n^ - 1), r) } }
             func main() { val r = false pair(&10, &mut r) write r }", &["true"]);
}

#[test]
fn debordements_prouves() {
    ko("val x = 9223372036854775807 write x + 1", "`+` tient sur 64 bits");
    ko("val x = minint write -x", "`-` tient sur 64 bits");
    ko("val x = minint write x / -1", "`/` tient sur 64 bits");
    ok("write maxint, \" \", minint, \" \", minint + 1 + (maxint - 1)", &["9223372036854775807 -9223372036854775808 -1"]);
    refuse("func f(a: &int, r: &mut int) { r^ = a^ + 1 } func main() { }", "64 bits");
    accepte("require a^ < maxint func f(a: &int, r: &mut int) { r^ = a^ + 1 } func main() { val r = 0 f(&4, &mut r) write r }", &["5"]);
    accepte("func f(a: &int, r: &mut int) { if a^ < maxint { r^ = a^ + 1 } } func main() { val r = 0 f(&maxint, &mut r) write r }", &["0"]);
    refuse("func f(a: &int, b: &int, r: &mut int) { r^ = a^ * b^ } func main() { }", "`*` tient sur 64 bits");
    accepte("require 0 <= a^ and a^ <= b^ ensure a^ <= m^ and m^ <= b^ func milieu(a: &int, b: &int, m: &mut int) { m^ = a^ + (b^ - a^) / 2 } func main() { val m = 0 milieu(&(maxint - 2), &maxint, &mut m) write maxint - m }", &["1"]);
    refuse("require 0 <= a^ and a^ <= b^ func milieu(a: &int, b: &int, m: &mut int) { m^ = (a^ + b^) / 2 } func main() { }", "64 bits"); // le bug célèbre
}

#[test]
fn references_rangees() {
    ok("val x = 5 val b = box &x write b^^, x", &["5", "5"]);
    ok("val x = 1 val y = 2 val v = [&x, &y, &x] write v[0]^ + v[1]^ + v[2]^", &["4"]);
    ko("val x = 5 val b = box &x x = 6 write b^^", "encore empruntée par `b`");
    ok("val x = 5 val b = box &x write b^^ x = 6 write x", &["5", "6"]);
    ko("val a = 0 val b = box &a { val x = 1 b^ = &x } write b^^", "ne vit pas assez longtemps");
    ko("val a = 0 val v = [&a] { val x = 1 push v, &x } write v.len", "ne vit pas assez longtemps");
    ko("val a = 0 val b = box &a val c = b a = 1 write c^^", "encore empruntée par `c`"); // le prêt suit le déplacement
    ko("val x = 1 val b = box &mut x", "`&mut` ne se range");
    ko("val x = 1 val b = box &x val r = &mut b", "`&mut`");
    accepte("write func f(b: &box &int) { write b^^^ } func main() { val x = 3 val b = box &x f(&b) }", &["3"]);
    accepte("type Vue { v: &vec int, i: int } require 0 <= a.i and a.i < a.v.len write func lit(a: &Vue) { write a.v[a.i] } func main() { val v = [4, 5] val a = Vue(&v, 1) lit(&a) }", &["5"]);
    refuse("type Vue { v: &vec int, i: int } func main() { val v = [4, 5] val a = Vue(&v, 1) val w = v write a.i }", "encore empruntée par `a`");
    refuse("type P { r: &int, x: int } func main() { val z = 0 val p = P(&z, 1) p.r = &p.x }", "elle-même");
}

#[test]
fn textes() {
    ok("val t = \"été\" write t, t.len", &["été", "5"]);
    ok("val t = \"a\" append t, \"b\", 12, \" \", true write t, \"|\", t.len", &["ab12 true|9"]);
    ok("val t = \"abc\" val u = clone t append u, t write u, t == u, t == \"abc\", t != u", &["abcabc", "false", "true", "true"]);
    ok("val t = \"abc\" if t.len == 3 { write t[0], t[2] } val v = [clone t, t] write v[1], v[0].len", &["97", "99", "abc", "3"]);
    ko("val t = \"abc\" write t[3]", "indice dans les bornes");
    ko("val t = \"abc\" val u = t write t", "a été déplacée");
    ko("val t = \"abc\" t[0] = 1", "ne se modifie que par `append`");
    ko("val t = \"abc\" append t, t", "déjà empruntée");
    ko("val t = \"abc\" val u = t + t", "opérandes incompatibles");
    accepte("ensure r.len >= old r.len func salue(nom: &text, r: &mut text) { append r, \"bonjour \", nom } func main() { val r = \"\" salue(&\"Rion\", &mut r) salue(&\"Lilia\", &mut r) write r }", &["bonjour Rionbonjour Lilia"]);
    ok("val t = \"\" val i = 0 while i < 1000 { append t, i % 10 i = i + 1 } write t.len", &["1000"]);
}

#[test]
fn structures() {
    let p = "type Point { x: int, y: int }\n";
    accepte(&format!("{p}func main() {{ val p = Point(1, 2) p.x = p.x + 10 val q = p write q.x, \" \", q.y }}"), &["11 2"]);
    refuse(&format!("{p}func main() {{ val p = Point(1, 2) val q = p write p.x }}"), "a été déplacée");
    accepte(&format!("{p}require 0 <= p.y and p.y < 100 and 0 <= n^ and n^ < 100 ensure p.y == old p.y + n^ and p.x == old p.x func monte(p: &mut Point, n: &int) {{ p.y = p.y + n^ }}
             func main() {{ val p = Point(1, 2) monte(&mut p, &5) write 1 / (p.y - 6), p.x }}"), &["1", "1"]);
    refuse(&format!("{p}ensure p.x == old p.x func monte(p: &mut Point) {{ p.x = 1 }} func main() {{ }}"), "ensure");
    refuse(&format!("{p}func main() {{ val p = Point(1) }}"), "attend 2 valeur(s)");
    refuse(&format!("{p}func main() {{ val p = Point(1, true) }}"), "champ `y` de mauvais type");
    refuse(&format!("{p}func main() {{ val p = Point(1, 2) write p.z }}"), "pas de champ `z`");
    refuse("func f(p: &Point) { } func main() { }", "type inconnu `Point`");
    // structures imbriquées, sur le tas, clonées, libérées
    accepte("type Point { x: int, y: int } type Forme { nom: text, coins: vec Point, aire: box int }
             func main() { val f = Forme(\"carré\", [Point(0, 0), Point(3, 4)], box 12) push f.coins, Point(5, 6) val g = clone f f.coins[1].y = 9
             write g.nom, g.coins.len, g.aire^ if g.coins.len > 1 { write g.coins[1].y } if f.coins.len > 1 { write f.coins[1].y } f.nom = \"x\" write f.nom }", &["carré312", "4", "9", "x"]);
    // un type récursif passe par un `vec` ; sans lui, il serait impossible à construire
    accepte("type Arbre { v: int, fils: vec Arbre }
             down prof^ require prof^ >= 0 func compte(a: &Arbre, prof: &int, n: &mut int) { if n^ < 1000 { n^ = n^ + 1 } if prof^ > 0 { val i = 0 keep 0 <= i while i < a.fils.len { compte(&a.fils[i], &(prof^ - 1), n) i = i + 1 } } }
             func main() { val a = Arbre(1, [Arbre(2, vec Arbre), Arbre(3, [Arbre(4, vec Arbre)])]) val n = 0 compte(&a, &9, &mut n) write n }", &["4"]);
    refuse("type A { a: A } func main() { }", "taille infinie");
    refuse("type A { a: box A } func main() { }", "jamais être construite");
    refuse("type A { a: vec rc refcell A } func main() { }", "cycle");
    refuse("type A { x: int } type A { y: int } func main() { }", "déjà défini");
}

#[test]
fn generiques() {
    let e = "ensure a^ == old b^ and b^ == old a^ func echange[T](a: &mut T, b: &mut T) { swap a^, b^ }\n";
    accepte(&format!("{e}func main() {{ val x = 1 val y = 2 echange(&mut x, &mut y) write x, y, 1 / (x - y) val t = \"a\" val u = \"b\" echange(&mut t, &mut u) write t, u }}"), &["2", "1", "1", "b", "a"]);
    refuse(&format!("{e}func main() {{ val x = 1 val t = \"a\" echange(&mut x, &mut t) }}"), "mauvais type");
    refuse("ensure a^ == old b^ func f[T](a: &mut T, b: &mut T) { } func main() { }", "ensure");
    refuse("write func f[T](a: &T) { write a^ + 1 } func main() { }", "opérandes incompatibles");
    refuse("func f[T](a: &T) { val b = a^ } func main() { }", "déplacer hors");
    refuse("func f[T](a: &T) { val b = clone a^ } func main() { }", "`clone`");
    accepte("type Paire[A, B] { a: A, b: B } func premier[A, B](p: &Paire[A, B], n: &mut int) { n^ = 1 } func main() { val p = Paire(1, \"deux\") val q = Paire(true, Paire(3, 4)) write p.a, p.b, q.a, q.b.b val n = 0 premier(&q, &mut n) write n }", &["1deuxtrue4", "1"]);
    refuse("type Paire[A, B] { a: A, b: B } func f(p: &Paire[int]) { } func main() { }", "attend 2 type(s)");
    // une pile générique
    accepte("type Pile[T] { v: vec T } require p.v.len > 0 ensure p.v.len == old p.v.len and x^ == old p.v[p.v.len - 1] func echange_haut[T](p: &mut Pile[T], x: &mut T) { swap p.v[p.v.len - 1], x^ }
             func main() { val p = Pile([1, 2]) val x = 7 echange_haut(&mut p, &mut x) write x, p.v[1], 1 / (x - 1) val q = Pile([\"a\"]) val t = \"b\" echange_haut(&mut q, &mut t) write t, q.v[0] }", &["271", "ab"]);
    accepte("ensure n^ == v.len func taille[T](v: &vec T, n: &mut int) { n^ = v.len } func main() { val n = 0 taille(&[1, 2, 3], &mut n) write n taille(&[\"a\"], &mut n) write n }", &["3", "1"]);
    refuse("func f[T](n: &int) { } func main() { f(&1) }", "type `T` impossible à deviner");
}

#[test]
fn vec_de_tout() {
    ok("val v = vec int push v, 4 push v, 5 write v[0], v[1], v.len val x = pop v write x, v.len", &["4", "5", "2", "5", "1"]);
    ko("val v = vec int val x = pop v", "`vec` non vide");
    ok("val v = [[1, 2], [3]] push v[1], 9 val l = &v[1] if l.len > 1 { write l[1] } write v.len", &["9", "2"]);
    ok("val v = [box 1, box 2] val b = box 7 swap v[0], b write v[0]^, b^", &["7", "1"]);
    ko("val v = [box 1] val b = v[0]", "déplacer hors");
    ko("val v = [box 1; 3]", "se copie pas");
    ko("val v = [1, true]", "même type");
    ko("val v = [1, 2] val r = &v[0] push v, 3 write r^", "encore empruntée par `r`");
    ok("val v = vec text val i = 0 while i < 50 { push v, \"x\" i = i + 1 } if v.len > 0 { val t = pop v write t } write v.len", &["x", "49"]);
}

#[test]
fn refcell_et_mutex() {
    ok("val c = refcell 5 lock x = c { if x^ < 100 { x^ = x^ + 1 } } lock x = c { write x^ }", &["6"]);
    ok("val a = rc refcell [1, 2] val b = clone a lock v = b { push v, 3 } lock v = a { write v.len }", &["3"]);
    ko("val c = refcell 5 lock x = c { lock y = c { } }", "déjà sous un `lock`");
    refuse("func g(c: &refcell int) { lock x = c { } } func f(c: &refcell int) { g(c) } func main() { val c = refcell 1 lock x = c { f(&c) } }", "déjà sous un `lock`");
    ko("val c = refcell 5 val z = 0 val r = &mut z lock x = c { r = x } write r^", "ne vit pas assez longtemps"); // rien ne sort du verrou
    ko("val c = refcell 5 lock x = c { write 1 / x^ }", "diviseur"); // contenu inconnu
    ko("val c = refcell 5 lock x = c { val d = c }", "encore empruntée");
    ko("val c = refcell 5 write c^", "se prend avec `lock x");
    ko("val c = 5 lock x = c { }", "`lock` ouvre un");
    ok("val c = refcell \"a\" while true { lock x = c { append x, \"b\" ret } }", &[]);
}

#[test]
fn threads() {
    let aj = "require 0 <= n^ and n^ <= 5000 func ajoute(m: &mutex int, n: &int) { val i = 0 while i < n^ { lock x = m { if x^ < maxint { x^ = x^ + 1 } } i = i + 1 } }\n";
    accepte(&format!("{aj}func main() {{ val m = mutex 0 par {{ ajoute(&m, &3000) ajoute(&m, &2000) ajoute(&m, &1000) }} lock x = m {{ write x^ }} }}"), &["6000"]);
    accepte("func plus(m: &arc mutex int) { lock x = m { if x^ < 9 { x^ = x^ + 1 } } } func main() { val a = arc mutex 0 val b = clone a par { plus(&a) plus(&b) } lock x = a { write x^ } }", &["2"]);
    // assez long pour que les threads se disputent vraiment le verrou
    let src = format!("{}func main() {{ val m = mutex 0 par {{ ajoute(&m, &400000) ajoute(&m, &400000) ajoute(&m, &400000) }} lock x = m {{ write x^ }} }}", aj.replace("5000", "400000"));
    assert_eq!(String::from_utf8_lossy(&lancer(&src, &[Mode::Machine], false).unwrap().sortie), "1200000");
    // chaque thread écrit dans sa propre variable : les contrats valent après le bloc
    let car = "require 0 <= a^ and a^ <= 1000 ensure r^ == a^ * a^ func carre(a: &int, r: &mut int) { r^ = a^ * a^ }\n";
    accepte(&format!("{car}func main() {{ val a = 0 val b = 0 par {{ carre(&5, &mut a) carre(&6, &mut b) }} write 1 / (a + b - 60) }}"), &["1"]);
    refuse(&format!("{car}func main() {{ val a = 0 par {{ carre(&5, &mut a) carre(&6, &mut a) }} }}"), "déjà empruntée");
    refuse(&format!("{car}func main() {{ val a = 1 val b = 0 par {{ carre(&5, &mut a) carre(&a, &mut b) }} }}"), "déjà empruntée");
    refuse(&format!("{car}func main() {{ val a = 1 par {{ carre(&5, &mut a) carre(&2000, &mut a) }} }}"), "déjà empruntée");
    for t in ["rc int", "cell int", "refcell int"] { refuse(&format!("func f(a: &{t}) {{ }} func main() {{ val a = {} 1 par {{ f(&a) }} }}", &t[..t.len() - 4]), "entre threads") }
    refuse("func f[T](a: &T) { par { g(a) } } func g[T](a: &T) { } func main() { }", "entre threads");
    refuse("func main() { par { write 1 } }", "nom attendu");
    // un verrou à la fois : aucun interblocage possible
    refuse("func f(a: &mutex int, b: &mutex int) { lock x = a { lock y = b { } } } func main() { }", "déjà sous un `lock`");
}

#[test]
fn code_machine() {
    // plus d'arguments que de registres, expressions profondes, divisions négatives, grosses structures
    accepte("func f(a: &int, b: &int, c: &int, d: &int, e: &int, g: &int, h: &int, i: &int, r: &mut int) { r^ = a^ / 9 + b^ / 9 - c^ / 9 + d^ / 9 - e^ / 9 + g^ / 9 - h^ / 9 + i^ % 8 }
             func main() { val r = 0 f(&9, &18, &-27, &36, &45, &56, &-65, &-9, &mut r) write r }", &["17"]);
    let mut e = "x".to_string();
    for k in 0..40 { e = format!("({k} + ({e} - (x - {k})))") }
    ok(&format!("val x = 3 write {e}"), &["1443"]);
    ok("val i = -9 while i < 10 { write i / 4, i % 4, i / -3, i % 3, \" \" i = i + 3 }", &["-2-130 -1-220 0-310 0000 03-10 12-20 21-30 "]);
    let champs: Vec<_> = (0..700).map(|k| format!("c{k}: int")).collect();
    let vals: Vec<_> = (0..700).map(|k| k.to_string()).collect();
    accepte(&format!("type Gros {{ {} }} func main() {{ val g = Gros({}) val h = g val b = box h write b.c0, b.c699 }}", champs.join(", "), vals.join(", ")), &["0", "699"]);
    ok("val a = true val b = false write a and b or not b, a == (b or a and not b), (a and b) == b", &["true", "true", "true"]);
}

// Ce que le prouveur ne doit surtout pas croire : chaque cas ci-dessous est faux pour certaines valeurs.
#[test]
fn preuves_trop_belles() {
    let faux = "`vec`"; // le `[0; -1]` qui suit serait alors atteint
    let f = |exige: &str, args: &str, corps: &str| refuse(&format!("require {exige} func f({args}) {{ {corps} }} func main() {{ }}"), faux);
    let vide = "{ val z = [0; -1] }";
    let (args, deux) = ("v: &mut vec int, i: &int, j: &int", "0 <= i^ and i^ < v.len and 0 <= j^ and j^ < v.len");
    f(deux, args, &format!("if v[i^] != v[j^] {vide}"));                                  // deux cases quelconques diffèrent
    f(&format!("{deux} and i^ < j^"), args, &format!("v[j^] = 7 if v[i^] == 3 {vide}"));  // écrire à droite ne change rien à gauche
    f(&format!("{deux} and j^ < i^"), args, &format!("v[j^] = 7 if v[i^] == 3 {vide}"));  // ni l'inverse
    f("0 <= x^ and x^ <= 1000", "x: &int", &format!("if x^ * x^ < 2 * x^ {vide}"));       // faux pour x = 1
    f("0 <= x^ and x^ <= 10", "x: &int", &format!("if 3 * x^ / 2 != x^ {vide}"));         // faux pour x = 2
    f("true", "x: &int", &format!("val t = \"\" append t, x^ if t.len > 1 {vide}"));      // un nombre prend jusqu'à 20 caractères
    ko(&format!("val a = 0 val b = 0 val i = 0 keep 0 <= i and 0 <= a and a <= i while i < 3 {{ if b == 1 {vide} b = a a = a + 1 i = i + 1 }}"), faux); // vrai au troisième tour seulement
}

#[test]
fn preuves_entieres() { // ce qui n'est vrai que pour des entiers, ou demande de multiplier deux inégalités
    accepte("require 0 <= a^ and a^ <= 9 and 0 <= b^ and b^ <= 9 func f(a: &int, b: &int) { if 3 * a^ - 3 * b^ >= 1 and 3 * a^ - 3 * b^ <= 2 { val z = [0; -1] } } func main() { f(&5, &4) }", &[]);
    accepte("require 0 <= a^ and a^ <= 1000 and 1 <= b^ and b^ <= 1000 ensure a^ * b^ >= a^ func f(a: &int, b: &int) { } func main() { f(&5, &4) }", &[]);
    accepte("require 0 <= a^ and a^ <= b^ and b^ <= 1000 and 0 <= c^ and c^ <= 1000 ensure a^ * c^ <= b^ * c^ func f(a: &int, b: &int, c: &int) { } func main() { f(&5, &6, &4) }", &[]);
}

#[test]
fn copies_et_verrous() {
    // cloner ce qui contient un `rc` ou un `arc` compte une part de plus, à toute profondeur
    accepte("type N { r: rc int, a: arc int } func main() { val x = N(rc 3, arc 4) { val y = clone x write y.r^ } val v = [clone x, x] val w = clone v write w[0].r^ + v[1].r^, w[1].a^ }", &["3", "6", "4"]);
    refuse("type L { n: int, suite: vec L } func main() { val l = L(1, [L(2, vec L)]) swap l, l.suite[0] }", "chevauchent");
    accepte("type L { n: int, suite: vec L } func main() { val l = L(1, [L(2, vec L), L(3, vec L)]) swap l.suite[0], l.suite[1] write l.suite[0].n }", &["3"]);
    // quitter une fonction au milieu d'un `lock` rend le verrou
    accepte("func f(m: &mutex int, r: &refcell int) { lock x = m { x^ = 5 ret } } func g(r: &refcell int) { lock x = r { x^ = 6 ret } }
             func main() { val m = mutex 1 val r = refcell 2 f(&m, &r) f(&m, &r) g(&r) g(&r) lock x = m { write x^ } lock x = r { write x^ } }", &["5", "6"]);
    // une valeur en attente survit à la comparaison de textes, qui est un appel
    ok("val a = true val s = \"ab\" val t = \"ab\" write a == (s == t), (a == (s == \"x\")) == (t == \"y\"), (1 < 2) == (a == (s != t))", &["true", "true", "false"]);
}

#[test]
fn grande_pile() {
    // un cadre de plus d'un mégaoctet, sur un fil neuf : la pile grandit page par page
    let suite = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(", ");
    let vals = (0..40).map(|k| format!("val v{k} = clone a ")).collect::<String>();
    let src = format!("type A {{ {} }} func f(r: &mut int) {{ val a = A({}) {vals} r^ = v39.c0 + v0.c3999 }} func main() {{ val r = 0 par {{ f(&mut r) }} write r }}",
        suite(4000, &|k| format!("c{k}: int")), suite(4000, &|k| k.to_string()));
    accepte(&src, &["3999"]);
    // une récursion trop profonde s'arrête avec un message, sans planter
    let src = "require n^ >= 0 down n^ func f(n: &int) { val a = n^ if a > 0 { f(&(a - 1)) a = 0 } } func main() { f(&1000000000) }";
    match lancer(src, &[Mode::Machine], false) { Err(m) => assert!(m.contains("pile épuisée"), "{m}"), Ok(_) => panic!("un milliard d'appels ne tient pas dans la pile") }
}

#[test]
fn soi_meme() { // une valeur qui garderait une référence vers elle-même ne serait plus suivie
    let n = |c: &str| format!("type N {{ s: vec &N }} func main() {{ val a = N(vec &N) val b = N([&a]) {c} }}");
    for c in ["swap a, b", "swap b, a", "swap a.s, b.s", "a = b", "push a.s, b.s[0]"] { refuse(&n(&format!("{c} val x = a.s[0] val z = a write x^.s.len")), "s'emprunter elle-même") }
    refuse(&n("swap a, b write b.s.len"), "encore empruntée par `b`");
    accepte("type N { s: vec &N } func main() { val o = N(vec &N) val a = N(vec &N) val b = N([&o]) swap a, b write a.s.len, b.s.len, a.s[0]^.s.len }", &["1", "0", "0"]);
    refuse("type N { s: vec &N } func main() { val o = N(vec &N) val a = N(vec &N) val b = N([&o]) swap a, b val z = o write a.s.len }", "encore empruntée par `a`"); // l'emprunt a changé de main
}

#[test]
fn regles_du_lecteur() {
    let r = |src: &str, motif: &str| refuse(&format!("{src} func main() {{ }}"), motif);
    r("type Q[T] { c: refcell T } func f(q: &Q[&int]) { }", "sur un type qui contient une référence");
    r(&format!("type D[T] {{ a: T, b: T }} func f(x: &{}int{}) {{ }}", "D[".repeat(17), "]".repeat(17)), "type trop gros");
    r(&format!("type A {{ {} }} type B {{ {} }}", vec!["int"; 200].iter().enumerate().map(|(k, t)| format!("c{k}: {t}")).collect::<Vec<_>>().join(", "), (0..200).map(|k| format!("c{k}: A")).collect::<Vec<_>>().join(", ")), "type trop gros");
    r("type A { x: int, x: int }", "le champ `x` est déjà défini");
    r("type A[T] { n: vec A[vec T] }", "suite sans fin de types");
    r("func f(x: &&mut int) { }", "ne se range nulle part");
    r("func f(x: &vec &mut int) { }", "ne se range nulle part");
    ko("val v = [1] push v, true", "`bool` dans un `vec int`");
    ko("val a = 1 val b = true swap a, b", "types différents de part et d'autre de `swap`");
    ko("val a = 1 a = true", "types différents de part et d'autre de `=`");
    r("type P { x: int } require P(1).x == a^ func f(a: &int) { }", "un contrat ne peut ni allouer");
    r("require old a^ > 0 func f(a: &int) { }", "`old` n'existe que dans `ensure`");
    ko("val v = [1] if all k in 0..1: v[k] == 1 { }", "`all` n'existe que dans les contrats");
    ko("val b = true val c = -b", "opérandes incompatibles avec `-`");
    ko("val v = []", "liste vide");
}

// Le code machine garde en registre ce que montre une référence, passe des valeurs au lieu d'adresses, oublie les
// variables qui ne servent qu'aux preuves. Chaque cas ci-dessous est un endroit où l'une de ces libertés serait fausse.
#[test]
fn references_en_registre() {
    // une référence rangée quelque part, même à deux étages, doit rester une vraie adresse
    accepte("func garde(x: &int, y: &int, r: &mut int) { val v = [x] push v, y push v, x bruit(&9) if v[2]^ > 0 { r^ = v[0]^ % 100 * 10 + v[1]^ % 10 } }
             func relais(x: &int, y: &int, r: &mut int) { val a = x^ garde(x, y, r) garde(y, &(a % 9 + 1), r) if a > 0 { garde(&(r^ % 100), y, r) } }
             require n^ >= 0 down n^ func bruit(n: &int) { val a = n^ val b = a * 0 + 77 if a > 0 and b > 0 { bruit(&(a - 1)) } }
             func main() { val a = 5 val b = 6 val r = 0 relais(&a, &b, &mut r) write r, a, b }", &["66656"]);
    accepte("type R { r: &int, k: int } write func f(x: &int, n: &int) { val a = x val b = R(x, n^) val c = box n a = n bruit(b.r) if b.r^ == x^ { write a^, b.r^, c^^ } }
             write func bruit(n: &int) { val a = 7 val b = [n^; 2] if b[0] == n^ { a = 8 } write a }
             func main() { val x = 1 f(&x, &2) f(&(x + 2), &x) }", &["82128131"]);
    // un `vec` agrandi par un appel, par `push`, remplacé ou échangé : son bloc a changé de place
    accepte("require n^ >= 0 ensure v.len == old v.len + n^ func remplit(v: &mut vec int, n: &int) { val i = 0 keep 0 <= i and i <= n^ and v.len == old v.len + i while i < n^ { push v, i i = i + 1 } }
             require v.len >= 1 ensure v.len >= 1 write func f(v: &mut vec int, r: &mut int) {
                 r^ = v[0] remplit(v, &100) write r^, v[0], v[0], v.len, \" \"
                 remplit(&mut v^, &1000) v[0] = v[0] % 100 + 1 write v[0], v[0], v.len, \" \"
                 v^ = [7, 8] write v[0] + v[1] + v.len, \" \"
                 val w = [1, 2, 3] swap v^, w write v[0] + v[1] + v[2] + v.len, w.len, \" \"
                 swap w, v^ write v[0] + v[1] + v.len, \" \"
                 val x = pop v push v, x push v, v.len push v, v[0] write v[0], v[1], v[2], v[3], v.len
             }
             func main() { val v = [3] val r = 0 f(&mut v, &mut r) write \" \", r, v.len }", &["333101 441101 17 92 17 78274 34"]);
    // ou agrandi à travers une autre variable, `v` restant utilisable ensuite
    accepte("require v.len == 1 write func f(v: &mut vec int, w: &mut vec int) { write v[0], v.len, \" \" { val m = v push m, 6 push m, 7 } write v[0], v[1], v[2], v.len, \" \" val m = &mut v^ m^ = [8, 9] write v[0], v[1], v.len, \" \" v = w push v, 4 write v.len }
             func main() { val v = [5] val w = [1, 2] f(&mut v, &mut w) write w.len }", &["51 5673 892 33"]);
    // ce que montre un `&mut int` change pendant l'appel d'une autre fonction
    accepte("require r^ < 1000 ensure r^ == old r^ + 1 func plus(r: &mut int) { r^ = r^ + 1 }
             require 0 <= r^ and r^ < 10 write func f(r: &mut int, a: &mut bool) { val x = r^ plus(r) x = x + r^ plus(&mut r^) x = x + r^ r^ = r^ - x x = x + r^ + r^ a^ = not a^ if a^ { a^ = x < r^ } write x, r^, a^ }
             func main() { val r = 4 val a = false f(&mut r, &mut a) write \" \", r, a }", &["-3-9false -9false"]);
    // `&x` d'une variable en registre, modifiée une fois l'emprunt fini, puis empruntée de nouveau
    accepte("func main() { val x = 1 val i = 0 keep 0 <= i and 0 <= x and x <= 10 * i + 1 while i < 3 { { val v = [&x] push v, &i write v[0]^ * 10 + v[1]^, \" \" } x = x + x % 7 + 1 i = i + 1 } write x }", &["10 31 72 8"]);
    // un texte agrandi, ou un `vec` agrandi dans un autre thread
    accepte("write func f(t: &mut text) { append t, \"abcdefgh\" if t.len > 7 { write t[0], t.len, \" \" } append t, \"0123456789\", \"0123456789\", \"0123456789\", \"0123456789\" if t.len > 9 { write t[0], t[9], t.len, \" \" } t^ = \"z\" if t.len > 0 { write t[0], t.len } } func main() { val t = \"\" f(&mut t) write t }", &["978 974948 1221z"]);
    accepte("require 0 <= n^ ensure v.len == old v.len + n^ func plein(v: &mut vec int, n: &int) { val i = 0 keep 0 <= i and i <= n^ and v.len == old v.len + i while i < n^ { push v, i + 5 i = i + 1 } }
             require v.len == 1 and w.len == 1 write func f(v: &mut vec int, w: &mut vec int) { write v[0], v.len, w[0], w.len, \" \" par { plein(v, &50) plein(&mut w^, &60) } write v[0], v[1], v[50], v.len, \" \", w[0], w[1], w[60], w.len }
             func main() { val v = [1] val w = [2] f(&mut v, &mut w) }", &["1121 155451 256461"]);
    // plusieurs références vers la même variable, dans d'autres threads
    accepte("require 0 <= a^ and a^ < 9 and 0 <= b^ and b^ < 9 func f(a: &int, b: &int, r: &mut int) { r^ = a^ * 10 + b^ }
             func main() { val a = 3 val b = 4 val r = 0 val s = 0 par { f(&a, &b, &mut r) f(&b, &a, &mut s) } write r, s, a, b }", &["344334"]);
    // une valeur temporaire empruntée est rendue, même si seul son contenu est passé
    accepte("func f(v: &vec int, t: &text, b: &box int, r: &mut int) { r^ = v.len + t.len + b^^ % 100 if v.len > 1 { r^ = r^ + v[1] % 10 } }
             func main() { val r = 0 f(&[1, 2, 3], &\"été\", &box 7, &mut r) write r val v = [4] f(&v, &\"\", &box r, &mut r) write \" \", r, v[0] }", &["17 184"]);
}

#[test]
fn echanges() {
    let v = "val v = [1, 2, 0, 3] val i = 1";
    ok(&format!("{v} swap i, v[i] write i, v[1], v[2]"), &["210"]);
    ok(&format!("{v} swap v[i], i write i, v[1], v[2]"), &["210"]);
    ok(&format!("{v} swap v[i], v[i] swap i, i write i, v[1]"), &["12"]);
    ok(&format!("{v} swap v[(i + 1) * 3 / 2], v[(i * 9 + 1) % 3 + i / 5] write v[0], v[1], v[2], v[3]"), &["1302"]);
    ok(&format!("{v} val w = [[5, 6], [7]] swap w[v[2]][v[0]], v[i + 2] swap w[1], w[0] write w[1][1], v[3], w[0][0]"), &["367"]);
    accepte("require v.len == 3 ensure v.len == 3 write func f(v: &mut vec int, a: &mut int, b: &mut int) { swap a^, b^ swap a^, v[0] swap v[2], b^ write a^, b^, v[0], v[2] }
             func main() { val v = [1, 2, 3] val a = 4 val b = 5 f(&mut v, &mut a, &mut b) write \" \", a, b, v[0], v[1], v[2] }", &["1354 13524"]);
    for n in [2, 3, 8, 9, 20] { // structures de toutes tailles
        let champs = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(", ");
        accepte(&format!("type G {{ {} }} func main() {{ val a = G({}) val v = [G({}), G({})] swap a, v[1] swap v[0], v[1] write a.c0, a.c{m}, \" \", v[0].c0, v[0].c{m}, \" \", v[1].c0, v[1].c{m} }}",
            champs(&|k| format!("c{k}: int")), champs(&|k| (100 + k).to_string()), champs(&|k| (200 + k).to_string()), champs(&|k| (300 + k).to_string()), m = n - 1),
            &[&format!("300{} 100{} 200{}", 299 + n, 99 + n, 199 + n)]);
    }
}

#[test]
fn divisions_par_une_constante() { // une multiplication remplace la division : elle doit donner le même quotient, arrondi vers zéro
    let d = [1, -1, 2, -2, 3, -3, 5, 6, 7, -7, 9, 10, 25, 100, 125, 625, 641, -641, 1009, 65535, 65536, 65537, 1000003, 2147483647, -2147483648, 2147483648, 4294967297, 1000000000000000003, i64::MAX, i64::MAX - 1, i64::MIN + 1, 1 << 62];
    let n = [0, 1, -1, 2, -2, 6, -6, 7, -7, 8, 99, -99, 100, 640, 641, 1000002, 1000003, -1000003, 4294967296, -4294967297, 123456789012345678, -987654321098765432, i64::MAX, i64::MAX - 1, i64::MIN + 1, i64::MIN];
    let (mut src, mut attendu) = (String::new(), String::new());
    for d in d { for n in n {
        if n == i64::MIN && d == -1 { continue }
        let s = |k: i64| if k == i64::MIN { "minint".to_string() } else { k.to_string() };
        src += &format!("n = {} write n / {}, \" \", n % {}, \" \" ", s(n), s(d), s(d)); attendu += &format!("{} {} ", n / d, n % d);
    } }
    ok(&format!("val n = 0 {src}"), &[&attendu]);
}

#[test]
fn sortie_rapide_et_variables_muettes() {
    // un début de fonction qui finit par `ret` s'exécute avant de préparer la pile
    accepte("require v.len == 3 and -1 <= n^ and n^ <= 9 and 0 <= v[0] and v[0] <= 9 and 0 <= v[2] and v[2] <= 9 func f(n: &int, v: &vec int, r: &mut int) { r^ = n^ if n^ < 0 or v[0] * n^ % 7 == 3 { ret } if n^ == 1 { r^ = v[(n^ + 1) % 3] + r^ ret } else if v.len == n^ { r^ = 0 } val a = n^ % 100 val b = a * a r^ = a + b * r^ % 10 }
             func main() { val v = [1, 2, 5] val r = 0 val n = -1 keep -1 <= n and v.len == 3 and v[0] == 1 and v[2] == 5 while n < 6 { f(&n, &v, &mut r) write r, \" \" n = n + 1 } }", &["-1 0 6 10 3 8 10 "]);
    accepte("func f(r: &mut int, n: &int) { if n^ == 0 { ret } if n^ == 1 { r^ = 5 ret } r^ = 6 if n^ == 2 { ret } val t = \"x\" append t, n^ r^ = t.len }
             func main() { val r = 0 val k = 0 keep 0 <= k while k < 5 { f(&mut r, &k) write r k = k + 1 } }", &["05622"]);
    // des variables lues seulement par les contrats, mêlées à d'autres qui comptent
    ok("val v = [1, 2, 3] val s = 0 val i = 0 val f = 0 val g = 0 keep 0 <= i and f == 2 * i and g == f and v.len == 3 and -9 <= s and s <= 9 while i < v.len { val i0 = i val x = v[i0] s = (s + x) % 10 f = f + 2 g = f i = i + 1 } write s, i", &["63"]);
    ok("val v = [1, 2] val muet = clone v val n = pop v val m = [n; 3] write v.len", &["1"]); // celles-ci prennent et rendent de la mémoire
}

#[test]
fn types_qui_se_contiennent() { // quel que soit le type rencontré en premier, tout est rendu
    let t = "type L { n: int, suite: vec L } type A { b: box B } type B { n: int, v: vec A, t: text } type C { d: D } type D { v: vec C, t: text }";
    for c in ["val v = [L(1, [L(2, vec L), L(3, vec L)])] write v.len", "val v = vec L push v, L(1, [L(2, vec L)]) write v.len", "val b = box L(1, [L(2, vec L)]) write b^.suite.len",
              "val r = rc [L(1, [L(2, vec L)])] val s = clone r write s^.len", "val l = L(1, [L(2, vec L)]) write l.suite.len", "val v = [A(box B(1, [A(box B(2, vec A, \"x\"))], \"y\"))] write v.len",
              "val b = box B(1, [A(box B(2, vec A, \"x\"))], \"y\") write b^.v.len", "val a = A(box B(1, [A(box B(2, vec A, \"x\"))], \"y\")) write a.b^.v.len",
              "val d = D([C(D([C(D(vec C, \"x\"))], \"z\"))], \"y\") write d.v.len", "val v = [D([C(D([C(D(vec C, \"x\"))], \"z\"))], \"y\")] write v.len", "val c = C(D([C(D([C(D(vec C, \"x\"))], \"z\"))], \"y\")) write c.d.v.len", "val v = [C(D([C(D([C(D(vec C, \"x\"))], \"z\"))], \"y\"))] write v.len"] {
        accepte(&format!("{t} func main() {{ {c} }}"), &["1"]);
    }
    ok("val v = [1, 2, 3] val x = 0 x = pop v x = pop v write v.len", &["1"]); // `x` ne sert pas, `pop` si
    // trop profond pour les registres : la condition a besoin de la pile, donc du cadre
    let mut e = "n^ % 9".to_string();
    for k in 1..9 { e = format!("(n^ % {} - {e})", k + 9) }
    accepte(&format!("func f(n: &int, r: &mut int) {{ if {e} == 0 {{ ret }} r^ = r^ % 100 + {e} }} func main() {{ val a = 1 val b = 2 val c = 3 val r = 0 val n = 4 f(&n, &mut r) f(&n, &mut r) f(&0, &mut r) write r, a, b, c, n }}"), &["81234"]);
}

#[test]
fn appel_final() { // une fonction qui finit en se rappelant reprend au début, sans empiler
    let r = lancer("require n^ >= 0 and r^ >= 0 and r^ < 10 down n^ func f(n: &int, r: &mut int) { if n^ == 0 { ret } r^ = (r^ * 3 + n^ % 7) % 10 f(&(n^ - 1), r) } func main() { val r = 0 f(&50000000, &mut r) write r }", &[Mode::Machine], false);
    match r { // cinquante millions d'appels ne tiendraient pas dans la pile
        Ok(b) => assert_eq!(b.sortie.len(), 1),
        Err(m) => assert!(cfg!(any(portable, not(target_arch = "x86_64"))) && m.contains("pile épuisée"), "{m}"), // la machine témoin, elle, empile
    }
    // les nouveaux paramètres se calculent tous avant qu'un seul change
    accepte("require a^ >= 0 and b^ >= 0 down b^ func pgcd(a: &int, b: &int, r: &mut int) { if b^ == 0 { r^ = a^ ret } pgcd(b, &(a^ % b^), r) } func main() { val r = 0 pgcd(&1071, &462, &mut r) write r }", &["21"]);
    accepte("require 0 <= n^ down n^ write func p(v: &mut vec int, w: &mut vec int, n: &int) { push v, n^ push v, n^ * 0 + v.len if n^ > 0 { p(w, v, &(n^ - 1)) } else { write v.len, w.len } }
             func main() { val v = vec int val w = vec int p(&mut v, &mut w, &30) write \" \", v.len, w.len, 7 }", &["3230 32307"]);
    // l'adresse d'une variable d'ici ne doit pas désigner celle du tour suivant
    accepte("require 0 <= n^ and n^ <= 9 down n^ write func f(n: &int, r: &mut int) { val x = n^ * 10 r^ = 5 write x, \" \" if n^ > 0 { f(&(n^ - 1), &mut x) } } func main() { val r = 0 f(&3, &mut r) write r }", &["30 20 10 0 5"]);
    accepte("require 0 <= n^ and n^ <= 9 down n^ write func f(n: &int, p: &int) { val v = [p; 1] val x = n^ * 10 write v[0]^, x, \" \" { val z = n^ if z > 0 { g(&(z - 1), &x) } } }
             require 0 <= n^ and n^ <= 9 down n^ write func g(n: &int, p: &int) { val q = p val x = n^ * 10 val s = R(p) write q^, s.p^, x, \" \" if n^ > 0 { g(&(n^ - 1), &x) } } type R { p: &int } func main() { f(&3, &7) }", &["730 303020 202010 10100 "]);
    accepte("require 0 <= n^ and n^ <= 9 down n^ write func h(n: &int, b: &&int) { val x = n^ * 10 + 1 write b^^, \" \", x, \" \" if n^ > 6 { h(&(n^ - 1), &&x) } else if n^ > 0 { val c = &x h(&(n^ - 1), &c) } } func main() { h(&8, &&4) }",
        &["4 81 81 71 71 61 61 51 51 41 41 31 31 21 21 11 11 1 "]);
    // une référence reçue, puis remplacée par celle d'une variable d'ici
    accepte("type R { p: &int } require 0 <= n^ and n^ <= 9 down n^ write func f(n: &int, a: &int) { val s = R(a) val x = n^ * 10 write s.p^, \" \" x = x + 1 s = R(&x) if n^ > 0 { f(&(n^ - 1), s.p) } } func main() { f(&3, &7) }", &["7 31 21 11 "]);
    // il reste quelque chose à rendre, ou un `lock` à fermer
    accepte("require 0 <= n^ down n^ func f(n: &int, t: &mut text) { val a = clone t^ append t, n^ if n^ > 0 { val b = [clone a] f(&(n^ - 1), t) } } func main() { val t = \"\" f(&5, &mut t) write t }", &["543210"]);
    accepte("require 0 <= n^ down n^ func f(n: &int, m: &mutex int) { lock x = m { x^ = n^ } if n^ > 0 { f(&(n^ - 1), m) ret } } func main() { val m = mutex 9 f(&3, &m) lock x = m { write x^ } }", &["0"]);
    // la même fonction pour un autre type n'est pas la même fonction
    accepte("require 0 <= n^ and n^ <= 3 down n^ write func f[T](x: &T, y: &vec T, n: &int) { write n^, y.len if n^ == 3 { f(&true, &[true, false], &(n^ - 1)) } else if n^ > 0 { f(x, y, &(n^ - 1)) } } func main() { f(&\"a\", &[\"b\"], &3) }", &["31221202"]);
    accepte("type P { a: int, b: int, c: int } require 0 <= n^ and r.len > 1 and s.len > 1 down n^ func f[T, U](r: &mut vec T, s: &mut vec U, n: &int) { swap r[0], r[1] if n^ > 0 { f(s, r, &(n^ - 1)) } }
             func main() { val r = [P(1, 2, 3), P(4, 5, 6)] val s = [\"a\", \"b\"] f(&mut r, &mut s, &2) if r.len == 2 and s.len == 2 { write r[0].a, r[0].b, r[0].c, r[1].a, s[0], s[1] } }", &["1234ba"]);
    // l'adresse d'une variable d'ici, passée par une autre variable, par un paramètre qu'on a changé, ou rangée dans un argument
    let g = |suite: &str| format!("require 0 <= n^ and n^ <= 9 down n^ write func g(n: &int, p: &int) {{ val x = n^ * 10 val s = R(p) write s.p^, \" \" if n^ > 0 {{ {suite} }} }} type R {{ p: &int }} func main() {{ g(&3, &7) }}");
    for s in ["val c = &x g(&(n^ - 1), c)", "p = &x g(&(n^ - 1), p)", "g(&(n^ - 1), &x)"] { accepte(&g(s), &["7 30 20 10 "]) }
    accepte("require 0 <= n^ and n^ <= 9 down n^ write func h(n: &int, b: &&int) { val x = n^ * 10 write b^^, \" \" if n^ > 0 { val c = &x h(&(n^ - 1), &c) } } func main() { h(&3, &&7) }", &["7 30 20 10 "]);
    accepte("require 0 <= n^ and n^ <= 9 and v.len > 0 down n^ write func f(n: &int, v: &vec int) { write v[0], v.len, \" \" if n^ > 0 { f(&(n^ - 1), &[n^ * 10, v.len]) } } func main() { f(&3, &[7]) }", &["71 302 202 102 "]);
    // ce qui a l'air d'un dernier appel sans l'être : dans une boucle, ou avant une suite
    accepte("require 0 <= n^ and n^ <= 9 down n^ func f(n: &int, r: &mut int) { r^ = r^ % 1000 + 1 val i = 0 keep 0 <= i while i < 2 { i = i + 1 if n^ > 0 { f(&(n^ - 1), r) } } } func main() { val r = 0 f(&5, &mut r) write r }", &["63"]);
    accepte("require 0 <= n^ and n^ <= 9 down n^ func f(n: &int, r: &mut int) { if n^ > 0 { f(&(n^ - 1), r) } r^ = r^ % 1000 * 2 + n^ } func main() { val r = 0 f(&5, &mut r) write r }", &["57"]);
    // depuis le milieu d'une boucle
    accepte("require 0 <= n^ and 0 <= r^ and r^ <= 100 - 10 * n^ and n^ <= 9 down n^ func f(n: &int, r: &mut int) { val i = 0 keep 0 <= i and i <= 9 and r^ == old r^ while i < 9 { i = i + 1 if i == n^ { r^ = r^ + i f(&(n^ - 1), r) ret } } r^ = r^ * 2 } func main() { val r = 0 f(&6, &mut r) write r }", &["42"]);
}

#[test]
fn valeurs_en_registre() {
    ok("val x = 5 val a = 9 x = a - x write x, x, x x = a - x write x, x x = 1 + x write x x = x - x write x", &["4445560"]);
    // une valeur possédée qui passe d'une variable à une autre n'est rendue qu'une fois
    ok("val v = [1, 2, 3] val w = v write w[0], w[1], w[2], w.len val i = 0 keep 0 <= i while i < 3 { val t = \"ab\" append t, i val u = t write u, u.len, u i = i + 1 }", &["1233", "ab03ab0ab13ab1ab23ab2"]);
    ok("val v = [1, 2] val vv = vec vec int push vv, v val t = \"a\" append t, 1 val vt = [\"b\"] push vt, t write vv.len, vt.len, vt[1]", &["12a1"]);
    accepte("type P { a: int, b: int } func main() { val p = P(1, 2) val q = P(5, 6) val v = vec P push v, p push v, P(3, 4) push v, q write v[0].a, v[0].b, v[1].a, v[1].b, v[2].a, v[2].b }", &["123456"]);
    // sortir sans rien avoir à rendre, sauf un verrou
    accepte("func f(m: &mutex int, n: &int) { lock x = m { if n^ > 1 { ret } x^ = n^ } } func main() { val m = mutex 5 f(&m, &2) f(&m, &1) f(&m, &3) lock x = m { write x^ } }", &["1"]);
    accepte("func f(n: &int, r: &mut int) { val t = [n^, 7] if t[0] > 1 { ret } r^ = t[1] } func main() { val r = 0 f(&2, &mut r) write r f(&1, &mut r) write r }", &["07"]);
}

// Un `if` qui ne fait que changer des variables en registre se traduit par des copies sous condition (`cmov`), sans saut : le
// processeur n'a rien à deviner. Rend le nombre de ces copies, ou rien si cette machine n'a pas de code machine.
fn copies(src: &str) -> Option<usize> {
    let b = lancer(src, &[Mode::Temoin, Mode::Machine], false).unwrap_or_else(|e| panic!("{e}\n{src}"));
    (!b.machine.is_empty()).then(|| b.machine.windows(3).filter(|o| o[0] & 0xF8 == 0x48 && o[1] == 0x0F && o[2] & 0xF0 == 0x40).count())
}
#[test]
fn choix_sans_saut() {
    let v = [3i64, -1, 4, 1, -5, 9, 2, -6, 5, 2];
    let prog = |c: &str, corps: &str| format!("func main() {{ val v = {v:?} val l = 0 val y = 8 val i = 0
        keep 0 <= i and v.len == 10 and -50 - 3 * i <= l and l <= 50 + 3 * i and y == 8 keep all k in 0..v.len: -9 <= v[k] and v[k] <= 9 while i < v.len {{ val x = v[i] if {c} {{ {corps} }} write l, \" \" l = l + 0 i = i + 1 }} write y }}");
    type Test = fn(i64, i64) -> bool; type Effet = fn(i64, i64) -> i64; // x, l
    let tests: [(&str, Test); 10] = [("x < 2", |x, _| x < 2), ("x <= 2", |x, _| x <= 2), ("x > 2", |x, _| x > 2), ("x >= 2", |x, _| x >= 2), ("x == 2", |x, _| x == 2), ("x != 2", |x, _| x != 2),
        ("2 > x", |x, _| 2 > x), ("l < x", |x, l| l < x), ("x * 2 - 1 > l + y", |x, l| x * 2 - 1 > l + 8), ("v[i] < y", |x, _| x < 8)];
    let effets: [(&str, Effet); 9] = [("l = l + 1", |_, l| l + 1), ("l = l - 3", |_, l| l - 3), ("l = 1 + l", |_, l| l + 1), ("l = 7", |_, _| 7), ("l = 0", |_, _| 0), ("l = -4", |_, _| -4), ("l = x", |x, _| x), ("l = x - 5", |x, _| x - 5), ("l = y", |_, _| 8)];
    for (c, test) in tests { for (e, effet) in effets {
        let (mut l, mut attendu) = (0, String::new());
        for x in v { if test(x, l) { l = effet(x, l) } attendu += &format!("{l} ") }
        accepte(&prog(c, e), &[&(attendu + "8")]);
        assert_ne!(copies(&prog(c, e)), Some(0), "`if {c} {{ {e} }}` garde un saut");
    } }
    // calculé d'avance, le débordement que la condition interdit reste sans effet
    ok("val l = maxint val i = 0 keep 0 <= i while i < 3 { if l < maxint { l = l + 1 } if l < 0 { l = l + 5 } write l, \" \" i = i + 1 }", &["9223372036854775807 9223372036854775807 9223372036854775807 "]);
    ok("val b = false val i = 0 keep 0 <= i while i < 4 { if i == 2 { b = true } write b, \" \" i = i + 1 }", &["false false true true "]);
}
#[test]
fn choix_de_plusieurs_variables() { // toutes les paires de changements : chacun voit ce qu'a fait le précédent, et rien ne bouge si la condition est fausse
    let v = [3i64, -1, 4, 1, -5, 9, 2, -6];
    let prog = |corps: &str| format!("func main() {{ val v = {v:?} val l = 0 val m = 1 val i = 0
        keep 0 <= i and v.len == 8 and -9 - 6 * i <= l and l <= 9 + 6 * i and -9 - 6 * i <= m and m <= 9 + 6 * i keep all k in 0..v.len: -9 <= v[k] and v[k] <= 9 while i < v.len {{ val x = v[i] if x < 2 {corps} write l, \",\", m, \" \" i = i + 1 }} }}");
    let change = |n: usize, e: &mut [i64; 3]| { let (x, y, k) = (n % 2, n / 2 % 4, [0, 3, -1][n / 8]); e[x] = if y == 3 { 7 } else { e[y] } + k }; // e : l, m, x
    let texte = |n: usize| format!("{} = {}{}", ["l", "m"][n % 2], ["l", "m", "x", "7"][n / 2 % 4], ["", " + 3", " - 1"][n / 8]);
    for n in 0..24 { for p in 0..24 {
        if n % 8 / 2 == 3 && n > 7 || p % 8 / 2 == 3 && p > 7 { continue } // « 7 + 3 » : un calcul de constantes n'apprend rien de plus
        for (corps, oui, non) in [(format!("{{ {} {} }}", texte(n), texte(p)), &[n, p][..], &[][..]), (format!("{{ {} }} else {{ {} }}", texte(n), texte(p)), &[n], &[p]), (format!("{{ }} else {{ {} {} }}", texte(n), texte(p)), &[], &[n, p])] {
            let (mut e, mut attendu) = ([0, 1, 0], String::new());
            for x in v { e[2] = x; for &n in if x < 2 { oui } else { non } { change(n, &mut e) } attendu += &format!("{},{} ", e[0], e[1]) }
            let src = prog(&corps); accepte(&src, &[&attendu]);
            assert!(matches!(copies(&src), None | Some(2)), "`if x < 2 {corps}` garde un saut");
        }
    } }
    // la retenue d'une addition, un résultat rendu par registre, une variable que seuls les contrats lisent
    let c = |src: &str, attendu: &str, n: usize| { accepte(src, &[attendu]); let c = copies(src); assert!(c.is_none() || c == Some(n), "{c:?} copies : {src}") };
    c("func main() { val v = [7, 8, 1] val r = 0 val i = 0 keep 0 <= i and 0 <= r and r <= 1 keep all k in 0..v.len: 0 <= v[k] and v[k] <= 9 while i < v.len { val s = v[i] * 2 + r r = 0 if s >= 10 { s = s - 10 r = 1 } write s i = i + 1 } write r }", "4730", 2);
    c("func f(x: &int, r: &mut int, s: &mut int) { if x^ < 2 { r^ = x^ s^ = 5 } else { s^ = r^ } } func main() { val a = 3 val b = 4 f(&2, &mut a, &mut b) write a, b f(&1, &mut a, &mut b) write a, b }", "3315", 9); // trois dans `f`, et autant à chacun des deux appels, où elle est recopiée
    c("func main() { val l = 0 val g = 0 val i = 0 keep 0 <= i and g == l and 0 <= l and l <= i while i < 6 { if i > 2 { l = l + 1 g = g + 1 } i = i + 1 } write l }", "3", 1);
}
#[test]
fn choix_avec_saut() { // ce que seule la condition autorise ne se fait pas d'avance : lire une case, diviser, suivre une référence
    for corps in ["l = v[i]", "l = 100 / x", "l = l + v[i]", "l = v.len", "l = 2 * x", "write 1", "l = 1 l = v[i]", "l = v[i] l = 1", "l = 1 write 1", "l = 1 } else { l = v[0]", "l = 100 / x } else { l = 1", "l = 1 l = 2 l = 3 l = 4 l = 5"] {
        let src = format!("func main() {{ val v = [3, 1, 4] val l = 0 val x = 5 val i = 0 keep 0 <= i and v.len == 3 and x == 5 keep 0 <= l and l <= 200 + 4 * i keep all k in 0..v.len: 0 <= v[k] and v[k] <= 4 while i < 6 {{ if i < v.len {{ {corps} }} write l, \" \" l = l / 2 i = i + 1 }} }}");
        assert!(matches!(copies(&src), None | Some(0)), "`{corps}` se fait d'avance");
    }
}

// ── Les appels ──
// Les quatre premiers paramètres passent par les registres r8 à r11. Un `&mut int` que la fonction ne fait que lire et écrire
// y entre par valeur et en ressort de même : ni adresse, ni aller-retour par la mémoire.
fn octets(src: &str) -> Option<Vec<u8>> { // rien si cette machine n'a pas de code machine
    let b = lancer(src, &[Mode::Temoin, Mode::Machine], false).unwrap_or_else(|e| panic!("{e}\n{src}"));
    (!b.machine.is_empty()).then_some(b.machine)
}
fn prises_d_adresse(c: &[u8]) -> usize { c.windows(3).filter(|o| o[0] & 0xF8 == 0x48 && o[1] == 0x8D && o[2] & 0x47 == 0x45).count() } // lea r, [rbp+k]
fn sur_la_pile(c: &[u8]) -> usize { c.windows(5).filter(|o| o[0] & 0xF8 == 0x48 && matches!(o[1], 0x89 | 0xC7) && o[2] & 0xC7 == 0x44 && o[3] == 0x24 && o[4] >= 0x20).count() } // mov [rsp+32 et plus], r
fn sauts_au_milieu(c: &[u8]) -> usize { // appels qui n'entrent pas au tout début d'une fonction, toujours en un multiple de 16
    c.windows(5).enumerate().filter(|(i, o)| o[0] == 0xE8 && { let but = *i as i64 + 5 + i32::from_le_bytes(o[1..].try_into().unwrap()) as i64; 0 < but && but < c.len() as i64 && but % 16 != 0 }).count()
}
#[test]
fn appels_par_registres() {
    let f = "type P { a: int, b: int } func f(n: &int, r: &mut int) { r^ = n^ % 10 + r^ % 10 }";
    for c in ["val r = 0 f(&3, &mut r) write r", "val r = 0 f(&3, &mut r) f(&(r % 9 + 1), &mut r) write r", "val p = P(1, 2) f(&(p.a % 9), &mut p.b) write p.b", "f(&3, &mut 4)"] {
        let Some(c) = octets(&format!("{f} func main() {{ {c} }}")) else { return };
        assert_eq!((prises_d_adresse(&c), sur_la_pile(&c)), (0, 0));
    }
    let g = "func g(n: &int, r: &mut int) { f(n, r) f(&2, &mut r^) if r^ > 9 { r^ = r^ - 9 } } func main() { val r = 0 g(&3, &mut r) write r }";
    let c = octets(&format!("{f} {g}")).unwrap();
    assert_eq!((prises_d_adresse(&c), sur_la_pile(&c)), (0, 0));
    let h = octets("func h(a: &int, b: &int, c: &int, d: &int, e: &int, r: &mut int) { r^ = a^ % 9 * 5 + b^ % 9 * 4 + c^ % 9 * 3 + d^ % 9 * 2 + e^ % 9 } func main() { val r = 0 h(&1, &2, &3, &4, &5, &mut r) write r }").unwrap();
    assert_eq!((prises_d_adresse(&h), sur_la_pile(&h)), (0, 2)); // le cinquième et le sixième
}
#[test]
fn sortie_rapide_chez_l_appelant() { // le test qui arrête une récursion se fait avant l'appel : on n'entre que s'il reste à faire
    let c = octets("down n^ func fib(n: &int, r: &mut int) { r^ = n^ if n^ < 2 { ret } val a = 0 val b = 0 fib(&(n^ - 1), &mut a) fib(&(n^ - 2), &mut b) r^ = (a % 1000 + b % 1000) % 1000 } func main() { val r = 0 fib(&12, &mut r) write r }");
    if let Some(c) = c { assert_eq!(sauts_au_milieu(&c), 3) }
}
#[test]
fn push_sans_entrer_dans_la_fonction() { // s'il reste de la place dans le `vec`, une fonction qui finit par `push` s'arrête là : on n'y entre que pour agrandir
    let f = "ensure v.len == old v.len + 1 func f(v: &mut vec int, x: &int) { push v, x^ } func main() { val v = vec int val i = 0 keep 0 <= i and v.len == i while i < 9 { f(&mut v, &(i * 7)) i = i + 1 } write v[0], v[1], v[4], v[8], v.len }";
    accepte(f, &["0728569"]);
    if let Some(c) = octets(f) { assert_eq!(sauts_au_milieu(&c), 1) }
    // la valeur se calcule, la place est au bout d'un chemin, et des instructions précèdent
    accepte("type P { a: int, v: vec int } require w.len == 2 ensure w.len == 2 func f(p: &mut P, w: &mut vec vec int, n: &mut int, x: &int) { n^ = n^ % 90 + 1 if x^ > 5 { p.a = x^ % 100 } push w[(x^ % 2 + 2) % 2], x^ % 10 * 2 - p.a % 7 }
             func main() { val p = P(3, [1]) val w = [vec int, [5]] val n = 4 val i = 0 keep 0 <= i and w.len == 2 while i < 12 { f(&mut p, &mut w, &mut n, &i) i = i + 1 } write p.a, \" \", n, \" \", w[0].len, \" \", w[1].len, \" \", p.v.len if w[0].len == 6 and w[1].len == 7 { val k = 0 keep 0 <= k and w.len == 2 and w[0].len == 6 and w[1].len == 7 while k < 6 { write \" \", w[0][k], \",\", w[1][k + 1] k = k + 1 } } }",
        &["11 16 6 7 1 -3,-1 1,3 5,7 6,14 15,16 -3,-2"]);
    // un `vec` plein n'a plus de place, et tous les `vec` vides partagent le même bloc
    accepte("ensure v.len == old v.len + 1 func f(v: &mut vec int, x: &int) { push v, x^ } func main() { val v = vec int val w = vec int f(&mut v, &7) write v.len, w.len f(&mut w, &8) write v[0], w[0], v.len, w.len }", &["107811"]);
    // des valeurs de plusieurs mots, ou qui possèdent quelque chose, passent toujours par le cadre
    accepte("type P { a: int, b: int } func f(v: &mut vec P, t: &mut vec text, x: &int) { push v, P(x^, 7) val u = \"ab\" push t, u } func g(t: &mut vec text, s: &text) { push t, clone s^ } func main() { val v = vec P val t = vec text val i = 0 keep 0 <= i while i < 5 { f(&mut v, &mut t, &i) g(&mut t, &\"c\") i = i + 1 } if v.len > 4 and t.len > 9 { write v[4].a, v[4].b, t[8], t[9], t.len } }", &["47abc10"]);
}
#[test]
fn resultats_des_appels() { // ce qu'écrit la fonction arrive au bon endroit, d'où que vienne la place
    let f = "type P { a: int, b: int } type B { p: P, v: vec int } func f(n: &int, r: &mut int) { r^ = r^ % 100 * 10 + n^ % 10 }";
    let essai = |c: &str, attendu: &str| accepte(&format!("{f} func main() {{ {c} }}"), &[attendu]);
    essai("val r = 1 f(&2, &mut r) f(&3, &mut r) write r", "123");
    essai("val r = 1 f(&(r + 1), &mut r) f(&(r % 9 * 2), &mut r) write r", "126");
    essai("val p = P(1, 2) f(&(p.a % 9), &mut p.b) write p.a, p.b f(&(p.b % 10), &mut p.a) write p.a, p.b", "1211121");
    essai("val b = B(P(1, 2), [3, 4, 5]) val i = 1 if b.v.len == 3 { f(&(b.v[2] % 9), &mut b.v[i]) f(&(b.p.b % 9), &mut b.v[0]) f(&(b.v[1] % 9), &mut b.p.a) write b.v[0], \" \", b.v[1], \" \", b.v[2], \" \", b.p.a }", "32 45 5 10");
    essai("val b = box 7 val c = box P(1, 2) f(&3, &mut b^) f(&b^, &mut c^.b) write b^, \" \", c^.b", "73 23");
    essai("val x = 5 val m = &mut x f(&1, m) f(&2, &mut m^) write x", "512");
    essai("val m = mutex 5 val r = refcell P(1, 2) lock x = m { f(&1, x) f(&2, &mut x^) write x^ } lock x = r { f(&3, &mut x^.b) write \" \", x^.a, x^.b }", "512 123");
    essai("val r = 5 f(&r, &mut 4) f(&1, &mut (r + 1)) write r", "5");
    essai("val v = [1, 2, 3] val i = 0 keep 0 <= i and i <= 3 and v.len == 3 while i < 3 { f(&i, &mut v[i]) f(&9, &mut v[2 - i]) i = i + 1 } write v[0], \" \", v[1], \" \", v[2]", "109 219 392");
    // l'indice change pendant l'appel : c'est l'ancien qui désigne la case
    accepte("func g(x: &mut int, i: &mut int) { x^ = 7 i^ = 0 } func main() { val v = [1, 2, 3] val i = 2 g(&mut v[i], &mut i) write v[0], v[1], v[2], i i = 1 g(&mut v[i], &mut i) write v[0], v[1], v[2], i }", &["12701770"]);
    accepte("func echange(a: &mut int, b: &mut int) { val t = a^ a^ = b^ b^ = t } func main() { val a = 1 val b = 2 echange(&mut a, &mut b) write a, b val v = [3, 4] val w = [5] echange(&mut v[1], &mut w[0]) echange(&mut a, &mut v[0]) write v[0], v[1], w[0], a, b }", &["2125431"]);
    accepte("func b(x: &mut bool, n: &int) { if n^ > 2 { x^ = not x^ } } func main() { val x = false b(&mut x, &3) write x b(&mut x, &2) write x b(&mut x, &4) write x }", &["truetruefalse"]);
    // plus de paramètres que de registres, et des résultats des deux côtés
    accepte("func f(a: &mut int, b: &int, c: &mut int, d: &int, e: &mut int, g: &int, h: &mut int) { a^ = b^ c^ = d^ e^ = g^ h^ = b^ % 9 + 1 } func main() { val a = 0 val c = 0 val e = 0 val h = 0 val i = 0 keep 0 <= i while i < 3 { f(&mut a, &1, &mut c, &2, &mut e, &3, &mut h) i = i + 1 } write a, c, e, h, i }", &["12323"]);
}
#[test]
fn registre_d_un_argument_temporaire() { // `m` ne sert plus après l'appel, mais dit encore où ranger le résultat : la valeur temporaire ne prend pas sa place
    accepte("func f(r: &mut int, q: &int, s: &mut int) { val z = [q] r^ = z[0]^ % 100 + r^ % 10 s^ = z[0]^ % 7 } func main() { val v = [1, 2, 3, 4] val w = [0, 0, 0, 0] val i = 0
        keep 0 <= i and i <= 4 and v.len == 4 and w.len == 4 while i < 4 { val m = &mut v[i] val o = &mut w[3 - i] f(m, &(i * 10 + 10), o) i = i + 1 } write v[0], \" \", v[1], \" \", v[2], \" \", v[3], \" \", w[0], w[1], w[2], w[3] }", &["11 22 33 44 5263"]);
}
#[test]
fn arguments_des_appels() { // calculer un argument ne doit pas abîmer les précédents
    accepte("write func f(a: &int, b: &int, c: &int, d: &int, e: &int) { write a^, \" \", b^, \" \", c^, \" \", d^, \" \", e^, \"/\" } func main() { val v = [1, 2, 3] val x = 5 val y = 7
        f(&(x * y - (y - x) * (x + 1)), &(v[x - 4] * (y - v[x - 3]) - x), &v[v[0]], &(x / 2 - y % 4 * v[2]), &(y - (x - (y - (x - 1)))))
        f(&v.len, &x, &(x + y), &v[y - 6], &0) f(&y, &x, &y, &x, &y) }", &["23 3 2 -7 5/3 5 12 2 0/7 5 7 5 7/"]);
    // un argument qui appelle une aide : comparer des textes, prendre de la mémoire
    accepte("write func f(a: &int, b: &bool, v: &vec int, t: &text, d: &int) { write a^, b^, v.len, t, d^ } func main() { val s = \"x\" val n = 4 val w = [1, 2, 3] f(&(n + 1), &(s == \"x\"), &[n, n, n], &clone s, &(n * 2)) f(&n, &(s != \"x\" or n * n == 16), &w, &\"yz\", &(w[1] + n)) }", &["5true3x8", "4true3yz6"]);
    accepte("ensure v.len == old v.len + 1 func f(n: &int, r: &mut int, v: &mut vec int) { push v, n^ r^ = v[0] } func main() { val v = vec int val r = 0 f(&1, &mut r, &mut v) f(&(r % 9 + 1), &mut r, &mut v) f(&(v[1] % 9), &mut r, &mut v) write r, v[0], v[1], v[2] }", &["1122"]);
    // une adresse vers un paramètre passé en registre
    accepte("type R { p: &int } write func g(q: &&int, n: &int) { write q^^, n^ } write func f(a: &int, b: &int) { val s = R(a) val v = [b, a] write s.p^, v[0]^, v[1]^ g(&a, b) g(&&(a^ % 9 + 1), &(b^ % 9 + 1)) } func main() { val x = 3 f(&x, &4) f(&5, &x) }", &["3433445", "5355364"]);
}
#[test]
fn resultat_garde_jusqu_a_la_fin() { // le dernier état d'un `&mut int` sort par tous les chemins
    accepte("func f(n: &int, r: &mut int) { r^ = 1 if n^ == 1 { ret } r^ = 2 if n^ == 2 { val t = \"a\" append t, n^ r^ = t.len + 1 ret } val i = 0 keep 0 <= i while i < 9 { i = i + 1 if i == n^ { r^ = i * 10 ret } } if n^ > 20 { r^ = 5 } else { val v = [r^, 4] r^ = v[1] } }
        func main() { val n = 0 keep 0 <= n while n < 24 { val r = 9 f(&n, &mut r) write r, \" \" n = n + 3 if n == 3 { n = 1 } else if n == 4 { n = 2 } } }", &["4 1 3 50 80 4 4 4 4 5 "]);
    // des variables qui vivent après le dernier usage de `r` ne prennent pas son registre
    accepte("write func f(r: &mut int, n: &int) { r^ = r^ % 7 + n^ % 5 + r^ % 3 val s = 0 val i = 0 keep 0 <= i and i <= 4 and 0 <= s and s <= 9 * i while i < 4 { val a = i + 1 val b = a + i val c = b - a s = s + (a + b + c) % 9 i = i + 1 } write s, \" \" }
        func main() { val r = 20 f(&mut r, &4) write r, \" \" f(&mut r, &4) write r }", &["14 12 14 9"]);
    // la dernière instruction relit `r`, dont le registre d'arrivée a servi à autre chose entre-temps
    accepte("write func f(n: &int, r: &mut int) { write n^, \" \" r^ = r^ % 7 + n^ % 5 } func main() { val r = 20 f(&3, &mut r) f(&4, &mut r) write r }", &["3 4 6"]);
    // un `r` prêté garde son adresse ; le registre qui double ce qu'il montre suit ce que rend un appel
    accepte("func g(r: &mut int, n: &int) { if n^ > 0 { r^ = n^ % 50 * 2 } } write func f(r: &mut int, n: &int) { val s = r^ % 9 { val z = [&r^] s = s + z[0]^ % 9 + r^ % 9 } g(r, n) s = s % 90 + r^ % 100 g(&mut r^, &(s % 40 + 1)) write s, \" \", r^, \" \", r^ % 7, \" \" }
        func main() { val r = 4 f(&mut r, &10) write r }", &["32 66 3 66"]);
    // l'appel final rend le `r` de cette fonction-ci, pas celui qu'il a rempli
    accepte("require 0 <= n^ and n^ <= 9 down n^ func f(n: &int, r: &mut int) { val a = 0 r^ = n^ if n^ > 0 { f(&(n^ - 1), &mut a) } } func main() { val r = 7 f(&5, &mut r) write r }", &["5"]);
    accepte("require 0 <= n^ and n^ <= 9 down n^ func f(n: &int, a: &mut int, b: &mut int) { a^ = a^ % 50 + n^ if n^ > 0 { f(&(n^ - 1), b, a) } } func main() { val a = 10 val b = 20 f(&5, &mut a, &mut b) write a, \" \", b }", &["19 26"]);
    accepte("require 0 <= n^ and n^ <= 9 down n^ func f(n: &int, r: &mut int) { r^ = r^ % 50 + n^ if n^ > 0 { f(&(n^ - 1), &mut r^) } } func main() { val a = 10 f(&5, &mut a) write a }", &["25"]);
    // sortie rapide : `r` a changé avant, pendant, ou pas du tout
    accepte("down n^ func f(n: &int, r: &mut int, s: &mut int) { if n^ > 5 { s^ = 1 r^ = 6 } if n^ < 2 { if n^ == 1 { s^ = 2 } ret } val a = 0 f(&(n^ - 1), &mut a, s) f(&(n^ - 2), r, &mut a) r^ = r^ % 100 + a % 100 } func main() { val n = 0 keep 0 <= n while n < 8 { val r = 3 val s = 4 f(&n, &mut r, &mut s) write r, s, \" \" n = n + 1 } }",
        &["34 32 32 52 52 72 102 122 "]);
}
#[test]
fn sans_registre_possible() { // ces `&mut int` ne se contentent pas d'être lus et écrits : leur adresse sert
    accepte("func f(r: &mut int) { val m = r m^ = 5 } func main() { val r = 1 f(&mut r) write r }", &["5"]);
    accepte("func f(r: &mut int) { val m = &mut r^ m^ = 5 m^ = m^ + 1 } func main() { val r = 1 f(&mut r) write r }", &["6"]);
    accepte("write func f(r: &mut int) { r^ = 3 val v = [&r^] write v[0]^, r^ } func main() { val r = 1 f(&mut r) write r }", &["333"]);
    accepte("func g[T](a: &mut T, b: &mut T) { swap a^, b^ } func f(a: &mut int, b: &mut int) { a^ = 3 g(a, b) b^ = b^ % 10 + 1 } func main() { val a = 1 val b = 2 f(&mut a, &mut b) write a, b g(&mut a, &mut b) write a, b }", &["2442"]);
    accepte("func f(r: &mut int, n: &int) { r^ = n^ % 9 + 1 } func main() { val a = 0 val b = 0 par { f(&mut a, &3) f(&mut b, &4) } write a, b f(&mut a, &(b % 9 + 1)) write a }", &["457"]);
}
#[test]
fn pile_epuisee_malgre_les_registres() { // la place se contrôle toujours, même si l'on entre après la sortie rapide
    let m = lancer("down n^ func f(n: &int, r: &mut int) { r^ = 0 if n^ < 1 { ret } val a = 0 f(&(n^ - 1), &mut a) r^ = a % 7 + 1 } func main() { val r = 0 f(&900000000, &mut r) write r }", &[Mode::Machine], false).err().expect("la pile a une fin");
    assert!(m.contains("pile épuisée"), "{m}");
}
