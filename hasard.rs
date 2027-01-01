// Programmes au hasard. On les fait grandir instruction par instruction, en gardant celles que le vérificateur accepte.
// Tout programme accepté tourne dans la machine témoin, qui s'arrête sur « BUG » au premier accès interdit ou contrat
// faux, puis en code machine : les deux sorties doivent être identiques et toute la mémoire rendue.
// `if E { val z = [0; -1] }` n'est accepté que si E est prouvée impossible : l'exécution contrôle donc aussi les preuves.
//   Plus long : TOURS=20000 GRAINE=7 ./tests.exe hasard
use super::{Mode, lancer};

struct Alea(u64);
impl Alea {
    fn n(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % n }
    fn un<'x>(&mut self, v: &[&'x str]) -> &'x str { v[self.n(v.len())] }
}
#[derive(Clone)]
struct Sig { nom: String, params: Vec<String>, ecrit: bool }
struct Gen { r: Alea, vars: Vec<(String, String)>, fns: Vec<Sig>, k: usize, dans_fonction: bool, refs: bool } // refs : programme centré sur les emprunts, où tout se prête, se déplace et s'échange

const TYPES: &str = "type P { a: int, b: text, c: vec int }\ntype Q[T] { x: T, n: int }\ntype R { r: &int, k: int }\ntype N { s: vec &N }\ntype L { n: int, v: vec L, t: text }\n";
const LOCAUX: [&str; 44] = ["L", "vec L", "vec L", "box L", "rc L", "int", "int", "int", "int", "bool", "text", "text", "vec int", "vec int", "vec text", "vec P", "vec vec int", "box int", "box text", "rc int", "rc cell int", "rc refcell text", "arc mutex int",
    "refcell vec int", "refcell P", "mutex P", "cell int", "P", "P", "Q[int]", "Q[text]", "R", "&int", "&mut int", "&vec int", "&mut vec int", "&mut P", "&text", "box &int", "vec &int", "N", "N", "&N", "vec &N"];
const REFS: [&str; 14] = ["N", "N", "N", "&N", "&N", "vec &N", "int", "&int", "vec &int", "vec int", "&vec int", "R", "box &int", "&mut int"];
const PARAMS: [&str; 28] = ["&mut L", "&vec L", "&int", "&int", "&int", "&mut int", "&mut int", "&mut int", "&vec int", "&mut vec int", "&mut vec int", "&bool", "&box int", "&mut box int", "&rc int", "&mut rc int", "&rc cell int",
    "&text", "&mut text", "&mut P", "&P", "&mut vec text", "&mutex P", "&arc mutex int", "&R", "&vec &int", "&Q[int]", "&mut Q[text]"];
const GENERIQUES: [&str; 7] = ["&mut T", "&mut T", "&T", "&mut vec T", "&vec T", "&mut Q[T]", "&Q[T]"];

// Toutes les places atteignables depuis `x: t`. `#` : un indice à choisir.
fn places(x: String, t: &str, d: usize, r: &mut Vec<(String, String)>) {
    if d < 4 {
        if let Some(u) = ["&mut ", "&", "box ", "rc ", "arc ", "cell "].iter().find_map(|p| t.strip_prefix(p)) { places(format!("{x}^"), u, d + 1, r) }
        else if let Some(u) = t.strip_prefix("vec ") { places(format!("{x}[#]"), u, d + 1, r) }
        else if t == "text" { r.push((format!("{x}[#]"), "int".into())) }
        else if let Some(u) = t.strip_prefix("Q[") { places(format!("{x}.x"), &u[..u.len() - 1], d + 1, r); places(format!("{x}.n"), "int", d + 1, r) }
        else { for (c, u) in match t { "P" => &[("a", "int"), ("b", "text"), ("c", "vec int")][..], "R" => &[("r", "&int"), ("k", "int")], "N" => &[("s", "vec &N")], "L" => &[("n", "int"), ("v", "vec L"), ("t", "text")], _ => &[] } { places(format!("{x}.{c}"), u, d + 1, r) } }
    }
    r.push((x, t.into()));
}

