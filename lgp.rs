// LAST GALERIAN PROGRAM (LGP), en l'honneur du jeu Galerians sur PlayStation. Fichiers « .last ».
// Un langage dont chaque programme est prouvé avant de tourner, avec la mémoire de Rust, compilé en code machine.
//
//   prog  = { "type" nom [ gen ] "{" [ nom ":" type { "," nom ":" type } ] "}"
//           | "func" nom [ gen ] "(" [ param { "," param } ] ")" { "require" expr | "ensure" expr | "down" expr } bloc }
//   gen   = "[" nom { "," nom } "]"
//   param = nom ":" "&" [ "mut" ] type                  (toujours par référence, rien n'est renvoyé)
//   type  = "int" | "bool" | "text" | nom [ "[" type { "," type } "]" ]
//         | ( "vec" | "box" | "rc" | "arc" | "cell" | "refcell" | "mutex" | "&" ) type
//   bloc  = "{" { instr } [ "ret" ] "}"
//   instr = "val" nom "=" valeur | place "=" valeur | "swap" place "," place | "push" place "," valeur | bloc
//         | "write" expr { "," expr } | "append" place "," expr { "," expr } | appel | "par" "{" { appel } "}"
//         | "if" expr bloc [ "else" ( if | bloc ) ] | "while" expr { "keep" expr | "down" expr } bloc
//         | "lock" nom "=" place bloc
//   appel = nom "(" [ valeur { "," valeur } ] ")"        valeur = expr | "pop" place
//   expr  = unaire { op expr }                                    (op par priorité, « Pratt »)
//   unaire= nombre | texte | "true" | "false" | "maxint" | "minint" | "(" expr ")" | "-" unaire | "not" expr
//         | "[" valeur { "," valeur } "]" | "[" expr ";" expr "]" | "vec" type | nom "(" [ valeur { "," valeur } ] ")"
//         | ( "box" | "rc" | "arc" | "cell" | "refcell" | "mutex" ) unaire | "&" [ "mut" ] unaire | "clone" place | place [ "." "len" ]
//         | "old" place [ "." "len" ] | "all" nom "in" expr ".." expr ":" expr        (dans les contrats seulement)
//   place = nom { "^" | "[" expr "]" | "." nom }
//
// Le premier mot suffit toujours à choisir la règle : LL(1), aucun retour arrière, aucun « ; ».
// Ordre de travail, arrêt au premier échec : 1. les contrats de tout le fichier, sans lire un seul corps ; 2. la lecture
// des corps ; 3. les preuves ; 4. le code machine ; 5. l'exécution. Les étapes 1, 2 et 3 se partagent tous les cœurs :
// connaître les contrats des autres suffit à traiter chaque fonction seule.
use std::{sync::{Mutex, atomic::{AtomicUsize, Ordering::Relaxed}}, time::{Duration, Instant}};

mod lecture;
mod machine;
mod preuves;
mod temoin;
mod verif;
use lecture::{Pos, Prog, Res};

// Traite chaque fonction, à plusieurs s'il y en a beaucoup. L'erreur rendue est toujours la première du source : les
// numéros partent dans l'ordre, donc tout ce qui précède un échec est déjà pris et sera fini.
const PILE: usize = 1 << 30; // réservée, pas occupée : les fonctions récursives du compilateur en ont besoin
const LOT: usize = 16;
fn chacune<X: Send>(n: usize, f: impl Fn(usize) -> Res<X> + Sync) -> Res<Vec<X>> {
    let (suivante, fini, echec) = (AtomicUsize::new(0), Mutex::new(vec![]), Mutex::new((usize::MAX, None)));
    let travail = || {
        let mut faits = vec![];
        'lots: while let a = suivante.fetch_add(LOT, Relaxed) && a < n {
            for k in a..n.min(a + LOT) {
                match f(k) {
                    Ok(x) => faits.push((k, x)),
                    Err(e) => { suivante.fetch_max(n, Relaxed); let mut m = echec.lock().unwrap(); if k < m.0 { *m = (k, Some(e)) } break 'lots } // plus personne n'en commence d'autres
                }
            }
        }
        fini.lock().unwrap().extend(faits);
    };
    let equipe = std::thread::available_parallelism().map_or(1, |n| n.get()).min(n / 64 + 1);
    std::thread::scope(|s| {
        for _ in 1..equipe { let _ = std::thread::Builder::new().stack_size(PILE).spawn_scoped(s, travail); }
        travail()
    });
    if let Some(e) = echec.into_inner().unwrap().1 { return Err(e) }
    let mut v = fini.into_inner().unwrap();
    v.sort_unstable_by_key(|x| x.0);
    Ok(v.into_iter().map(|x| x.1).collect())
}

#[derive(Clone, Copy, PartialEq)]
enum Mode { Verifier, Machine, Temoin }
#[derive(Default)]
struct Bilan { contrats: Duration, analyse: Duration, preuves: Duration, code: Duration, allocs: u64, frees: u64, sortie: Vec<u8> }

