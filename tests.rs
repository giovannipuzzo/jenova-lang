// rustc --edition 2024 -O --test jenova.rs -o tests.exe ; ./tests.exe
use super::{Mode, lancer};

// Chaque programme accepté tourne deux fois : dans la machine témoin, qui contrôle chaque accès et chaque contrat,
// puis en code machine. `lancer` vérifie que les deux écrivent la même chose et libèrent tout.
const DEUX: &[Mode] = &[Mode::Temoin, Mode::Machine];
pub fn accepte(src: &str, attendu: &[&str]) {
    match lancer(src, DEUX, false) {
        Ok(b) => assert_eq!(String::from_utf8_lossy(&b.sortie), attendu.concat(), "\n{src}"),
        Err(m) => panic!("refusé à tort :\n{m}\n{src}"),
    }
}
pub fn refuse(src: &str, motif: &str) {
    match lancer(src, DEUX, false) {
        Ok(_) => panic!("accepté à tort (attendu : {motif})\n{src}"),
        Err(m) => assert!(m.contains(motif), "mauvais motif, attendu « {motif} » :\n{m}\n{src}"),
    }
}
fn corps(c: &str) -> String { format!("func main() {{ {c} }}") }
pub fn ok(c: &str, attendu: &[&str]) { accepte(&corps(c), attendu) }
pub fn ko(c: &str, motif: &str) { refuse(&corps(c), motif) }

#[test]
fn syntaxe() {
    ok("write 1 + 2 * 3 - 4 / 2 # commentaire\n", &["5"]);
    ok("write 10 - 3 - 2 write -3 + 5 write not 1 == 2 and true", &["5", "2", "true"]);
    ok("val été = 3 write été", &["3"]);
    ok("val x = 1 { val x = 2 write x } write x", &["2", "1"]);
    ok("val x=1 x=2 if x>=2 {write 1} else if x==0 {write 2} else {write 3}", &["1"]);
    ko("write 1 +", "nom attendu");
    ko("val if = 1", "nom attendu");
    ko("val func = 1", "nom attendu");
    ko("let x = 1", "variable inconnue `let`");
    ko("y = 1", "variable inconnue");
    ko("write 12ab", "nombre invalide");
    ko("write 1 < 2 < 3", "opérandes incompatibles");
    ko("1 + 2", "nom attendu");
    ko("val x = 1 x + 2", "`=` attendu");
    refuse("func main() { write 1 ", "bloc jamais fermé");
    refuse("func main() { } }", "`func` attendu");
    refuse("fn main() { }", "`func` attendu");
    refuse("func main() { write 1 \0 write 2 }", "bloc jamais fermé");
    refuse("func f() { } func f() { } func main() { }", "déjà définie");
}

#[test]
fn preuves_avant_ce_qu_elles_decrivent() {
    // `require`, `ensure` et `down` avant `func`, dans l'ordre qu'on veut ; `keep` et `down` avant `while`
    accepte("require b^ != 0 require a^ >= 0 ensure q^ == a^ / b^ func div(a: &int, b: &int, q: &mut int) { q^ = a^ / b^ } func main() { val q = 0 div(&7, &2, &mut q) write q }", &["3"]);
    accepte("down n^ require n^ >= 0 write func f(n: &int) { write n^ if n^ > 0 { f(&(n^ - 1)) } } type P { a: int } require p.a > 0 write func g(p: &P) { write 9 / p.a } func main() { f(&2) g(&P(3)) }", &["2103"]);
    accepte("ensure x^ == old y^ and y^ == old x^ func echange[T](x: &mut T, y: &mut T) { swap x^, y^ } func main() { val a = 1 val b = 2 echange(&mut a, &mut b) write a, b }", &["21"]);
    accepte("func main() { val i = 0 val s = 0 keep 0 <= i and i <= 4 keep s == 2 * i down 4 - i while i != 4 { s = s + 2 i = i + 1 } write s, 8 / i }", &["82"]);
    accepte("func main() { val i = 0 if true { } keep 0 <= i while i < 2 { val j = 0 keep 0 <= j while j < 2 { write i, j, \" \" j = j + 1 } i = i + 1 } while i < 3 { i = i + 1 } write i }", &["00 01 10 11 3"]);
    // un contrat ne déborde pas sur la fonction d'avant, ni sur celle d'après
    refuse("require a^ > 0 func f(a: &int) { } write func g(a: &int) { write 1 / a^ } func main() { }", "diviseur");
    refuse("write func g(a: &int) { write 1 / a^ } require a^ > 0 func f(a: &int) { } func main() { }", "diviseur");
    // l'ancienne place est refusée, en disant où écrire
    for c in ["require a^ > 0", "ensure a^ == old a^", "down a^"] { let mot = c.split(' ').next().unwrap(); refuse(&format!("func f(a: &int) {c} {{ }} func main() {{ }}"), &format!("colonne 17 : `{mot}` se place avant `func`")) }
    for c in ["keep 0 <= i", "down 3 - i"] { let mot = &c[..4]; refuse(&format!("func main() {{ val i = 0 while i < 3 {c} {{ i = i + 1 }} }}"), &format!("colonne 37 : `{mot}` se place avant `while`")) }
    // rien ne reste en l'air
    for (s, m) in [("require 1 > 0", "`func` attendu"), ("func main() { } ensure 1 > 0", "`func` attendu"), ("require 1 > 0 type T { } func main() { }", "`func` attendu, `type` trouvé"), ("require 1 > 0 { } func main() { }", "`func` attendu, `{` trouvé"),
        ("require 1 > 0 using b func main() { }", "`func` attendu, `using` trouvé"), ("require 1 > 0 val func main() { }", "`func` attendu, `val` trouvé"), ("down 1 down 2 func f() { } func main() { }", "`func` attendu, `down` trouvé"), ("require \"{\" func main() { }", "`bool` attendu"),
        ("require func main() { }", "`func` trouvé"), ("func main() { keep 1 > 0 }", "`while` attendu, `}` trouvé"), ("func main() { val i = 0 keep 0 <= i i = 1 }", "`while` attendu, `i` trouvé"), ("func main() { down 3 down 2 while true { } }", "`while` attendu, `down` trouvé")] { refuse(s, m) }
    // un emprunt lu seulement par `keep` dure jusqu'à la fin de la boucle
    refuse("func main() { val x = 1 val r = &x val i = 0 keep r^ == 1 while i < 3 { x = 2 i = i + 1 } }", "encore empruntée par `r`");
}