impl Gen {
    fn var(&mut self, t: &str) -> Option<String> {
        let v: Vec<_> = self.vars.iter().filter(|v| v.1 == t).map(|v| v.0.clone()).collect();
        if v.is_empty() { None } else { let i = self.r.n(v.len()); Some(v[i].clone()) }
    }
    fn parmi(&mut self, bon: impl Fn(&str) -> bool, d: usize) -> (String, String) { // une place dont le type convient ; « nul » (refusé) s'il n'y en a pas
        let mut v = vec![];
        for (x, t) in &self.vars { places(x.clone(), t, 0, &mut v) }
        v.retain(|p| bon(&p.1));
        if v.is_empty() { return ("nul".into(), "int".into()) }
        let i = self.r.n(v.len()); let (mut x, t) = v.swap_remove(i);
        while let Some(i) = x.find('#') { let k = if d > 3 || self.r.n(2) == 0 { self.r.n(3).to_string() } else { self.e("int", d + 1) }; x.replace_range(i..i + 1, &k) }
        (x, t)
    }
    fn lieu(&mut self, but: &str, d: usize) -> String { self.parmi(|t| t == but, d).0 }
    fn e(&mut self, t: &str, d: usize) -> String {
        if t != "int" && self.r.n(3) == 0 { if let Some(x) = self.var(t) { return x } }
        for r in ["&mut ", "&"] {
            let Some(but) = t.strip_prefix(r) else { continue };
            return if self.r.n(4) == 0 && but != "T" { format!("{r}({})", self.e(but, d + 1)) } else { format!("{r}{}", self.lieu(but, d)) }; // temporaire ou place
        }
        if !matches!(t, "int" | "bool") && self.r.n(3) == 0 { return format!("clone {}", self.lieu(t, d)) }
        if let Some(u) = t.strip_prefix("vec ") {
            return match self.r.n(4) {
                0 => t.into(), 1 if matches!(u, "int" | "bool") || u.starts_with('&') => format!("[{}; {}]", self.e(u, d + 1), self.e("int", d + 1)),
                _ => format!("[{}]", (0..1 + self.r.n(3)).map(|_| self.e(u, d + 1)).collect::<Vec<_>>().join(", ")),
            };
        }
        for k in ["box ", "rc ", "arc ", "cell ", "refcell ", "mutex "] { if let Some(u) = t.strip_prefix(k) { return format!("{k}{}", self.e(u, d + 1)) } }
        if let Some(u) = t.strip_prefix("Q[") { return format!("Q({}, {})", self.e(&u[..u.len() - 1], d + 1), self.e("int", d + 1)) }
        match t {
            "int" => match self.r.n(if d > 1 { 4 } else { 9 }) {
                0 | 1 => (self.r.n(9) as i64 - 2).to_string(), 2 | 3 => self.lieu("int", d),
                4 => format!("{}.len", self.parmi(|t| t.starts_with("vec ") || t == "text", d).0),
                5 => format!("({} {} {})", self.e("int", d + 1), self.r.un(&["%", "/"]), self.r.un(&["2", "3", "4", "8", "-3", "7"])),
                _ => { let (a, o, b) = (self.e("int", d + 1), self.r.un(&["+", "-", "*", "/", "%", "+", "-"]), self.e("int", d + 1)); format!("({a} {o} {b})") }
            },
            "bool" => match self.r.n(if d > 2 { 3 } else { 7 }) {
                3 => format!("(not {})", self.e("bool", d + 1)),
                4 => { let (a, o, b) = (self.e("bool", d + 1), self.r.un(&["and", "or", "==", "!="]), self.e("bool", d + 1)); format!("({a} {o} {b})") }
                5 => { let (a, o) = (self.lieu("text", d), self.r.un(&["==", "!="])); let b = if self.r.n(2) == 0 { self.lieu("text", d) } else { self.r.un(&["\"\"", "\"a\"", "\"ab\""]).into() }; format!("({a} {o} {b})") }
                _ => { let (a, o, b) = (self.e("int", d + 1), self.r.un(&["<", "<=", ">", ">=", "==", "!="]), self.e("int", d + 1)); format!("({a} {o} {b})") }
            },
            "text" => self.r.un(&["\"\"", "\"a\"", "\"été\"", "\"ab\""]).into(),
            "P" => format!("P({}, {}, {})", self.e("int", d + 1), self.e("text", d + 1), self.e("vec int", d + 1)),
            "R" => format!("R({}, {})", self.e("&int", d + 1), self.e("int", d + 1)),
            "N" => format!("N({})", self.e("vec &N", d + 1)),
            "L" if d > 1 => "L(1, vec L, \"a\")".into(),
            "L" => format!("L({}, {}, {})", self.e("int", d + 1), self.e("vec L", d + 1), self.e("text", d + 1)),
            _ => "nul".into(), // T : une fonction générique ne sait pas en fabriquer
        }
    }
    fn bloc(&mut self, d: usize, fin: &str) -> String {
        let n = self.vars.len();
        let s: Vec<_> = (0..1 + self.r.n(3)).map(|_| self.instr(d + 1)).collect();
        self.vars.truncate(n);
        format!("{{ {} {fin} }}", s.join(" "))
    }
    fn appel(&mut self, muet: bool) -> String {
        let v: Vec<Sig> = self.fns.iter().filter(|f| !(muet && f.ecrit)).cloned().collect();
        if v.is_empty() { return "nul()".into() }
        let f = v[self.r.n(v.len())].clone();
        let g = self.r.un(&["int", "text", "vec int", "P", "box int", "bool"]);
        let a: Vec<_> = f.params.iter().map(|t| self.e(&t.replace('T', g), 1)).collect(); format!("{}({})", f.nom, a.join(", "))
    }
    fn morceaux(&mut self) -> String {
        (0..1 + self.r.n(3)).map(|_| match self.r.n(5) { 0 => "\"|\"".into(), 1 => self.e("bool", 1), 2 => self.lieu("text", 1), _ => self.e("int", 1) }).collect::<Vec<_>>().join(", ")
    }
    fn changements(&mut self) -> String {
        (0..1 + self.r.n(3)).map(|_| { let x = self.var("int").or_else(|| self.var("&mut int").map(|x| x + "^")).unwrap_or("nul".into());
            let y = match self.r.n(4) { 0 => self.r.n(9).to_string(), 1 => format!("{x} {} 1", self.r.un(&["+", "-"])), 2 => self.var("int").unwrap_or("nul".into()), _ => self.lieu("int", 0) }; format!("{x} = {y}") }).collect::<Vec<_>>().join(" ")
    }
    fn instr(&mut self, d: usize) -> String {
        self.k += 1;
        let k = self.k;
        let quoi = if self.refs && self.r.n(5) > 0 { [0, 0, 0, 0, 4, 4, 7, 12, 12, 14, 17, 17, 21, 23][self.r.n(if d > 2 { 12 } else { 14 })] } else { self.r.n(if d > 2 { 18 } else { 31 }) };
        match quoi {
            0..=3 => { let t = if self.refs { self.r.un(&REFS) } else { self.r.un(&LOCAUX) }; let e = self.e(t, 0); self.vars.push((format!("x{k}"), t.into())); format!("val x{k} = {e}") }
            4 => { let t = if self.vars.is_empty() { "int".into() } else { let i = self.r.n(self.vars.len()); self.vars[i].1.clone() }; match self.var(&t) { Some(x) => format!("{x} = {}", self.e(&t, 0)), None => String::new() } }
            5 | 6 => { let p = self.lieu("int", 0); format!("{p} = {}", self.e("int", 0)) }
            7 => { let (p, t) = self.parmi(|t| !matches!(t, "int" | "bool" | "T"), 0); format!("{p} = {}", self.e(&t, 0)) }
            8 | 9 => format!("if {} {{ val z = [0; -1] }}", self.e("bool", 0)),
            10 | 11 => self.appel(false),
            12 | 13 => format!("write {}", self.morceaux()),
            14 | 15 => { let (p, t) = self.parmi(|t| t.starts_with("vec "), 0); format!("push {p}, {}", self.e(t.strip_prefix("vec ").unwrap_or("int"), 0)) }
            16 => format!("append {}, {}", self.lieu("text", 0), self.morceaux()),
            17 => { let (p, t) = self.parmi(|_| true, 0); format!("swap {p}, {}", self.lieu(&t, 0)) }
            18 if self.r.n(2) == 0 => { // rien que des variables à changer : le code machine s'y passe de saut
                let (a, o, b) = (self.e("int", 1), self.r.un(&["<", "<=", ">", ">=", "==", "!="]), self.e("int", 1));
                let c = self.changements(); let sinon = if self.r.n(2) == 0 { format!("else {{ {} }}", self.changements()) } else { String::new() }; format!("if {a} {o} {b} {{ {c} }} {sinon}")
            }
            18 | 19 => { let c = self.e("bool", 0); format!("if {c} {}", self.bloc(d, "")) }
            20 => { let c = self.e("bool", 0); let a = self.bloc(d, ""); format!("if {c} {a} else {}", self.bloc(d, "")) }
            21 => self.bloc(d, ""),
            22 if self.dans_fonction => { let c = self.e("bool", 0); format!("if {c} {}", self.bloc(d, "ret")) }
            23 => { let (p, t) = self.parmi(|t| t.starts_with("vec "), 0);
                    let n = self.vars.len(); self.vars.push((format!("x{k}"), t.strip_prefix("vec ").unwrap_or("int").into()));
                    let b = self.bloc(d, ""); self.vars.truncate(n); format!("if {p}.len > 0 {{ val x{k} = pop {p} {b} }}") }
            24..=26 => { let (p, t) = self.parmi(|t| t.starts_with("refcell ") || t.starts_with("mutex "), 0);
                    let n = self.vars.len(); self.vars.push((format!("x{k}"), format!("&mut {}", t.split_once(' ').map_or("int", |x| x.1))));
                    let b = self.bloc(d, ""); self.vars.truncate(n); format!("lock x{k} = {p} {b}") }
            27 | 28 => format!("par {{ {} {} }}", self.appel(true), self.appel(true)), // sans `write` : l'ordre des threads est libre
            _ => { let n = self.r.n(4);
                   let inv = match self.r.n(4) { 0 => format!("keep {}", self.e("bool", 1)), 1 => format!("keep 0 <= I keep {}", self.tout("I")), _ => "keep 0 <= I".into() };
                   let mesure = if self.r.n(3) == 0 { format!("down {}", self.r.un(&["9 - I", "3 - I", "I"])) } else { String::new() };
                   format!("val I = 0 {inv} {mesure} while I < {n} {}", self.bloc(d, "I = I + 1")).replace('I', &format!("i{k}")) }
        }
    }
    fn tout(&mut self, fin: &str) -> String {
        let p = self.lieu("vec int", 9); let n = if self.r.n(2) == 0 { fin.to_string() } else { format!("{p}.len") };
        format!("(all k in 0..{n}: {p}[k] {} {})", self.r.un(&["==", "<=", ">=", "!="]), self.r.un(&["0", "1", "k", "3"]))
    }
    fn contrat(&mut self, s: &Sig, post: bool) -> String {
        if self.r.n(5) == 0 { let t = self.tout("2"); return format!("{} {t}", if post { "ensure" } else { "require" }) }
        let mut a = vec!["0".to_string(), "1".into(), "3".into()];
        for (i, t) in s.params.iter().enumerate() {
            let mut v = vec![];
            if !t.contains("cell") && !t.contains("mutex") { places(format!("p{i}"), t, 0, &mut v) }
            for (y, u) in v {
                let y = y.replace('#', "0") + if u == "int" { "" } else if u == "text" || u.starts_with("vec ") { ".len" } else { continue };
                if post { a.push(format!("old {y}")) }
                if post && t.starts_with("&mut") { a.push(y.clone()) }
                a.push(y);
            }
        }
        let t = |g: &mut Self| { let i = g.r.n(a.len()); let x = a[i].clone(); if g.r.n(3) == 0 { let j = g.r.n(a.len()); format!("{x} {} {}", g.r.un(&["+", "-", "*"]), a[j]) } else { x } };
        let (x, y) = (t(self), t(self));
        format!("{} {x} {} {y}", if post { "ensure" } else { "require" }, self.r.un(&["<", "<=", ">", ">=", "==", "!="]))
    }
}