fn lancer(src: &str, modes: &[Mode], direct: bool) -> Result<Bilan, String> { // direct : écrire au fur et à mesure
    std::thread::scope(|s| std::thread::Builder::new().stack_size(PILE).spawn_scoped(s, || compile(src, modes, direct)).unwrap().join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
}
fn compile(src: &str, modes: &[Mode], direct: bool) -> Result<Bilan, String> {
    let mut entier = String::with_capacity(src.len() + lecture::MARGE);
    entier.push_str(src); entier.extend(std::iter::repeat_n('\0', lecture::MARGE));
    let montre = |(p, m): (Pos, String)| {
        let o = (p as usize / 2).min(src.len());
        let debut = src[..o].rfind('\n').map_or(0, |i| i + 1);
        let ligne = src[debut..].split(['\n', '\0']).next().unwrap();
        let col = src[debut..o].chars().count();
        format!("ligne {}, colonne {} : {m}\n  | {ligne}\n  | {}^", src[..o].matches('\n').count() + 1, col + 1, " ".repeat(col))
    };
    let (mut b, t) = (Bilan::default(), Instant::now());
    let mut g: Prog = lecture::sommaire(&entier).map_err(montre)?;
    lecture::types(&mut g).map_err(montre)?;
    let c = chacune(g.sigs.len(), |k| { let c = lecture::contrat(&g, k)?; verif::Verif::contrat(&g, &c.1)?; Ok(c) }).map_err(montre)?;
    for (k, (generiques, a)) in c.into_iter().enumerate() { g.sigs[k].params = a.tv[..a.params].to_vec(); g.sigs[k].generiques = generiques; g.contrats.push(a) }
    let principal = g.index.get("main").map(|&k| k as usize);
    if modes != [Mode::Verifier] {
        let Some(k) = principal else { return Err("il manque `func main()`".into()) };
        if g.contrats[k].params > 0 || !g.sigs[k].generiques.is_empty() || g.contrats[k].req.0 != g.contrats[k].req.1 { return Err("`main` ne prend rien et n'exige rien".into()) }
    }
    b.contrats = t.elapsed();
    g.corps = chacune(g.sigs.len(), |k| lecture::corps(&g, k)).map_err(montre)?;
    lecture::graphe(&mut g);
    b.analyse = t.elapsed() - b.contrats;
    chacune(g.sigs.len(), |k| verif::Verif::fonction(&g, k)).map_err(montre)?;
    b.preuves = t.elapsed() - b.contrats - b.analyse;
    for &m in modes {
        let Some(k) = principal else { break };
        if m == Mode::Temoin {
            let mut v = temoin::Temoin::neuf(&g);
            v.demarre(k).map_err(montre)?;
            assert_eq!(v.allocs, v.frees, "BUG : fuite mémoire");
            (b.allocs, b.frees, b.sortie) = (v.allocs, v.frees, v.sortie);
        } else if m == Mode::Machine {
            let t = Instant::now();
            let code = machine::Code::neuf(&g, k).map_err(montre)?;
            b.code = t.elapsed();
            let r = code.execute(direct).map_err(montre)?;
            assert_eq!(r.allocs, r.frees, "BUG : fuite mémoire");
            assert!(modes.len() < 2 || r.sortie == b.sortie, "BUG : le code machine écrit\n{}\net le témoin\n{}", String::from_utf8_lossy(&r.sortie), String::from_utf8_lossy(&b.sortie));
            (b.allocs, b.frees, b.sortie) = (r.allocs, r.frees, r.sortie);
        }
    }
    Ok(b)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(chemin) = args.iter().find(|a| !a.starts_with("--")) else { eprintln!("usage : lgp fichier.last [--verifier | --temoin]"); std::process::exit(2) };
    let mode = if args.iter().any(|a| a == "--verifier") { Mode::Verifier } else if args.iter().any(|a| a == "--temoin") { Mode::Temoin } else { Mode::Machine };
    let src = std::fs::read_to_string(chemin).unwrap_or_else(|e| { eprintln!("{chemin} : {e}"); std::process::exit(2) });
    match lancer(&src, &[mode], true) {
        Ok(b) => {
            if mode == Mode::Temoin { let _ = std::io::Write::write_all(&mut std::io::stdout(), &b.sortie); }
            if b.sortie.last().is_some_and(|c| *c != b'\n') { eprintln!() } // nos messages commencent sur une ligne neuve
            eprintln!("[contrats {:?} | analyse {:?} | preuves {:?} | code {:?} | {} allocations, {} libérations]", b.contrats, b.analyse, b.preuves, b.code, b.allocs, b.frees);
        }
        Err(m) => { eprintln!("{m}"); std::process::exit(1) }
    }
}

#[cfg(test)]
mod hasard;
#[cfg(test)]
mod limites;
#[cfg(test)]
mod tests;