#[test]
fn ecriture() {
    // chaque morceau s'écrit à la suite ; seul `"\n"` va à la ligne
    ok(r#"write 1, 2 write 3"#, &["1", "2", "3"]);
    ok(r#"val x = 5 write "x = ", x, "\n" write x > 1"#, &["x = ", "5", "\n", "true"]);
    ok(r#"write "a\tb \"c\" \\ été\n\n""#, &["a\tb \"c\" \\ été\n\n"]);
    ok(r#"write "" write "\\""#, &["", "\\"]);
    // dans un texte, ni `#` ni les accolades ne comptent ; dans un commentaire, les guillemets non plus
    ok("write \"# } {\" # \" } \n write 2", &["# } {", "2"]);
    ko(r#"write "a\q""#, "échappement inconnu");
    ko("write \"abc\n write 1", "texte jamais fermé");
    ko(r#"write "abc\""#, "texte jamais fermé"); // le `\"` ne ferme pas
    ko("write", "nom attendu");
    ko("write 1,", "nom attendu");
    ko("write [0; 1]", "`write` affiche");
    refuse(r#"require "a" func f() { } func main() { }"#, "`bool` attendu");
}

#[test]
fn contrats_avant_tout() {
    // 1. les contrats de tout le fichier passent avant le moindre corps, même mal écrit
    refuse("func f() { 1 + } require x^ > 0 and x^ < 0 func g(x: &int) { } func main() { }", "aucun appel ne peut respecter require `x^ > 0 and x^ < 0`");
    refuse("func f() { 1 + } require x^ > 0 require 2 * x^ < 2 func g(x: &int) { } func main() { }", "aucun appel ne peut respecter require `2 * x^ < 2`");
    refuse("func f() { 1 + } ensure r^ > 1 ensure r^ == old r^ and old r^ < 0 func g(r: &mut int) { } func main() { }", "aucun résultat ne peut respecter ensure");
    refuse("func f() { 1 + } require a^ > 0 ensure a^ < 0 func g(a: &int) { } func main() { }", "aucun résultat ne peut respecter ensure"); // `a` n'est pas modifiable
    refuse("func f() { 1 + } ensure v.len < 0 func g(v: &mut vec int) { } func main() { }", "aucun résultat ne peut respecter ensure");
    refuse("func f() { 1 + } require a^ func g(a: &int) { } func main() { }", "`bool` attendu");
    refuse("func f() { 1 + } ensure a^^ == 1 func g(a: &cell int) { } func main() { }", "n'est pas suivi");
    refuse("func f() { 1 + }", "il manque `func main()`");
    // un contrat difficile mais possible n'est pas refusé
    accepte("require n^ > 0 and p^ - n^ >= minint ensure p^ < old p^ func f(p: &mut int, n: &int) { p^ = p^ - n^ } func main() { val x = 1 f(&mut x, &3) write x }", &["-2"]);
    accepte("require a^ * b^ == 6 or a^ == 0 func f(a: &int, b: &int) { } func main() { }", &[]);
    // 2. tous les corps sont lus avant la première preuve : lire ne coûte presque rien, prouver coûte cher
    refuse("write func f(a: &int) { write 1 / a^ } func g() { 1 + } func main() { }", "nom attendu");
    // 3. les contrats étant lus d'abord, une fonction peut être appelée avant sa définition
    accepte("func main() { f(&1) } require a^ > 0 write func f(a: &int) { write a^ }", &["1"]);
    refuse("func main() { f(&0) } require a^ > 0 write func f(a: &int) { write a^ }", "require `a^ > 0` de `f`");
    accepte("require n^ >= 0 down n^ func pair(n: &int, r: &mut bool) { if n^ == 0 { r^ = true } else { impair(&(n^ - 1), r) } }
             require n^ >= 0 down n^ func impair(n: &int, r: &mut bool) { if n^ == 0 { r^ = false } else { pair(&(n^ - 1), r) } }
             func main() { val r = false pair(&10, &mut r) write r }", &["true"]);
}

#[test]
fn premiere_erreur_du_source() {
    // Les preuves se partagent entre plusieurs cœurs : l'erreur rendue doit rester la première du fichier,
    // que la fonction fautive soit la plus lente ou la plus rapide à vérifier.
    let lente = "val s = 0 ".to_string() + &"if a^ > s { s = a^ } else { s = 1 - s / 2 } ".repeat(5);
    for (l130, l131) in [(lente.as_str(), ""), ("", lente.as_str())] {
        let src: String = (0..400).map(|k| match k {
            130 => format!("write func f{k}(a: &int) {{ {l130} write 1 / a^ }}\n"),
            131.. => format!("write func f{k}(a: &int) {{ {l131} write 2 / a^ }}\n"),
            _ => format!("require a^ > {k} write func f{k}(a: &int) {{ write 1 / a^ }}\n"),
        }).collect();
        for _ in 0..20 { refuse(&format!("{src}func main() {{ }}"), "ligne 131, ") }
        let src = src.replace("{ ", "{ 1 + ").replacen("func f200(a: &int)", "require a^ != a^ func f200(a: &int)", 1).replacen("func f300(a: &int)", "require false func f300(a: &int)", 1);
        for _ in 0..20 { refuse(&format!("{src}func main() {{ }}"), "ligne 201, ") } // de même pour les contrats
    }
}

const PLUS1: &str = "require a^ < maxint ensure r^ == a^ + 1 func plus1(a: &int, r: &mut int) { r^ = a^ + 1 }\n";

#[test]
fn arguments_par_reference() {
    // déclaration : jamais par valeur, quel que soit le type
    for t in ["int", "bool", "text", "vec int", "box int", "rc int", "cell int"] {
        refuse(&format!("func f(a: {t}) {{ }} func main() {{ }}"), "se passe par référence");
        accepte(&format!("func f(a: &{t}, b: &mut {t}) {{ }} func main() {{ }}"), &[]);
    }
    accepte("write func f(a: &&int, b: &box &int) { write a^^, b^^^ } func main() { val x = 1 val r = &x f(&r, &box r) }", &["11"]);
    // appel : `&` et `&mut` s'écrivent, comme en Rust
    accepte(&format!("{PLUS1}func main() {{ val x = 4 val r = 0 plus1(&x, &mut r) write r }}"), &["5"]);
    refuse(&format!("{PLUS1}func main() {{ val x = 4 val r = 0 plus1(x, &mut r) }}"), "écrire `&`");
    refuse(&format!("{PLUS1}func main() {{ val x = 4 val r = 0 plus1(&x, r) }}"), "écrire `&mut`");
    refuse(&format!("{PLUS1}func main() {{ val x = 4 val r = 0 plus1(&x, &r) }}"), "mauvais type");
    refuse(&format!("{PLUS1}func main() {{ val v = [0; 1] val r = 0 plus1(&v, &mut r) }}"), "mauvais type");
    refuse(&format!("{PLUS1}func main() {{ plus1(&1) }}"), "attend 2 argument(s), 1 donné(s)");
    // une référence reçue se transmet telle quelle, et reste utilisable après l'appel
    accepte(&format!("{PLUS1}require a^ + 2 <= maxint ensure r^ == a^ + 2 func plus2(a: &int, r: &mut int) {{ val t = 0 plus1(a, &mut t) plus1(&t, r) plus1(a, &mut t) r^ = t + 1 }}
              func main() {{ val r = 0 plus2(&5, &mut r) write r }}"), &["7"]);
    accepte("ensure a^ == old b^ and b^ == old a^ func echange(a: &mut int, b: &mut int) { val t = a^ a^ = b^ b^ = t }
             func main() { val x = 1 val y = 2 echange(&mut x, &mut y) write x write y write 1 / (x - y) }", &["2", "1", "1"]);
    // lire à travers `&` ne permet pas d'écrire
    refuse("func f(a: &int) { a^ = 1 } func main() { }", "pointeur partagé");
}

#[test]
fn aucune_valeur_renvoyee() {
    refuse("func f(a: &int): int { } func main() { }", "ne renvoie rien");
    refuse("func f(a: &int) { ret a^ } func main() { }", "`ret` ne renvoie rien");
    refuse("func g() { } func f() { ret g() } func main() { }", "`ret` ne renvoie rien");
    refuse("write func f() { ret write 1 } func main() { }", "`ret` ne renvoie rien"); // code mort
    refuse(&format!("{PLUS1}func main() {{ val r = 0 val y = plus1(&1, &mut r) }}"), "`plus1(…)` ne renvoie rien");
    refuse(&format!("{PLUS1}func main() {{ val r = 0 write 1 + plus1(&1, &mut r) }}"), "`plus1(…)` ne renvoie rien");
    refuse("func f() { } func main() { g() }", "fonction inconnue `g`");
    // `ret` sort tout de suite, en libérant ce que les blocs ouverts possèdent
    accepte("func f(n: &int, r: &mut int) { val a = box 1 while true { val b = [0; 3] if n^ > 0 { val c = rc 2 r^ = c^ ret } r^ = b.len ret } r^ = 9 }
             func main() { val r = 0 f(&1, &mut r) write r f(&0, &mut r) write r }", &["2", "3"]);
    ok("write 1 if true { ret } write 2", &["1"]);
    // un appel rend sa place sur la pile (limite : un million de cases), même quitté par `ret`
    accepte("require 0 <= r^ and r^ <= 1000000 ensure old r^ <= r^ and r^ <= old r^ + 2 func f(n: &int, r: &mut int) { val a = 1 val b = 2 if n^ > 0 { r^ = r^ + a ret } r^ = r^ + b } func main() { val i = 0 val r = 0 keep 0 <= r and r <= 2 * i while i < 400000 { f(&i, &mut r) i = i + 1 } write r }", &["400001"]);
    // le contrat est exigé à chaque sortie
    refuse("ensure r^ == 1 func f(n: &int, r: &mut int) { if n^ > 0 { ret } r^ = 1 } func main() { }", "ensure");
    accepte("ensure r^ == 1 func f(n: &int, r: &mut int) { r^ = 1 if n^ > 0 { ret } r^ = 2 r^ = 1 } func main() { val r = 0 f(&1, &mut r) write r }", &["1"]);
    ok("val result = 1 write result", &["1"]); // plus de valeur de retour : `result` est un nom comme un autre
}

#[test]
fn temporaires() {
    accepte(&format!("{PLUS1}func main() {{ val r = 0 val v = [0; 7] plus1(&5, &mut r) write r plus1(&(r * 2), &mut r) write r }}"), &["6", "13"]);
    accepte(&format!("{PLUS1}func main() {{ val r = 0 val v = [0; 7] plus1(&v.len, &mut r) write r plus1(&-3, &mut r) write r plus1(&r, &mut 0) write r }}"), &["8", "-2", "-2"]);
    ok("val r = &5 write r^ val s = &mut 5 s^ = s^ + 1 write s^", &["5", "6"]);
    ok("val x = 1 val r = &mut (x) r^ = 5 write x", &["5"]); // des parenthèses ne font pas une copie
    // le temporaire possède sa valeur : libéré une fois par tour, sorti de la variable qu'il a prise
    accepte("require b^^ < 100 write func f(v: &vec int, b: &box int) { write v.len + b^^ } func main() { val i = 0 while i < 3 { f(&[0; 2], &box i) i = i + 1 } }", &["2", "3", "4"]);
    ko("val b = box 5 val r = &box b write b^", "a été déplacée");
    ok("val v = [1; 2] val r = &mut clone v r[0] = 9 write v[0] + r[0]", &["10"]);
    // il vit jusqu'à la fin de son bloc, pas plus
    ko("val a = 0 val r = &a { r = &5 } write r^", "ne vit pas assez longtemps");
    ok("val a = 0 val r = &a { r = &5 write r^ }", &["5"]);
    // il est calculé dans l'ordre des arguments
    refuse("func f(a: &mut int, b: &int) { } func main() { val x = 1 f(&mut x, &(x + 1)) }", "même appel");
    accepte("func f(a: &int, b: &mut int) { b^ = a^ } func main() { val x = 1 f(&(x + 1), &mut x) write x }", &["2"]);
    ok("val x = 1 val r = & &x write r^^", &["1"]);
    refuse("require &1 == &1 func f() { } func main() { }", "un contrat ne peut");
    accepte("down n^ func fact(n: &int, r: &mut int) { if n^ <= 1 { r^ = 1 ret } fact(&(n^ - 1), r) if n^ < 1000 and 0 < r^ and r^ < 1000000 { r^ = n^ * r^ } } func main() { val r = 0 fact(&5, &mut r) write r }", &["120"]);
}

#[test]
fn preuves() {
    let div = "require b^ != 0 require b^ != -1 or a^ > minint ensure q^ == a^ / b^ func div(a: &int, b: &int, q: &mut int) { q^ = a^ / b^ }\n";
    accepte(&format!("{div}func main() {{ val q = 0 div(&7, &2, &mut q) write q write 1 / (q - 2) }}"), &["3", "1"]);
    refuse(&format!("{div}func main() {{ val q = 0 div(&7, &0, &mut q) }}"), "require `b^ != 0` de `div`");
    refuse(&format!("{div}func f(x: &int, r: &mut int) {{ div(&1, x, r) }} func main() {{ }}"), "require `b^ != 0`");
    accepte(&format!("{div}func f(x: &int, r: &mut int) {{ if x^ == 0 {{ r^ = 0 ret }} div(&9, x, r) }} func main() {{ val r = 1 f(&0, &mut r) write r f(&3, &mut r) write r }}"), &["0", "3"]);
    refuse("func f(a: &int, b: &int, q: &mut int) { q^ = a^ / b^ } func main() { }", "diviseur différent de zéro");
    refuse("ensure m^ >= a^ and m^ >= b^ func max(a: &int, b: &int, m: &mut int) { if a^ > b^ { m^ = b^ } else { m^ = a^ } } func main() { }", "ensure");
    accepte("ensure m^ >= a^ and m^ >= b^ func max(a: &int, b: &int, m: &mut int) { m^ = b^ if a^ > b^ { m^ = a^ } } func main() { val m = 0 max(&3, &9, &mut m) write m }", &["9"]);
    refuse("ensure m^ >= a^ func max(a: &int, b: &int, m: &mut int) { } func main() { }", "ensure"); // résultat oublié
    accepte("require 2 * x^ == 6 ensure x^ == 3 func f(x: &int) { } func main() { f(&3) }", &[]);
    refuse("require 2 * x^ == 7 func f(x: &int) { } func main() { f(&3) }", "require");
    refuse("require 1 > 0 func main() { }", "`main`");
    // `old` dans un require vise bien les arguments, pas l'appelant
    refuse("require old b^ != 0 write func g(b: &int) { write 1 / b^ } require a^ != 0 write func f(a: &int) { g(&0) } func main() { f(&1) }", "require");
}

#[test]
fn boucles() {
    ok("val i = 0 while i < 3 { i = i + 1 } write i", &["3"]);
    ok("val v = [7; 3] val i = 0 keep 0 <= i while i < v.len { v[i] = i i = i + 1 } write v[2]", &["2"]);
    ko("val v = [7; 3] val i = 0 while i < v.len { v[i] = i i = i + 1 }", "indice dans les bornes");
    ko("val v = [7; 3] val i = 0 keep 0 <= i while i <= v.len { v[i] = i i = i + 1 }", "indice dans les bornes");
    ko("val i = 0 keep i < 9 while i < 9 { i = i + 1 }", "après un tour de boucle");
    ko("val i = 5 keep i < 5 while i < 9 { i = i + 1 }", "à l'entrée de la boucle");
    ok("val i = 0 while i < 3 { i = i + 1 } write 9 / i", &["3"]); // sortie de boucle : i >= 3
    ko("val i = 0 while i < 3 { i = i + 1 } write 1 / (i - 3)", "diviseur");
    // `keep` et `down` lisent les variables comme le reste : ni déplacées, ni prêtées en `&mut`
    ko("val v = [1] val w = v val i = 0 keep v.len == 1 while i < 3 { i = i + 1 }", "a été déplacée");
    ko("val v = [1] val w = v val i = 0 keep i >= 0 down 3 - i + v.len while i < 3 { i = i + 1 }", "a été déplacée");
    ko("val x = 1 val r = &mut x val i = 0 keep x == 1 while i < 3 { i = i + 1 } r^ = 2", "encore empruntée par `r`");
    ok("val x = 1 val r = &mut x r^ = 2 val i = 0 keep x == 2 and i <= 3 while i < 3 { i = i + 1 } write 9 / (x + i)", &["1"]);
    ok("val i = 0 keep i <= 3 while i < 3 { i = i + 1 } write 9 / i", &["3"]);
    ok("val i = 0 val s = 0 keep i <= 3 and s == 2 * i while i < 3 { val j = 0 keep j <= 2 and s == 2 * i + j while j < 2 { s = s + 1 j = j + 1 } i = i + 1 } write s", &["6"]);
    // un appel dans le corps modifie i par référence : la boucle doit oublier son ancienne valeur
    refuse("require p^ < maxint ensure p^ > old p^ func inc(p: &mut int) { p^ = p^ + 1 } func main() { val i = 0 while i < 3 { inc(&mut i) } write 1 / (i - 3) }", "diviseur");
    refuse("func inc(p: &mut int) { if p^ < 9 { p^ = p^ + 1 } } func main() { val i = 0 val n = 0 while n < 3 { inc(&mut i) n = n + 1 } if i != 0 { write 1 / 0 } }", "diviseur");
}

#[test]
fn possession() {
    ok("val a = box 5 val b = a write b^", &["5"]);
    ko("val a = box 5 val b = a write a^", "a été déplacée");
    ok("val a = box 5 val b = a a = box 6 write a^ + b^", &["11"]);
    ko("val a = box 5 if 1 < 2 { val b = a } write a^", "a été déplacée");
    ko("val a = box 5 val i = 0 while i < 2 { val b = a i = i + 1 }", "déplacée par la boucle");
    ok("val i = 0 while i < 3 { val b = box i i = i + 1 }", &[]);
    ok("val x = 5 val y = x write x + y", &["10"]);
    ok("val a = box box 5 write a^^ a^ = box 7 write a^^", &["5", "7"]);
    ko("val a = box box 5 val b = a^", "déplacer hors d'un pointeur");
    // une fonction ne prend jamais possession : l'appelant garde sa valeur
    accepte("func f(v: &vec int) { } func main() { val v = [0; 2] f(&v) write v.len }", &["2"]);
    refuse("func f(v: &vec int) { val w = v^ } func main() { }", "déplacer hors d'un pointeur");
    // elle peut en revanche remplacer le contenu : l'ancien est libéré, le nouveau appartient à l'appelant
    accepte("require n^ >= 0 ensure v.len == n^ func serie(n: &int, v: &mut vec int) { val w = [1; n^] v^ = w } func main() { val v = [0; 2] serie(&4, &mut v) write v[3] }", &["1"]);
    refuse("write func f(v: &mut vec int) { val w = [1; 3] v^ = w write w.len } func main() { }", "a été déplacée");
}

#[test]
fn emprunts() {
    ok("val x = 1 val a = &x val b = &x write a^ + b^ + x", &["3"]);
    ok("val x = 1 val r = &mut x r^ = 5 write x", &["5"]);
    ok("val x = 1 val r = &mut x r^ = 5 write 10 / x", &["2"]); // la preuve suit l'écriture faite par r
    ko("val x = 1 val r = &mut x write x r^ = 5", "encore empruntée par `r`");
    ko("val x = 1 val a = &x x = 2 write a^", "encore empruntée par `a`");
    ko("val x = 1 val a = &x val r = &mut x write a^", "encore empruntée par `a`");
    ko("val x = 1 val r = &mut x r^ = x", "encore empruntée par `r`");
    ko("val x = 1 val r = &x r^ = 2", "pointeur partagé");
    ko("val v = [0; 2] val r = &v val w = v write r.len", "encore empruntée par `r`");
    refuse("func f(a: &mut int, b: &mut int) { } func main() { val x = 1 f(&mut x, &mut x) }", "même appel");
    refuse("func f(a: &mut int, b: &int) { } func main() { val x = 1 f(&mut x, &x) }", "même appel");
    refuse("func f(a: &int, b: &mut int) { } func main() { val x = 1 f(&x, &mut x) }", "même appel");
    refuse("func f(a: &mut int, b: &mut int) { } func g(p: &mut int) { f(p, p) } func main() { }", "même appel");
    refuse("func f(a: &mut int) { } func main() { val x = 1 val r = &x f(&mut x) write r^ }", "encore empruntée par `r`");
    accepte("require a^ == b^ and b^ == 1 write func f(a: &int, b: &int) { write a^ + b^ } func main() { val x = 1 f(&x, &x) }", &["2"]);
    // l'emprunt d'un appel s'arrête avec lui
    accepte("ensure a^ == 3 func f(a: &mut int) { a^ = 3 } func main() { val x = 1 f(&mut x) f(&mut x) x = x + 1 write x }", &["4"]);
    // réemprunt : r reste utilisable après p, pas pendant
    ok("val x = 1 val r = &mut x val p = r p^ = 2 r^ = r^ + 1 write 9 / x", &["3"]);
    ko("val x = 1 val r = &mut x val p = r r^ = 3 p^ = 2", "encore empruntée par `p`");
    // emprunt vivant à travers les tours de boucle
    ko("val x = 1 val y = 2 val r = &x val i = 0 while i < 2 { y = 3 write r^ r = &y i = i + 1 }", "encore empruntée par `r`");
    // r est relu au tour suivant : b ne peut pas être remplacé après sa dernière mention
    ko("val b = box 1 val r = &b^ val i = 0 while i < 2 { write r^ b = box 2 i = i + 1 }", "encore empruntée par `r`");
    ok("val x = 1 val y = 1 val r = &mut x r^ = 5 r = &mut y r^ = 2 write 10 / x", &["2"]); // réaffecter r fige x à 5
    ko("val v = [0; 3] val r = &mut v v[r.len - 1] = 1 r[0] = 2", "encore empruntée par `r`");
    ok("val v = [0; 3] val r = &v v[r.len - 1] = 1 write v[2]", &["1"]);
    // la gauche de `=` est évaluée après la droite : r doit tenir jusque-là
    ko("val w = [0; 3] val r = &mut w r^ = w", "encore empruntée par `r`");
}

#[test]
fn durees_de_vie() {
    ko("val a = 0 val r = &a { val x = 1 r = &x } write r^", "ne vit pas assez longtemps");
    ok("val a = 0 val r = &a { val x = 1 r = &x write r^ }", &["1"]);
    ok("val v = [4; 2] val p = &v[0] write p^", &["4"]);
    ko("val v = [4; 2] val p = &v[0] v[0] = 1 write p^", "encore empruntée par `p`");
    ko("val v = [4; 2] val p = &v[0] val w = v write p^", "encore empruntée par `p`");
    ok("val x = 1 val b = box &x write b^^", &["1"]);
    // un paramètre peut viser une variable locale tant qu'il ne sert plus après elle
    accepte("write func f(a: &int) { { val x = 7 a = &x write a^ } } func main() { f(&1) }", &["7"]);
    refuse("write func f(a: &int) { { val x = 7 a = &x } write a^ } func main() { f(&1) }", "ne vit pas assez longtemps");
    // r vise x ou y selon la branche : les deux restent empruntées
    ko("val x = 1 val y = 2 val r = &mut x if x > 0 { r = &mut y } write y r^ = 9", "encore empruntée par `r`");
    ko("val x = 1 val y = 2 val r = &mut x if x > 0 { r = &mut y } write x r^ = 9", "encore empruntée par `r`");
    ok("val x = 1 val y = 2 val r = &mut x if y > 0 { r = &mut y } r^ = 9 write x write y", &["1", "9"]);
}

#[test]
fn contrats_et_emprunts() {
    let aj = "require -99 < p^ + n^ and p^ + n^ < 99 ensure p^ == old p^ + n^ func aj(p: &mut int, n: &int) { p^ = p^ + n^ }\n";
    accepte(&format!("{aj}func main() {{ val x = 1 aj(&mut x, &2) aj(&mut x, &2) write 10 / x }}"), &["2"]);
    refuse(&format!("{aj}func main() {{ val x = 1 aj(&mut x, &-1) write 10 / x }}"), "diviseur");
    refuse("require p^ < 9 ensure p^ == old p^ + 1 func aj(p: &mut int) { p^ = p^ + 2 } func main() { }", "ensure");
    refuse("func aj(p: &mut int) { p^ = 0 } func main() { val x = 1 aj(&mut x) write 1 / x }", "diviseur");
    // sans contrat, un argument `&` reste connu : la fonction n'a pas pu le changer
    accepte("func f(p: &int) { } func main() { val x = 1 f(&x) write 1 / x }", &["1"]);
    // réaffecter p ne change pas ce que le contrat dit de l'ancien p
    refuse("require q^ == 7 ensure p^ == 7 func f(p: &mut int, q: &mut int) { p = q } func main() { }", "ensure");
    refuse("ensure p^ == 7 func f(p: &mut int) { p = &mut 7 } func main() { }", "ensure");
    accepte("ensure v.len == old v.len func z(v: &mut vec int) { val i = 0 keep 0 <= i and v.len == old v.len while i < v.len { v[i] = 1 i = i + 1 } }
             func main() { val v = [0; 3] z(&mut v) write v[2] }", &["1"]);
    refuse("func z(v: &mut vec int) { v^ = [0; 0] } func main() { val v = [0; 3] z(&mut v) write v[2] }", "indice dans les bornes");
    // un contrat peut lire hors d'un `vec` : la valeur est alors quelconque, et rien ne se prouve dessus
    accepte("require 0 <= v[0].len + v[0][0] func f(v: &vec text) { } func main() { f(&vec text) }", &[]);
    refuse("require v[3] == 1 func f(v: &vec int) { } func main() { f(&[1, 1]) }", "require");
    refuse("require b^ > 0 func f(a: &int) { val b = 1 } func main() { }", "variable inconnue `b`");
    refuse("func f(a: &int) { val b = 1 keep old b == 1 while b < 2 { b = b + 1 } } func main() { }", "`old` ne vise que les paramètres");
}

#[test]
fn pointeurs_intelligents() {
    ok("val a = rc 5 val b = clone a write a^ + b^", &["10"]);
    ko("val a = rc 5 a^ = 6", "pointeur partagé");
    ok("val a = rc cell 5 val b = clone a b^^ = 7 write a^^", &["7"]);
    ko("val a = rc cell 5 val r = &mut a^^", "pointeur partagé");
    ko("val a = cell 5 val r = &mut a^", "sans emprunt");
    ko("val a = cell 5 write 1 / a^", "diviseur"); // contenu jamais supposé connu
    ko("val a = cell box 5", "`cell` ne contient que");
    ok("val v = [1; 2] val w = clone v w[0] = 9 write v[0] + w[0]", &["10"]);
    ok("val b = box [3; 2] b^[1] = 4 write b[0] + b[1] write b.len", &["7", "2"]);
    // à travers un argument : partager un `rc`, écrire dans un `cell` prêté en lecture
    accepte("func partage(a: &rc int, b: &mut rc int) { b^ = clone a^ } func main() { val a = rc 5 val b = rc 6 partage(&a, &mut b) write b^ }", &["5"]);
    accepte("func note(c: &cell int) { val n = c^^ if n < 9 { c^^ = n + 1 } } func main() { val c = cell 1 note(&c) note(&c) write c^ }", &["3"]);
}

#[test]
fn arithmetique() {
    ok("write 7 % 3 write -7 / 2 write -7 % 3", &["1", "-3", "-1"]);
    accepte("require i^ >= 0 and v.len > 0 write func f(i: &int, v: &vec int) { write v[i^ % v.len] } func main() { val v = [3; 4] f(&9, &v) }", &["3"]);
    refuse("require v.len > 0 write func f(i: &int, v: &vec int) { write v[i^ % v.len] } func main() { }", "indice dans les bornes");
    ko("val x = 9223372036854775807 write x + 1", "`+` tient sur 64 bits");
    ko("val x = 4000000000 write x * x * x * x * x * x", "`*` tient sur 64 bits");
    // court-circuit : l'indice n'est lu que si la garde est vraie
    accepte("write func f(v: &vec int, i: &int) { write 0 <= i^ and i^ < v.len and v[i^] == 0 } func main() { val v = [0; 2] f(&v, &5) f(&v, &1) }", &["false", "true"]);
    refuse("write func f(v: &vec int, i: &int) { write 0 <= i^ or v[i^] == 0 } func main() { }", "indice dans les bornes");
}

#[test]
fn affichage_annonce() { // `write` avant `func` : cette fonction affiche du texte. Sans lui, elle n'en affiche pas, ni ce qu'elle appelle.
    accepte("write func f(a: &int) { write a^ } func main() { f(&3) write 4 }", &["3", "4"]);
    accepte("require a^ > 0 write ensure r^ == a^ func f(a: &int, r: &mut int) { r^ = a^ write 1 / a^ } func main() { val r = 0 f(&1, &mut r) write r }", &["1", "1"]);
    accepte("# un mot sur f\nrequire n^ >= 0 down n^ write\nfunc f(n: &int) { if n^ > 0 { write n^ f(&(n^ - 1)) } } write func g[T](x: &T) { f(&2) } func main() { g(&true) }", &["2", "1"]);
    let sans = "`f` affiche du texte sans l'annoncer : écrire `write` avant `func`";
    refuse("func main() { }\nfunc f(a: &int) { val b = a^ write b write a^ }", &format!("ligne 2, colonne 30 : {sans}"));
    for c in ["if a^ > 0 { } else { write 1 }", "val i = 0 while i < 3 { i = i + 1 write i }", "{ ret } write 1", "val m = mutex 1 lock x = m { write x^ }", "if false { write 1 }"] { refuse(&format!("func f(a: &int) {{ {c} }} func main() {{ }}"), sans) }
    // de proche en proche : appeler une fonction qui affiche, c'est afficher
    let g = "`g` affiche du texte en appelant `f`, sans l'annoncer : écrire `write` avant `func`";
    refuse("write func f() { write 1 }\nfunc g() { f() } func main() { g() }", &format!("ligne 2, colonne 12 : {g}"));
    refuse("write func f() { write 1 } func g() { par { f() } } func main() { }", g);
    refuse("func f() { main() } func main() { }", "`f` affiche du texte en appelant `main`"); // `main` n'annonce rien : il peut toujours afficher
    // une annonce fausse est refusée aussi : elle reste donc vraie quand le programme change
    refuse("func main() { }\nrequire a^ > 0 write func f(a: &int) { }", "ligne 2, colonne 16 : `write` en trop : `f` n'affiche rien");
    refuse("require n^ >= 0 down n^ write func f(n: &int) { if n^ > 0 { f(&(n^ - 1)) } } func main() { }", "`write` en trop");
    refuse("write func main() { }", "`write` en trop");
    accepte("write func main() { write 1 }", &["1"]);
    accepte("ensure r.len >= old r.len func f(r: &mut text) { append r, \"write\", 1 } func main() { val r = \"\" f(&mut r) write r }", &["write1"]); // composer un texte n'est pas l'afficher
    refuse("func f() write { write 1 } func main() { }", "colonne 10 : `write` se place avant `func`");
    refuse("write write func f() { write 1 } func main() { }", "colonne 7 : `func` attendu, `write` trouvé");
    refuse("write 1 func f() { write 1 } func main() { }", "colonne 7 : `func` attendu, `1` trouvé");
    refuse("write 1 + 2", "colonne 7 : `func` attendu, `1` trouvé"); // un programme sans `main`
    refuse("write type T { } func main() { }", "`func` attendu");
}

#[test]
fn numero_de_version() {
    // Le journal commence par la version du compilateur, et aucune version n'y manque.
    let lit = |v: &str| -> [u32; 3] { v.split('.').map(|n| n.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap() };
    let v: Vec<_> = include_str!("CHANGELOG.md").lines().filter_map(|l| l.strip_prefix("## ")).map(|t| lit(t.split(' ').next().unwrap())).collect();
    assert_eq!(v[0], lit(super::VERSION));
    for d in v.windows(2) { let [a, b, c] = d[1]; assert!([[a, b, c + 1], [a, b + 1, 0], [a + 1, 0, 0]].contains(&d[0]), "{:?} ne suit pas {:?}", d[0], d[1]) }
    assert_eq!(v.last(), Some(&[0, 1, 0]));
}

#[test]
fn demo() {
    accepte(include_str!("demo.jnv"), &["7 * 7 = 49, prouvé : 100\n", "625 est en case 25\n", "5 4 3 2 1 0 \n", "premier : Lilia\n", "gauche puis droite 42 (21 octets)\n", "25\n",
        "journal : ouvert\n", "somme : 332833500\n", "longueur 1000\n"]);
}

#[test]
fn coloration() { // la grammaire de VS Code connaît tous les mots réservés du lexer : en ajouter un sans couleur échoue ici
    let motifs: String = include_str!("vscode/syntaxes/jenova.tmLanguage.json").lines().filter(|l| l.contains("\"match\"") || l.contains("\"begin\"")).collect();
    let motifs = motifs.replace(r"\\b", " "); // `\b`, une limite de mot, s'écrit avec deux barres en JSON
    let mots: Vec<_> = motifs.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let oublies: Vec<_> = super::lecture::RESERVES.iter().filter(|m| !mots.contains(m)).collect();
    assert!(!include_str!("vscode/syntaxes/jenova.tmLanguage.json").contains("require|ensure|down)"), "un `type` s'arrête aussi au contrat de la fonction qui le suit");
    assert!(oublies.is_empty(), "sans couleur dans vscode/syntaxes/jenova.tmLanguage.json : {oublies:?}");
}