#[test]
fn hasard() {
    let env = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let (tours, graine, trace) = (env("TOURS", 200), env("GRAINE", 1), std::env::var("TRACE").ok()); // TRACE : fichier où écrire chaque essai, si le code machine plante
    let essaie = |s: &str| {
        if let Some(f) = &trace { std::fs::write(f, s).unwrap() }
        std::panic::catch_unwind(|| lancer(s, &[Mode::Temoin, Mode::Machine], false).is_ok()).unwrap_or_else(|_| panic!("vérificateur en défaut sur :\n{s}"))
    };
    let (mut gardees, mut essais, mut lent) = (0, 0, std::time::Duration::ZERO);
    const MOTS: [&str; 14] = ["[0; -1]", "ensure", "all k", "down p0", "down", "push", "pop", "append", "swap", "lock", "par", "write", "[T]", "f0("]; // chacun doit apparaître dans des programmes acceptés
    let mut vus = [0; MOTS.len()];
    for tour in 0..tours {
        let mut g = Gen { r: Alea((graine * 1_000_003 + tour).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1), vars: vec![], fns: vec![], k: 0, dans_fonction: true, refs: tour % 3 == 2 };
        let mut prog = TYPES.to_string();
        for i in 0..3 {
            for _ in 0..25 {
                let (rond, gene) = (g.r.n(4) == 0, g.r.n(4) == 0); // récursive ? générique ?
                let combien = if g.r.n(4) == 0 { 4 + g.r.n(3) } else { 1 + g.r.n(3) }; // au-delà de quatre, les paramètres passent par la pile
                let mut params: Vec<String> = (0..combien).map(|_| if gene { g.r.un(&GENERIQUES) } else { g.r.un(&PARAMS) }.to_string()).collect();
                if rond { params[0] = "&int".into() }
                let gene = params.iter().any(|p| p.contains('T'));
                let mut s = Sig { nom: format!("f{i}"), params, ecrit: false };
                g.vars = s.params.iter().enumerate().map(|(i, t)| (format!("p{i}"), t.clone())).collect();
                let ps: Vec<_> = s.params.iter().enumerate().map(|(i, t)| format!("p{i}: {t}")).collect();
                let (mut clauses, tete) = (String::new(), format!("func {}{}({})", s.nom, if gene { "[T]" } else { "" }, ps.join(", ")));
                if rond { clauses += "down p0^ require 0 <= p0^ and p0^ <= 4\n" }
                for _ in 0..g.r.n(2) { clauses += &format!("{}\n", g.contrat(&s, false)) }
                for _ in 0..g.r.n(3) { clauses += &format!("{}\n", g.contrat(&s, true)) }
                let mut c: Vec<_> = (0..1 + g.r.n(4)).map(|_| g.instr(1)).collect();
                if rond { // l'appel à soi-même, avec les mêmes arguments ou d'autres ; souvent en dernier, parfois après une sortie rapide
                    let memes = g.r.n(3) == 0;
                    let a: Vec<_> = (0..s.params.len()).map(|i| if i == 0 { "&(p0^ - 1)".into() } else if memes || g.r.n(3) == 0 { let j = g.r.n(s.params.len()); let j = if s.params[j] == s.params[i] { j } else { i }; format!("p{j}") } else { g.e(&s.params[i], 1) }).collect();
                    let j = if g.r.n(2) == 0 { c.len() } else { g.r.n(c.len() + 1) };
                    if g.r.n(3) == 0 { c.insert(j, format!("f{i}({})", a.join(", "))); let q = if g.r.n(3) == 0 { g.instr(3) } else { String::new() }; c.insert(0, format!("if p0^ == 0 {{ {q} ret }}")) }
                    else { c.insert(j, format!("if p0^ > 0 {{ f{i}({}) }}", a.join(", "))) }
                }
                let c = c.join("\n  ");
                s.ecrit = c.contains("write") || g.fns.iter().any(|f| f.ecrit && c.contains(&format!("{}(", f.nom)));
                let essai = format!("{prog}{clauses}{}{tete} {{ {c} }}\n", if s.ecrit { "write " } else { "" });
                if essaie(&format!("{essai}func main() {{ }}")) { prog = essai; g.fns.push(s); break }
            }
        }
        (g.vars, g.dans_fonction) = (vec![], false);
        let mut c = String::new();
        for _ in 0..60 {
            let n = g.vars.len();
            let i = g.instr(0);
            essais += 1;
            let t = std::time::Instant::now();
            let bon = !i.is_empty() && essaie(&format!("{prog}func main() {{\n{c}  {i}\n}}"));
            lent = lent.max(t.elapsed());
            if bon { c += &format!("  {i}\n"); gardees += 1 } else { g.vars.truncate(n) }
        }
        let tout = format!("{}{c}", &prog[TYPES.len()..]);
        for (v, m) in vus.iter_mut().zip(MOTS) { *v += tout.matches(m).count() }
    }
    eprintln!("hasard : {tours} programmes, {gardees}/{essais} instructions acceptées, pire essai {lent:?} ; {}", MOTS.iter().zip(vus).map(|(m, v)| format!("{m} {v}")).collect::<Vec<_>>().join(", "));
    assert!(tours < 200 || (gardees * 20 > essais && vus.iter().all(|&v| v > 0)), "à vide : presque rien n'est accepté");
}

