// JÉNOVA, en l'honneur de Jénova, du jeu Final Fantasy VII. Fichiers « .jnv ».
// Un langage dont chaque programme est prouvé avant de tourner, avec la mémoire de Rust, compilé en code machine.
//
//   prog  = { "using" nom { "." nom } }               (`using a.b` : les fonctions et les types de a/b.jnv)
//           { "type" nom [ gen ] "{" [ nom ":" type { "," nom ":" type } ] "}"
//           | { "require" expr | "ensure" expr | "down" expr | "write" } "func" nom [ gen ] "(" [ param { "," param } ] ")" bloc }
//   gen   = "[" nom { "," nom } "]"
//   param = nom ":" "&" [ "mut" ] type                  (toujours par référence, rien n'est renvoyé)
//   type  = "int" | "bool" | "text" | nom [ "[" type { "," type } "]" ]
//         | ( "vec" | "box" | "rc" | "arc" | "cell" | "refcell" | "mutex" | "&" ) type
//   bloc  = "{" { instr } [ "ret" ] "}"
//   instr = "val" nom "=" valeur | place "=" valeur | "swap" place "," place | "push" place "," valeur | bloc
//         | "write" expr { "," expr } | "append" place "," expr { "," expr } | appel | "par" "{" { appel } "}"
//         | "if" expr bloc [ "else" ( if | bloc ) ] | { "keep" expr | "down" expr } "while" expr bloc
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
// Un `using` se cherche à côté du fichier qui le contient, puis à côté de `jenova`. Une bibliothèque est prouvée comme le reste ;
// ses noms ne gênent pas ceux du programme, et ce qu'elle utilise elle-même reste invisible.
// Ordre de travail, arrêt au premier échec : 1. les contrats de tous les fichiers, sans lire un seul corps ; 2. la lecture
// des corps ; 3. les preuves ; 4. le code machine ; 5. l'exécution. Les étapes 1, 2 et 3 se partagent tous les cœurs :
// connaître les contrats des autres suffit à traiter chaque fonction seule.
// `jenova --impact nom…` ne fait rien de tout cela : il dit quels fichiers ouvrir pour changer une fonction ou un type.
use std::{cell::Cell, path::{Path, PathBuf}, sync::{Mutex, atomic::{AtomicUsize, Ordering::Relaxed}}, time::{Duration, Instant}};

mod impact;
mod lecture;
mod machine;
mod preuves;
mod temoin;
mod verif;
use lecture::{Fichier, Pos, Prog, Res};

// Traite chaque fonction, à plusieurs s'il y en a beaucoup ou si cela dure. L'erreur rendue est toujours la première du
// source : les numéros partent dans l'ordre, donc tout ce qui précède un échec est déjà pris et sera fini.
const PILE: usize = 1 << 30; // réservée, pas occupée : les fonctions récursives du compilateur en ont besoin
const LONG: Duration = Duration::from_millis(1); // au-delà, appeler de l'aide coûte moins cher que continuer seul
fn chacune<X: Send>(n: usize, f: impl Fn(usize) -> Res<X> + Sync) -> Res<Vec<X>> {
    let (suivante, fini, echec, lot) = (AtomicUsize::new(0), Mutex::new(vec![]), Mutex::new((usize::MAX, None)), (n / 256).clamp(1, 16));
    let travail = |avant: &dyn Fn()| {
        let mut faits = vec![];
        'lots: while let a = suivante.fetch_add(lot, Relaxed) && a < n {
            for k in a..n.min(a + lot) {
                avant();
                match f(k) {
                    Ok(x) => faits.push((k, x)),
                    Err(e) => { suivante.fetch_max(n, Relaxed); let mut m = echec.lock().unwrap(); if k < m.0 { *m = (k, Some(e)) } break 'lots } // plus personne n'en commence d'autres
                }
            }
        }
        fini.lock().unwrap().extend(faits);
    };
    let coeurs = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|s| {
        let appelle = |aides: usize| for _ in 0..aides { let _ = std::thread::Builder::new().stack_size(PILE).spawn_scoped(s, || travail(&|| {})); };
        let (debut, seul) = (Instant::now(), Cell::new(n < 64));
        if !seul.get() { appelle(coeurs.min(n / 64 + 1) - 1) }
        travail(&|| if seul.get() && debut.elapsed() > LONG { seul.set(false); appelle(coeurs.min(n) - 1) })
    });
    if let Some(e) = echec.into_inner().unwrap().1 { return Err(e) }
    let mut v = fini.into_inner().unwrap();
    v.sort_unstable_by_key(|x| x.0);
    Ok(v.into_iter().map(|x| x.1).collect())
}