// Toutes les suites d'instructions jusqu'à une certaine longueur, prises dans une petite liste : là où le hasard passerait à
// côté d'un enchaînement précis. Une suite refusée le reste quoi qu'on ajoute : inutile de la prolonger.
fn toutes(prelude: &str, instrs: &[&str], n: usize) -> (usize, usize) { toutes_dans(&format!("type N {{ s: vec &N }} func main() {{ {prelude}"), instrs, n) }
fn toutes_dans(debut: &str, instrs: &[&str], n: usize) -> (usize, usize) {
    fn suite(src: &mut String, instrs: &[&str], n: usize, c: &mut (usize, usize)) {
        for i in instrs {
            let l = src.len();
            src.push_str(i); src.push_str(" }");
            c.0 += 1;
            let r = std::panic::catch_unwind(|| lancer(src, &[Mode::Temoin, Mode::Machine], false).is_ok()).unwrap_or_else(|_| panic!("vérificateur en défaut sur :\n{src}"));
            src.truncate(src.len() - 1);
            if r { c.1 += 1; if n > 1 { suite(src, instrs, n - 1, c) } }
            src.truncate(l);
        }
    }
    std::thread::scope(|s| {
        let v: Vec<_> = instrs.iter().map(|&i| s.spawn(move || {
            let (mut src, mut c) = (format!("{debut} {i} "), (0, 0));
            if lancer(&format!("{src}}}"), &[Mode::Temoin, Mode::Machine], false).is_ok() { suite(&mut src, instrs, n - 1, &mut c) }
            c
        })).collect();
        v.into_iter().fold((0, 0), |a, t| { let b = t.join().unwrap(); (a.0 + b.0, a.1 + b.1) })
    })
}
fn longueur(d: usize) -> usize { std::env::var("LONGUEUR").ok().and_then(|s| s.parse().ok()).unwrap_or(d) }