#[derive(Clone, Copy, PartialEq)]
enum Mode { Verifier, Machine, Temoin }
#[derive(Default)]
struct Bilan { contrats: Duration, analyse: Duration, preuves: Duration, code: Duration, execution: Duration, allocs: u64, frees: u64, sortie: Vec<u8>, #[cfg(test)] machine: Vec<u8> }

// Trouve une bibliothèque : du fichier qui l'utilise et du nom voulu, au fichier et à son texte.
type Cherche<'x> = &'x (dyn Fn(&Path, &str) -> Result<(PathBuf, String), String> + Sync);
fn sur_disque(depuis: &Path, nom: &str) -> Result<(PathBuf, String), String> {
    let jenova = std::env::current_exe().unwrap_or_default();
    let trouve = [depuis, &jenova].into_iter().filter_map(|f| Some(f.parent()?.join(nom))).find(|c| c.is_file());
    let c = trouve.ok_or_else(|| format!("bibliothèque `{nom}` introuvable, ni à côté de ce fichier, ni à côté de `jenova`"))?;
    c.canonicalize().and_then(|c| { let t = std::fs::read_to_string(&c)?; Ok((c, t)) }).map_err(|e| format!("bibliothèque `{nom}` illisible : {e}"))
}
#[cfg(test)]
fn lancer(src: &str, modes: &[Mode], direct: bool) -> Result<Bilan, String> { lancer_avec(Path::new(""), src, modes, direct, &sur_disque) }
fn lancer_avec(chemin: &Path, src: &str, modes: &[Mode], direct: bool, cherche: Cherche) -> Result<Bilan, String> { // direct : écrire au fur et à mesure
    std::thread::scope(|s| std::thread::Builder::new().stack_size(PILE).spawn_scoped(s, || compile(chemin, src, modes, direct, cherche)).unwrap().join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
}
fn montre(tout: &str, fichiers: &[Fichier], (p, m): (Pos, String)) -> String {
    let o = p as usize / 2;
    let f = fichiers.iter().rfind(|f| f.debut <= o).unwrap();
    let (src, o) = (&tout[f.debut..f.fin], o.min(f.fin) - f.debut);
    let debut = src[..o].rfind('\n').map_or(0, |i| i + 1);
    let ligne = src[debut..].split(['\n', '\0']).next().unwrap();
    let (col, ou) = (src[debut..o].chars().count(), if f.nom.is_empty() { String::new() } else { format!("dans {}, ", f.nom) });
    format!("{ou}ligne {}, colonne {} : {m}\n  | {ligne}\n  | {}^", src[..o].matches('\n').count() + 1, col + 1, " ".repeat(col))
}
// Le programme, puis tout ce qu'il utilise, de proche en proche. Un fichier déjà là n'est pas repris.
fn charge(chemin: &Path, src: &str, cherche: Cherche) -> Result<(String, Vec<Fichier>), String> {
    let (mut tout, mut fichiers, mut chemins) = (String::with_capacity(src.len() + lecture::MARGE), vec![], vec![chemin.to_path_buf()]);
    let ajoute = |tout: &mut String, nom: String, src: &str| {
        let debut = tout.len();
        tout.push_str(src); tout.extend(std::iter::repeat_n('\0', lecture::MARGE));
        if tout.len() > (Pos::MAX / 2) as usize { return Err("programme trop gros : 2 Go au plus, bibliothèques comprises".to_string()) }
        Ok(Fichier { nom, debut, code: debut, fin: debut + src.len(), utilise: vec![] })
    };
    fichiers.push(ajoute(&mut tout, String::new(), src)?);
    let mut k = 0;
    while k < fichiers.len() {
        let (code, noms) = lecture::utilise(&tout, fichiers[k].debut).map_err(|e| montre(&tout, &fichiers, e))?;
        fichiers[k].code = code;
        for (p, nom) in noms {
            let (c, texte) = cherche(&chemins[k], &nom).map_err(|m| montre(&tout, &fichiers, (p, m)))?;
            let i = match chemins.iter().position(|x| *x == c) { Some(i) => i, None => { fichiers.push(ajoute(&mut tout, nom, &texte)?); chemins.push(c); chemins.len() - 1 } };
            fichiers[k].utilise.push(i);
        }
        k += 1;
    }
    Ok((tout, fichiers))
}
fn compile(chemin: &Path, src: &str, modes: &[Mode], direct: bool, cherche: Cherche) -> Result<Bilan, String> {
    let (mut b, t) = (Bilan::default(), Instant::now());
    let (tout, fichiers) = charge(chemin, src, cherche)?;
    let montre = |e| montre(&tout, &fichiers, e);
    let mut g: Prog = lecture::sommaire(&tout, &fichiers).map_err(montre)?;
    lecture::types(&mut g).map_err(montre)?;
    let c = chacune(g.sigs.len(), |k| { let c = lecture::contrat(&g, k)?; verif::Verif::contrat(&g, &c.1)?; Ok(c) }).map_err(montre)?;
    for (k, (generiques, a)) in c.into_iter().enumerate() { g.sigs[k].params = a.tv[..a.params].to_vec(); g.sigs[k].generiques = generiques; g.contrats.push(a) }
    let principal = g.noms[0].fonctions.get("main").map(|&k| k as usize);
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
            let (mut v, t) = (temoin::Temoin::neuf(&g), Instant::now());
            v.demarre(k).map_err(montre)?;
            b.execution = t.elapsed();
            assert_eq!(v.allocs, v.frees, "BUG : fuite mémoire");
            (b.allocs, b.frees, b.sortie) = (v.allocs, v.frees, v.sortie);
        } else if m == Mode::Machine {
            let t = Instant::now();
            let code = machine::Code::neuf(&g, k).map_err(montre)?;
            b.code = t.elapsed();
            #[cfg(test)] { b.machine = code.octets().to_vec(); }
            let t = Instant::now();
            let r = code.execute(direct).map_err(montre)?;
            b.execution = t.elapsed();
            assert_eq!(r.allocs, r.frees, "BUG : fuite mémoire");
            assert!(modes.len() < 2 || r.sortie == b.sortie, "BUG : le code machine écrit\n{}\net le témoin\n{}", String::from_utf8_lossy(&r.sortie), String::from_utf8_lossy(&b.sortie));
            (b.allocs, b.frees, b.sortie) = (r.allocs, r.frees, r.sortie);
        }
    }
    Ok(b)
}