#[test]
fn toutes_les_suites_de_references() {
    let c = toutes("val a = N(vec &N) val b = N([&a]) val o = N(vec &N) val x = &o", &["swap a, b", "swap a.s, b.s", "a = b", "b = a", "push a.s, b.s[0]", "push b.s, &a", "push a.s, x", "x = a.s[0]", "x = &a", "val z = a", "val z = b",
        "b = N(vec &N)", "a = N([x])", "{ val i = N([x]) x = &i }", "{ val i = N([x]) x = i.s[0] }", "write x^.s.len", "write a.s.len"], longueur(4));
    eprintln!("références : {} suites essayées, {} acceptées", c.0, c.1);
    assert!(c.1 > 500, "à vide : {c:?}");
}

#[test]
fn toutes_les_suites_d_emprunts() {
    let c = toutes("val n = 1 val o = 2 val v = [&n] val r = &n", &["val m = &mut n", "val m = &mut o", "m^ = m^ + 1", "n = 5", "swap n, o", "r = v[0]", "r = &o", "push v, r", "v = [&o]", "val w = v", "val r = pop v",
        "if r^ != n { val z = [0; -1] }", "if r^ != o { val z = [0; -1] }", "write r^, n, o", "write v.len"], longueur(4));
    eprintln!("emprunts : {} suites essayées, {} acceptées", c.0, c.1);
    assert!(c.1 > 500, "à vide : {c:?}");
}

#[test]
fn toutes_les_suites_de_partages() {
    let c = toutes("val p = rc refcell [1] val q = clone p val c = rc cell 1 val d = clone c", &["p = clone q", "q = p", "val s = clone p", "val s = p", "lock l = p { push l, 2 }", "lock l = q { if l.len > 0 { val e = pop l write e } }",
        "lock l = q { lock k = p { push k, 3 } }", "lock l = q { p = rc refcell [4] }", "lock l = p { l^ = [7, 8] }", "c^^ = d^^ + 1", "swap c, d", "write c^^, d^^", "lock l = q { write l.len }"], longueur(4));
    eprintln!("partages : {} suites essayées, {} acceptées", c.0, c.1);
    assert!(c.1 > 500, "à vide : {c:?}");
}

#[test]
fn toutes_les_suites_de_parametres() { // le code machine garde en registre ce que montrent `v`, `r` et `n` : chaque suite pourrait le périmer
    let c = toutes_dans("require v.len > 0 ensure v.len > 0 func agit(v: &mut vec int, r: &mut int) { push v, r^ r^ = v[0] % 9 if v[0] > 5 { v^ = [r^, 2] } }
        func main() { val v = [3] val r = 4 f(&mut v, &mut r, &2) write \" \", v.len, r }
        require v.len > 0 and 0 <= n^ and n^ <= 2 ensure v.len > 0 down n^ write func f(v: &mut vec int, r: &mut int, n: &int) { val w = [7] write r^, v[0], v.len, n^",
        &["r^ = r^ % 9 + 1", "push v, r^", "v[0] = r^ % 5", "r^ = v[0] % 7 - r^ % 3", "swap r^, v[0]", "v^ = [4, 5]", "swap v^, w", "{ val x = pop v push v, x % 7 }", "agit(v, r)", "agit(&mut v^, &mut r^)", "agit(&mut w, r)",
          "{ val m = &mut v^ push m, 3 m[0] = 8 }", "{ val m = &mut r^ m^ = 6 }", "{ val m = v push m, 1 }", "write r^, r^, v[0], v[0], v.len, w.len, n^", "if n^ > 0 { f(v, r, &(n^ - 1)) }", "if n^ > 0 { f(&mut w, r, &(n^ - 1)) ret }", "if n^ > 0 { f(v, &mut v[0], &(n^ - 1)) ret }", "if v[0] == 4 { ret }"], longueur(4));
    eprintln!("paramètres : {} suites essayées, {} acceptées", c.0, c.1);
    assert!(c.1 > 500, "à vide : {c:?}");
}

#[test]
fn toutes_les_suites_d_appels() { // les arguments passent par des registres, et les `&mut int` en ressortent : chaque suite mêle ces allers et retours
    let c = toutes_dans("func un(r: &mut int, n: &int) { r^ = r^ % 9 * 2 + n^ % 5 } require v.len > 0 ensure v.len > 0 func deux(a: &mut int, v: &mut vec int, b: &mut int) { a^ = v[0] % 7 if b^ > 6 { ret } push v, a^ b^ = a^ + v.len % 9 }
        write func vu(p: &int, q: &&int) { write p^, q^^, \" \" } func change(r: &mut int) { val m = &mut r^ m^ = m^ % 5 + 3 }
        func main() { val v = [3] val r = 4 val s = 5 f(&2, &mut r, &mut v, &mut s) write \" \", v.len, r, s }
        require v.len > 0 and 0 <= n^ and n^ <= 2 ensure v.len > 0 down n^ write func f(n: &int, r: &mut int, v: &mut vec int, s: &mut int) { val a = 6 write r^, s^, \" \"",
        &["un(r, s)", "un(&mut s^, r)", "un(&mut a, n)", "un(&mut v[0], &(a % 9 - r^ % 9))", "deux(r, v, s)", "deux(s, v, &mut a)", "change(r)", "change(&mut a)", "vu(r, &&s^)", "vu(&a, &&(r^ % 9 + 1))", "swap r^, a", "r^ = a % 9 + n^", "if s^ > 5 { s^ = r^ }",
          "if n^ > 0 { f(&(n^ - 1), s, v, r) }", "if n^ > 0 { f(&(n^ - 1), &mut a, v, s) ret }", "if n^ > 0 { f(&(n^ - 1), r, &mut [a, s^], &mut v[0]) }", "if r^ == 4 { ret }", "write a, r^, s^, v[0], v.len, n^"], longueur(4));
    eprintln!("appels : {} suites essayées, {} acceptées", c.0, c.1);
    assert!(c.1 > 500, "à vide : {c:?}");
}

// ── Le prouveur seul, contre la force brute ──
// Des énoncés au hasard sur trois entiers et un tableau, avec `all`, cases modifiées et `or`. Quand le prouveur dit « prouvé »,
// aucune valeur d'un petit domaine ne doit rendre les faits vrais et le but faux.
use crate::preuves::{self, F, Lin, Termes};
#[derive(Clone, Debug)]
enum Te { K(i64), X(usize, i64), V(Box<Te>), W(Box<Te>) } // constante, variable + constante, v[…], w[…] où w est v avec w[x] = y ; X(3..) : liée par `all`
#[derive(Clone, Debug)]
enum En { Le(Te, Te), Eq(Te, Te), Non(Box<En>), Et(Vec<En>), Ou(Vec<En>), Tous(usize, Te, Te, Box<En>) }
type Monde = ([i64; 5], [i64; 5]); // variables (3 libres, 2 liées), cases 0 à 4 ; ailleurs, 0
const HORS: i64 = 0;
fn vt(t: &Te, m: &Monde) -> i64 {
    let case = |i: i64| if (0..5).contains(&i) { m.1[i as usize] } else { HORS };
    match t { Te::K(k) => *k, Te::X(x, k) => m.0[*x] + k, Te::V(i) => case(vt(i, m)), Te::W(i) => { let i = vt(i, m); if i == m.0[0] { m.0[1] } else { case(i) } } }
}
fn ve(e: &En, m: &mut Monde) -> bool {
    match e {
        En::Le(a, b) => vt(a, m) <= vt(b, m), En::Eq(a, b) => vt(a, m) == vt(b, m), En::Non(e) => !ve(e, m),
        En::Et(v) => v.iter().all(|e| ve(e, m)), En::Ou(v) => v.iter().any(|e| ve(e, m)),
        En::Tous(x, a, b, e) => { let (a, b, avant) = (vt(a, m), vt(b, m), m.0[*x]); let r = (a..b).all(|k| { m.0[*x] = k; ve(e, m) }); m.0[*x] = avant; r }
    }
}
fn ft(t: &Te, x: &[Lin], ids: &[Lin; 2], p: &mut Termes) -> Lin {
    match t {
        Te::K(k) => preuves::cst(*k as i128), Te::X(i, k) => preuves::comb(&x[*i], 1, &preuves::cst(*k as i128), 1).unwrap(),
        Te::V(i) | Te::W(i) => { let i = ft(i, x, ids, p); p.lit(&ids[matches!(t, Te::W(_)) as usize], 0, &i, -preuves::INF, preuves::INF) }
    }
}
fn fe(e: &En, x: &mut Vec<Lin>, ids: &[Lin; 2], p: &mut Termes) -> F {
    match e {
        En::Le(a, b) => preuves::le(&ft(a, x, ids, p), &ft(b, x, ids, p)), En::Eq(a, b) => preuves::eq(&ft(a, x, ids, p), &ft(b, x, ids, p)), En::Non(e) => preuves::non(&fe(e, x, ids, p)),
        En::Et(v) => F::Et(v.iter().map(|e| fe(e, x, ids, p)).collect()), En::Ou(v) => F::Ou(v.iter().map(|e| fe(e, x, ids, p)).collect()),
        En::Tous(i, a, b, e) => { // comme `all` dans verif.rs
            let (a, b, k) = (ft(a, x, ids, p), ft(b, x, ids, p), p.libre(-preuves::INF, preuves::INF));
            x[*i] = k.clone(); let e = fe(e, x, ids, p);
            F::Tous(k[0].0, Box::new(F::Ou(vec![preuves::lt(&k, &a), preuves::le(&b, &k), e])))
        }
    }
}
struct Enonces(u64);
impl Enonces {
    fn d(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 20) % n }
    fn i(&mut self, lies: usize) -> Te { // un indice : surtout une variable liée, à un près
        if lies > 0 && self.d(4) > 0 { Te::X(3 + self.d(lies as u64) as usize, self.d(3) as i64 - 1) } else if self.d(4) == 0 { Te::K(self.d(5) as i64) } else { Te::X(self.d(3) as usize, self.d(3) as i64 - 1) }
    }
    fn t(&mut self, lies: usize) -> Te { match self.d(6) { 0..=2 => { let i = self.i(lies).into(); Te::V(i) } 3 => { let i = self.i(lies).into(); Te::W(i) } _ => self.i(lies) } }
    fn e(&mut self, fond: u32, lies: usize) -> En {
        match self.d(if fond == 0 { 5 } else { 12 }) {
            0..=2 => En::Le(self.t(lies), self.t(lies)), 3 => En::Eq(self.t(lies), self.t(lies)), 4 => En::Non(En::Eq(self.t(lies), self.t(lies)).into()),
            5 => En::Et(vec![self.e(fond - 1, lies), self.e(fond - 1, lies)]), 6 | 7 => En::Ou((0..2 + self.d(2)).map(|_| self.e(fond - 1, lies)).collect()), 8 => En::Non(self.e(fond - 1, lies).into()),
            _ if lies < 2 => { let (a, b) = (if self.d(2) == 0 { Te::K(self.d(2) as i64) } else { self.i(lies) }, if self.d(2) == 0 { Te::K(3 + self.d(3) as i64) } else { self.i(lies) }); En::Tous(3 + lies, a, b, self.e(fond - 1, lies + 1).into()) }
            _ => En::Le(self.t(lies), self.t(lies)),
        }
    }
}
#[test]
fn prouveur_contre_force_brute() {
    let essais: usize = std::env::var("ENONCES").ok().and_then(|n| n.parse().ok()).unwrap_or(6000);
    let fils = 8;
    let compte: Vec<(usize, usize)> = std::thread::scope(|s| (0..fils).map(|f| s.spawn(move || {
        let (mut g, mut prouves, mut avec_all) = (Enonces(0x9E37_79B9_7F4A_7C15 ^ (f as u64 + 1) << 32), 0, 0);
        for _ in 0..essais {
            let faits: Vec<En> = (0..1 + g.d(5)).map(|_| g.e(2, 0)).collect();
            let but = if g.d(4) == 0 { En::Ou(vec![]) } else { g.e(2, 0) };
            let mut p = Termes::neufs();
            let mut x: Vec<Lin> = (0..5).map(|_| p.libre(-preuves::INF, preuves::INF)).collect();
            let v = p.libre(-preuves::INF, preuves::INF); let w = p.range(&v, &x[0], vec![x[1].clone()]);
            let (hf, hb) = (faits.iter().map(|e| fe(e, &mut x, &[v.clone(), w.clone()], &mut p)).collect::<Vec<_>>(), fe(&but, &mut x, &[v.clone(), w.clone()], &mut p));
            if !p.prouve(&hf, &hb) { continue }
            prouves += 1; avec_all += format!("{faits:?}").contains("Tous") as usize;
            for a in 0..216i64 { for c in 0..243i64 { // variables de -1 à 4, cases de 0 à 2
                let mut m: Monde = ([a % 6 - 1, a / 6 % 6 - 1, a / 36 - 1, 0, 0], std::array::from_fn(|i| c / 3i64.pow(i as u32) % 3));
                assert!(!faits.iter().all(|e| ve(e, &mut m)) || ve(&but, &mut m), "PREUVE FAUSSE\nfaits {faits:#?}\nbut {but:#?}\ncontre-exemple {m:?}");
            } }
        }
        (prouves, avec_all)
    })).collect::<Vec<_>>().into_iter().map(|f| f.join().unwrap()).collect());
    let (n, a) = compte.iter().fold((0, 0), |s, c| (s.0 + c.0, s.1 + c.1));
    println!("{} énoncés, {n} prouvés, dont {a} avec `all`", essais * fils);
    assert!(n * 20 > essais * fils && a * 100 > essais * fils, "trop peu d'énoncés prouvés pour que ce test dise quelque chose : {n}, {a}");
}