pub const VERSION: &str = "0.12.0"; // la même que la première de CHANGELOG.md

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") { println!("jenova {VERSION}"); return }
    if args.iter().any(|a| a == "--impact") {
        let noms: Vec<&str> = args.iter().filter(|a| !a.starts_with("--")).map(|a| &a[..]).collect();
        if noms.is_empty() { eprintln!("usage : jenova --impact nom [nom…], depuis le dossier du projet"); std::process::exit(2) }
        let jenova = std::env::current_exe().unwrap_or_default();
        let (t, trouve) = impact::sur_disque(Path::new("."), jenova.parent().unwrap_or(Path::new("")), &noms);
        print!("{t}"); std::process::exit(!trouve as i32)
    }
    let Some(chemin) = args.iter().find(|a| !a.starts_with("--")) else { eprintln!("usage : jenova fichier.jnv [--verifier | --temoin]\n        jenova --impact nom [nom…]\n        jenova --version"); std::process::exit(2) };
    let mode = if args.iter().any(|a| a == "--verifier") { Mode::Verifier } else if args.iter().any(|a| a == "--temoin") { Mode::Temoin } else { Mode::Machine };
    let src = std::fs::read_to_string(chemin).unwrap_or_else(|e| { eprintln!("{chemin} : {e}"); std::process::exit(2) });
    let ici = Path::new(chemin).canonicalize().unwrap_or_else(|_| chemin.into());
    match lancer_avec(&ici, &src, &[mode], true, &sur_disque) {
        Ok(b) => {
            if mode == Mode::Temoin { let _ = std::io::Write::write_all(&mut std::io::stdout(), &b.sortie); }
            if b.sortie.last().is_some_and(|c| *c != b'\n') { eprintln!() } // nos messages commencent sur une ligne neuve
            eprintln!("[contrats {:?} | analyse {:?} | preuves {:?} | code {:?} | exécution {:?} | {} allocations, {} libérations]", b.contrats, b.analyse, b.preuves, b.code, b.execution, b.allocs, b.frees);
        }
        Err(m) => { eprintln!("{m}"); std::process::exit(1) }
    }
}

#[cfg(test)]
mod biblio;
#[cfg(test)]
mod hasard;
#[cfg(test)]
mod limites;
#[cfg(test)]
mod tests;
