// `jenova --impact nom…` : où est chaque fonction ou type, qui s'en sert, et donc quels fichiers ouvrir pour le changer.
// Rien n'est prouvé ni refusé ici : seuls les mots sont lus, pour servir aussi quand le projet est en plein changement.
// Au moindre doute, un fichier est cité : mieux vaut en lire un de trop que d'en oublier un.
use crate::lecture::{MARGE, mots};
use std::{borrow::Cow, cell::{OnceCell, RefCell}, collections::{BTreeSet, HashMap}, path::{Path, PathBuf}};

struct Fichier { chemin: PathBuf, texte: String, utilise: Vec<usize>, lignes: OnceCell<Vec<usize>> } // lignes : où finit chacune
struct Element<'a> { nom: &'a str, est_type: bool, fichier: usize, haut: usize, debut: usize, tete: usize, fin: usize } // haut : avec ses commentaires ; tete : là où finit l'en-tête
struct Projet<'a> {
    fichiers: &'a [Fichier], elements: Vec<Element<'a>>, noms: HashMap<(&'a str, bool), Vec<usize>>,
    appels: Vec<Vec<(usize, usize)>>, types: Vec<Vec<usize>>, appelants: Vec<Vec<usize>>, // de chaque élément : ce qu'il appelle (place, numéro), les types qu'il nomme, qui l'appelle
}

impl Fichier {
    fn neuf(chemin: PathBuf, texte: String) -> Self { Fichier { chemin, texte: texte.replace('\0', " ") + &"\0".repeat(MARGE), utilise: vec![], lignes: OnceCell::new() } }
    fn nom(&self) -> String { self.chemin.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/") } // sans le `\\?\` que Windows ajoute
    fn ligne(&self, p: usize) -> usize { self.lignes.get_or_init(|| self.texte.match_indices('\n').map(|x| x.0).collect()).partition_point(|&n| n < p) + 1 }
    fn cite(&self) -> Vec<String> { // les `using` du début : `a.b` y désigne a/b.jnv
        let (mut v, mut m) = (vec![], mots(&self.texte, 0).peekable());
        while let Some((_, x, _)) = m.next() {
            if matches!(x, "func" | "type" | "require" | "ensure" | "{") { break }
            if x != "using" { continue }
            let Some((_, n, _)) = m.next_if(|x| x.2) else { continue };
            let mut nom = n.to_string();
            while m.next_if(|x| x.1 == ".").is_some() { if let Some((_, n, _)) = m.next_if(|x| x.2) { nom.push('/'); nom.push_str(n) } }
            v.push(nom + ".jnv");
        }
        v
    }
    fn elements<'a>(&'a self, fichier: usize, v: &mut Vec<Element<'a>>) { // chacun va jusqu'au suivant : une accolade oubliée ne fait perdre aucun appel
        let (m, premier, mut i) = (mots(&self.texte, 0).collect::<Vec<_>>(), v.len(), 0);
        while i < m.len() {
            let mut j = i;
            let annonce = |i: usize| m[i].1 == "write" && m.get(i + 1).is_some_and(|m| matches!(m.1, "func" | "require" | "ensure" | "down")); // dans un corps, `write` est suivi d'une valeur
            if matches!(m[i].1, "require" | "ensure" | "down") || annonce(i) { while j < m.len() && !matches!(m[j].1, "func" | "type" | "using" | "while" | "{" | "}") { j += 1 } } // un contrat va avec le `func` qui le suit
            if j < m.len() && (m[j].1 == "func" || j == i && m[j].1 == "type") {
                let nom = m.get(j + 1).filter(|x| x.2).map_or("(sans nom)", |x| x.1);
                let borne = if v.len() > premier { v[v.len() - 1].fin } else { 0 };
                v.push(Element { nom, est_type: m[j].1 == "type", fichier, haut: avec_commentaires(&self.texte, m[i].0, borne), debut: m[i].0, tete: 0, fin: m[j].0 + m[j].1.len() });
                i = j + 1;
            } else {
                if v.len() > premier && let Some(e) = v.last_mut() { if m[i].1 == "{" && e.tete == 0 { e.tete = m[i].0 } e.fin = m[i].0 + m[i].1.len() }
                i += 1;
            }
        }
    }
}
// Remonte des commentaires collés au-dessus d'une fonction : ils l'expliquent.
fn avec_commentaires(t: &str, debut: usize, borne: usize) -> usize {
    let mut haut = t[..debut].rfind('\n').map_or(0, |i| i + 1);
    if haut < borne || !t[haut..debut].trim().is_empty() { return debut }
    while haut > borne { let l = t[..haut - 1].rfind('\n').map_or(0, |i| i + 1); if l < borne || !t[l..haut].trim_start().starts_with('#') { break } haut = l }
    haut
}

impl<'a> Projet<'a> {
    fn neuf(fichiers: &'a [Fichier]) -> Self {
        let (mut elements, mut noms) = (vec![], HashMap::<_, Vec<_>>::new());
        for (k, f) in fichiers.iter().enumerate() { f.elements(k, &mut elements) }
        for (i, e) in elements.iter().enumerate() { noms.entry((e.nom, e.est_type)).or_default().push(i) }
        let mut p = Projet { fichiers, elements, noms, appels: vec![], types: vec![], appelants: vec![] };
        (p.appels, p.types) = (0..p.elements.len()).map(|e| p.nomme(e)).unzip();
        p.appelants = vec![vec![]; p.elements.len()];
        for (e, v) in p.appels.iter().enumerate() { for &(_, x) in v { if p.appelants[x].last() != Some(&e) { p.appelants[x].push(e) } } }
        p
    }
    fn de(&self, e: usize) -> &'a Fichier { &self.fichiers[self.elements[e].fichier] }
    fn lieu(&self, e: usize) -> String { // « f, dans a.jnv, lignes 3 à 7 »
        let (x, f) = (&self.elements[e], self.de(e));
        let (a, b) = (f.ligne(x.haut), f.ligne(x.fin - 1));
        format!("{}{}, dans {}, {}", x.nom, if x.est_type { ", type" } else { "" }, f.nom(), if a == b { format!("ligne {a}") } else { format!("lignes {a} à {b}") })
    }
    // Comme le compilateur : un nom se cherche dans son fichier, puis dans ceux que ce fichier utilise, sans aller plus loin.
    fn designe(&self, fichier: usize, nom: &str, est_type: bool) -> Vec<usize> {
        let tous = self.noms.get(&(nom, est_type)).map_or(&[][..], |v| v);
        let ici = |f: &dyn Fn(usize) -> bool| tous.iter().copied().filter(|&e| f(self.elements[e].fichier)).collect::<Vec<_>>();
        let chez_lui = ici(&|f| f == fichier);
        if chez_lui.is_empty() { ici(&|f| self.fichiers[fichier].utilise.contains(&f)) } else { chez_lui }
    }
    fn nomme(&self, e: usize) -> (Vec<(usize, usize)>, Vec<usize>) {
        let x = &self.elements[e];
        let m: Vec<_> = mots(&self.de(e).texte, x.debut).take_while(|m| m.0 < x.fin).collect();
        let entete = m.iter().position(|m| m.1 == "func").map_or(0, |i| i + 2);
        let generiques: Vec<&str> = if m.get(entete).is_some_and(|m| m.1 == "[") { m[entete..].iter().take_while(|m| m.1 != "]").map(|m| m.1).collect() } else { vec![] };
        let (mut appels, mut types) = (vec![], vec![]);
        for (i, &(p, nom, est_nom)) in m.iter().enumerate() {
            let (avant, apres) = (if i > 0 { m[i - 1].1 } else { "" }, m.get(i + 1).map_or("", |m| m.1));
            if !est_nom || avant == "func" { continue }
            if apres == "(" { appels.extend(self.designe(x.fichier, nom, false).into_iter().map(|e| (p, e))) }
            if apres != ":" && (apres == "(" || matches!(avant, ":" | "&" | "mut" | "[" | "," | "vec" | "box" | "rc" | "arc" | "cell" | "refcell" | "mutex")) && !generiques.contains(&nom) { types.extend(self.designe(x.fichier, nom, true)) }
        }
        (appels, types)
    }
    fn texte(&self, e: usize) -> String { // ce qu'il faut savoir pour s'en servir : le contrat d'une fonction, les champs d'un type
        let x = &self.elements[e];
        self.de(e).texte[x.debut..if x.est_type || x.tete == 0 { x.fin } else { x.tete }].lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| format!("      {l}\n")).collect()
    }
    fn cherche(&self, mot: &str, ailleurs: &[(String, Vec<usize>)]) -> String { // un mot qui n'est le nom de rien mène aux fonctions qui en parlent
        let (petit, mut v) = (mot.to_lowercase(), vec![]);
        let mut e = 0;
        for (k, f) in self.fichiers.iter().enumerate() {
            let (debut, tout) = (e, f.nom().to_lowercase().contains(&petit));
            while e < self.elements.len() && self.elements[e].fichier == k { e += 1 }
            if !tout && !f.texte.to_lowercase().contains(&petit) { continue }
            let avant = v.len();
            v.extend((debut..e).filter(|&e| { let x = &self.elements[e]; tout || f.texte[x.haut..x.fin].to_lowercase().contains(&petit) }).map(|e| self.lieu(e)));
            if v.len() == avant { v.push(match f.texte.lines().position(|l| l.to_lowercase().contains(&petit)) { Some(l) => format!("{}, ligne {}, hors de toute fonction", f.nom(), l + 1), None => f.nom() }) }
        }
        v.extend(ailleurs.iter().map(cite));
        if v.is_empty() { return format!("`{mot}` : ce mot n'est nulle part dans le projet.\n") }
        let mut t = format!("`{mot}` : ni fonction ni type de ce nom. Ce mot se trouve dans :\n");
        for l in v.iter().take(30) { t += &format!("  {l}\n") }
        if v.len() > 30 { t += &format!("  et {} autres : choisir un mot plus rare\n", v.len() - 30) }
        t
    }
}

// Les fichiers qui ne sont pas en .jnv se cherchent par leur texte : pour chaque mot, et selon que c'est un nom ou non, où il est.
type Ailleurs<'x> = &'x dyn Fn(&[(&str, bool)]) -> Vec<Vec<(String, Vec<usize>)>>;
fn lignes(t: &str, mot: &str, nom: bool) -> Vec<usize> { // un nom se cherche entier et tel quel ; un mot, n'importe où, majuscules ou non
    let (t, mot) = if nom { (Cow::from(t), Cow::from(mot)) } else { (t.to_lowercase().into(), mot.to_lowercase().into()) };
    if mot.is_empty() || !t.contains(&*mot) { return vec![] }
    let colle = |c: Option<char>| nom && c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    t.split('\n').enumerate().filter(|(_, l)| l.match_indices(&*mot).any(|(i, _)| !colle(l[..i].chars().next_back()) && !colle(l[i + mot.len()..].chars().next()))).map(|(n, _)| n + 1).collect()
}
fn cite((f, l): &(String, Vec<usize>)) -> String { // « LISEZ.md, lignes 3, 8 »
    let v: Vec<String> = l.iter().take(5).map(|l| l.to_string()).collect();
    format!("{f}, ligne{} {}{}", if l.len() > 1 { "s" } else { "" }, v.join(", "), if l.len() > 5 { format!(" et {} autre{}", l.len() - 5, if l.len() > 6 { "s" } else { "" }) } else { String::new() })
}

// Les fichiers du projet, le dossier de `jenova`, de quoi lire une bibliothèque hors du projet, et ce qu'on veut changer.
// Rend ce qu'il y a à écrire, et si tout a été trouvé.
pub fn impact(textes: Vec<(PathBuf, String)>, jenova: &Path, charge: &dyn Fn(&Path) -> Option<(PathBuf, String)>, ailleurs: Ailleurs, demandes: &[&str]) -> (String, bool) {
    let mut fichiers: Vec<Fichier> = textes.into_iter().map(|(c, t)| Fichier::neuf(c, t)).collect();
    let mut connus: HashMap<PathBuf, Option<usize>> = fichiers.iter().enumerate().map(|(i, f)| (f.chemin.clone(), Some(i))).collect();
    let mut k = 0;
    while k < fichiers.len() {
        for nom in fichiers[k].cite() {
            let i = [fichiers[k].chemin.parent().unwrap_or(Path::new("")).join(&nom), jenova.join(&nom)].into_iter().find_map(|c| {
                if let Some(i) = connus.get(&c) { return *i }
                let i = charge(&c).map(|(vrai, t)| *connus.entry(vrai.clone()).or_insert_with(|| { fichiers.push(Fichier::neuf(vrai, t)); Some(fichiers.len() - 1) })).flatten();
                connus.insert(c, i); i
            });
            if let Some(i) = i && i != k && !fichiers[k].utilise.contains(&i) { fichiers[k].utilise.push(i) }
        }
        k += 1;
    }
    let p = Projet::neuf(&fichiers);
    let (mut t, mut perdus, mut vises) = (String::new(), String::new(), vec![]);
    for d in demandes {
        let (ou, nom) = d.rsplit_once('.').map_or((None, *d), |(a, b)| (Some(a.replace('.', "/")), b)); // `a.f` : la fonction f de a.jnv
        let v: Vec<usize> = [false, true].iter().filter_map(|&x| p.noms.get(&(nom, x))).flatten().copied().filter(|&e| ou.as_ref().is_none_or(|o| p.de(e).chemin.with_extension("").ends_with(o))).collect();
        if v.is_empty() { perdus += &p.cherche(d, &ailleurs(&[(d, false)])[0]) }
        for e in v { if !vises.contains(&e) { vises.push(e) } }
    }
    let ouvrir: BTreeSet<usize> = vises.iter().map(|&e| p.elements[e].fichier).collect();
    let mut aussi = BTreeSet::new();
    let cites = ailleurs(&vises.iter().map(|&e| (p.elements[e].nom, true)).collect::<Vec<_>>());
    let mut atteints: Vec<usize> = vec![]; // ceux dont le résultat peut changer, puis leurs appelants, de proche en proche
    for (&e, cites) in vises.iter().zip(&cites) {
        t += &format!("{}{}\n", if t.is_empty() { "" } else { "\n" }, p.lieu(e));
        if p.elements[e].est_type {
            let (mut dedans, mut k) = (vec![e], 0); // ce type, puis tous ceux qui le contiennent
            let qui = |est_type: bool, vus: &[usize]| (0..p.elements.len()).filter(|&x| p.elements[x].est_type == est_type && p.types[x].iter().any(|t| vus.contains(t))).collect::<Vec<_>>();
            while k < dedans.len() { for x in qui(true, &dedans[k..k + 1]) { if !dedans.contains(&x) { dedans.push(x) } } k += 1 }
            let usagers = qui(false, &dedans);
            for (titre, v) in [("contenu dans", &dedans[1..]), ("utilisé par", &usagers[..])] {
                if !v.is_empty() { t += &format!("  {titre} :\n") }
                for &x in v { t += &format!("    {}\n", p.lieu(x).replacen(", type,", ",", 1)); aussi.insert(p.elements[x].fichier); }
            }
            atteints.extend(usagers);
        } else {
            atteints.push(e);
            let mut titre = "  appelée par :\n";
            for &x in p.appelants[e].iter().filter(|&&x| x != e) {
                let f = p.de(x);
                let l: BTreeSet<usize> = p.appels[x].iter().filter(|n| n.1 == e).map(|n| f.ligne(n.0)).collect();
                let l: Vec<String> = l.iter().map(|l| l.to_string()).collect();
                t += &format!("{titre}    {} : ligne{} {}\n", p.lieu(x), if l.len() > 1 { "s" } else { "" }, l.join(", "));
                titre = ""; aussi.insert(p.elements[x].fichier);
            }
            let appelees: BTreeSet<usize> = p.appels[e].iter().map(|n| n.1).filter(|&x| x != e).collect();
            let (mut types, mut reste) = (BTreeSet::new(), p.types[e].clone());
            while let Some(x) = reste.pop() { if types.insert(x) { reste.extend(&p.types[x]) } } // et les types de leurs champs
            for (titre, v) in [("appelle", &appelees), ("utilise", &types)] {
                if !v.is_empty() { t += &format!("  {titre} :\n") }
                for &x in v { t += &format!("    {}, dans {}\n{}", p.elements[x].nom, p.de(x).nom(), p.texte(x)) }
            }
        }
        if !cites.is_empty() { t += "  cité aussi dans :\n" }
        for c in cites.iter().take(10) { t += &format!("    {}\n", cite(c)) }
        if cites.len() > 10 { t += &if cites.len() == 11 { "    et 1 autre fichier\n".to_string() } else { format!("    et {} autres fichiers\n", cites.len() - 10) } }
    }
    if !vises.is_empty() {
        let noms = |v: &BTreeSet<usize>| v.iter().map(|&k| fichiers[k].nom()).collect::<Vec<_>>().join(", ");
        let seuls: BTreeSet<usize> = aussi.difference(&ouvrir).copied().collect();
        t += &format!("\nÀ ouvrir : {}\n", noms(&ouvrir));
        let change = match (vises.iter().any(|&e| !p.elements[e].est_type), vises.iter().any(|&e| p.elements[e].est_type)) { (true, false) => "le nom, les arguments ou le contrat", (false, _) => "le nom ou les champs", _ => "le nom, les arguments, le contrat ou les champs" };
        if !seuls.is_empty() { t += &format!("Si {change} changent, aussi : {}\n", noms(&seuls)) }
        let n = ouvrir.len() + seuls.len();
        t += &format!("{n} fichier{} .jnv sur {}{}.\n", if n > 1 { "s" } else { "" }, fichiers.len(), if n < fichiers.len() { " ; les autres n'ont pas à être lus" } else { "" });
        // Un effet que le contrat ne dit pas, comme un texte affiché, ne se voit qu'en lançant les programmes concernés.
        let mut vus = vec![false; p.elements.len()];
        while let Some(e) = atteints.pop() { if !std::mem::replace(&mut vus[e], true) { atteints.extend(&p.appelants[e]) } }
        let programmes: BTreeSet<usize> = (0..vus.len()).filter(|&e| vus[e] && p.elements[e].nom == "main").map(|e| p.elements[e].fichier).collect();
        if !programmes.is_empty() { t += &format!("À lancer avant et après, pour comparer le résultat : {}\n", noms(&programmes)) }
        if !perdus.is_empty() { t.push('\n') }
    }
    (t + &perdus, perdus.is_empty())
}

// Ouvrir un fichier est lent, surtout la première fois : plusieurs à la fois.
fn a_plusieurs<Y: Send>(v: &[PathBuf], f: impl Fn(&Path) -> Y + Sync) -> Vec<Y> {
    let (f, coeurs) = (&f, std::thread::available_parallelism().map_or(1, |n| n.get()));
    std::thread::scope(|s| {
        let fils: Vec<_> = v.chunks(v.len().div_ceil(coeurs).max(32)).map(|l| s.spawn(move || l.iter().map(|c| f(c)).collect::<Vec<_>>())).collect();
        fils.into_iter().flat_map(|f| f.join().unwrap()).collect()
    })
}
const GROS: u64 = 4 << 20; // au-delà, un fichier qui n'est pas en .jnv n'est pas lu, mais c'est dit
enum Lu { Texte(String), Gros, Rien } // Rien : une image, un programme, ou un fichier illisible
fn texte(c: &Path) -> Lu {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(c) else { return Lu::Rien };
    let mut v = vec![];
    if f.by_ref().take(8192).read_to_end(&mut v).is_err() || v.contains(&0) { return Lu::Rien } // un texte ne contient pas d'octet nul
    if f.metadata().map_or(0, |m| m.len()) > GROS { return Lu::Gros }
    if f.read_to_end(&mut v).is_err() { return Lu::Rien }
    Lu::Texte(String::from_utf8_lossy(&v).into_owned())
}

// Le projet est le dossier où l'on est, avec ses sous-dossiers, sauf ceux dont le nom commence par un point.
pub fn sur_disque(racine: &Path, jenova: &Path, demandes: &[&str]) -> (String, bool) {
    let (mut dossiers, mut chemins, mut autres) = (vec![PathBuf::new()], vec![], vec![]);
    while let Some(d) = dossiers.pop() {
        let fabrique = d.iter().any(|d| ["node_modules", "target", "__pycache__"].iter().any(|x| d == *x)); // rien d'écrit à la main
        for e in std::fs::read_dir(racine.join(&d)).into_iter().flatten().flatten() {
            let c = d.join(e.file_name());
            if e.file_type().is_ok_and(|g| g.is_dir()) { if !e.file_name().to_string_lossy().starts_with('.') { dossiers.push(c) } }
            else if c.extension().is_some_and(|x| x == "jnv") { chemins.push(c) } else if !fabrique { autres.push(c) }
        }
    }
    chemins.sort(); autres.sort();
    let (mut textes, mut rates) = (vec![], BTreeSet::new());
    let montre = |c: &Path| c.to_string_lossy().replace('\\', "/");
    let lus = a_plusieurs(&chemins, |c| std::fs::read_to_string(racine.join(c)));
    for (c, lu) in chemins.into_iter().zip(lus) { match lu { Ok(t) => textes.push((c, t)), Err(_) => { rates.insert(montre(&c) + " : illisible, à regarder à part\n"); } } }
    if textes.is_empty() { return (rates.into_iter().collect::<String>() + "aucun fichier .jnv ici\n", false) }
    let vrai = racine.canonicalize().unwrap_or_default();
    let relatif = |c: PathBuf| c.strip_prefix(&vrai).map(|c| c.to_path_buf()).unwrap_or(c);
    let charge = |c: &Path| { let c = racine.join(c).canonicalize().ok()?; let t = std::fs::read_to_string(&c).ok()?; Some((relatif(c), t)) };
    let jenova = jenova.canonicalize().map(relatif).unwrap_or(jenova.to_path_buf());
    let rates = RefCell::new(rates);
    let ailleurs = |m: &[(&str, bool)]| {
        let mut r = vec![vec![]; m.len()];
        if m.is_empty() { return r }
        let vus = a_plusieurs(&autres, |c| match texte(&racine.join(c)) { Lu::Texte(t) => Some(m.iter().map(|m| lignes(&t, m.0, m.1)).collect::<Vec<_>>()), Lu::Gros => None, Lu::Rien => Some(vec![]) });
        for (c, v) in autres.iter().zip(vus) {
            match v { Some(v) => for (r, l) in r.iter_mut().zip(v) { if !l.is_empty() { r.push((montre(c), l)) } }, None => { rates.borrow_mut().insert(montre(c) + " : trop gros, à regarder à part\n"); } }
        }
        r
    };
    let (t, ok) = impact(textes, &jenova, &charge, &ailleurs, demandes);
    (t + &rates.take().into_iter().collect::<String>(), ok)
}

#[cfg(test)]
mod essais {
    use super::*;
    fn sur(f: &[(&str, &str)], noms: &[&str]) -> (String, bool) { avec(f, &[], noms) }
    fn avec(f: &[(&str, &str)], autres: &[(&str, &str)], noms: &[&str]) -> (String, bool) { // autres : des fichiers qui ne sont pas en .jnv
        let ailleurs = |m: &[(&str, bool)]| m.iter().map(|m| autres.iter().map(|a| (a.0.to_string(), lignes(a.1, m.0, m.1))).filter(|a| !a.1.is_empty()).collect()).collect();
        impact(f.iter().map(|x| (x.0.into(), x.1.into())).collect(), Path::new(""), &|_| None, &ailleurs, noms)
    }
    fn dit(f: &[(&str, &str)], noms: &[&str], attendu: &str) { let (t, ok) = sur(f, noms); assert_eq!((t.trim(), ok), (attendu.trim(), true)) }

    const STOCK: &[(&str, &str)] = &[
        ("main.jnv", "using vente\nusing retour\n\nfunc main() {\n  val reste = 500\n  vend(&mut reste, &30)\n  rend(&mut reste)\n}\n"),
        ("retour.jnv", "using stock\n\nfunc rend(reste: &mut int) {\n  if 0 <= reste^ and reste^ <= 99 { ajoute(reste, &1) }\n}\n"),
        ("stock.jnv", "# Enlève des pièces du stock.\nrequire 0 <= n^ and n^ <= reste^\nensure reste^ == old reste^ - n^\nfunc retire(reste: &mut int, n: &int) { reste^ = reste^ - n^ }\n\nrequire 0 <= n^ and n^ <= 9 and 0 <= reste^ and reste^ <= 99\nfunc ajoute(reste: &mut int, n: &int) { reste^ = reste^ + n^ }\n"),
        ("vente.jnv", "using stock\n\nfunc vend(reste: &mut int, n: &int) {\n  if 0 <= n^ and n^ <= reste^ {\n    retire(reste, n)\n  }\n}\n"),
    ];

    #[test]
    fn impact_un_changement() {
        dit(STOCK, &["retire"], "retire, dans stock.jnv, lignes 1 à 4
  appelée par :
    vend, dans vente.jnv, lignes 3 à 7 : ligne 5

À ouvrir : stock.jnv
Si le nom, les arguments ou le contrat changent, aussi : vente.jnv
2 fichiers .jnv sur 4 ; les autres n'ont pas à être lus.
À lancer avant et après, pour comparer le résultat : main.jnv");
        // les contrats de ce qu'elle appelle sont donnés : pas besoin d'ouvrir leur fichier
        dit(STOCK, &["vend"], "vend, dans vente.jnv, lignes 3 à 7
  appelée par :
    main, dans main.jnv, lignes 4 à 8 : ligne 6
  appelle :
    retire, dans stock.jnv
      require 0 <= n^ and n^ <= reste^
      ensure reste^ == old reste^ - n^
      func retire(reste: &mut int, n: &int)

À ouvrir : vente.jnv
Si le nom, les arguments ou le contrat changent, aussi : main.jnv
2 fichiers .jnv sur 4 ; les autres n'ont pas à être lus.
À lancer avant et après, pour comparer le résultat : main.jnv");
    }
    #[test]
    fn impact_affichage_annonce() { // `write` fait partie du contrat, mais seulement avant `func`
        let (t, _) = sur(&[("a.jnv", "func h() { g() write 1 }\nwrite\nrequire n^ > 0\nfunc f(n: &int) { write n^ }\n# dit 2\nwrite func g() { f(&2) write 2 }")], &["g"]);
        assert!(t.starts_with("g, dans a.jnv, lignes 5 à 6\n  appelée par :\n    h, dans a.jnv, ligne 1 : ligne 1\n  appelle :\n    f, dans a.jnv\n      write\n      require n^ > 0\n      func f(n: &int)\n"), "{t}");
    }
    #[test]
    fn impact_plusieurs_changements() {
        let (t, ok) = sur(STOCK, &["retire", "ajoute", "retire"]);
        assert!(ok && t.ends_with("À ouvrir : stock.jnv\nSi le nom, les arguments ou le contrat changent, aussi : retour.jnv, vente.jnv\n3 fichiers .jnv sur 4 ; les autres n'ont pas à être lus.\nÀ lancer avant et après, pour comparer le résultat : main.jnv\n"), "{t}");
        assert_eq!((t.matches("retire, dans").count(), t.matches("ajoute, dans").count()), (1, 1), "{t}");
        // un fichier déjà ouvert pour un changement n'est pas redit pour l'autre
        let (t, _) = sur(STOCK, &["retire", "vend"]);
        assert!(t.contains("À ouvrir : stock.jnv, vente.jnv\nSi le nom, les arguments ou le contrat changent, aussi : main.jnv\n3 fichiers"), "{t}");
    }
    #[test]
    fn impact_noms_visibles() {
        let f: &[(&str, &str)] = &[("a.jnv", "func f() { }"), ("b.jnv", "func f() { }"), ("c.jnv", "using a func g() { f() }"), ("d.jnv", "using a using b func f() { } func h() { f() }"), ("e.jnv", "using c func i() { g() }"), ("x/a.jnv", "func f() { }"), ("x/c.jnv", "using a func k() { f() }")];
        let qui = |n: &str| sur(f, &[n]).0.lines().filter(|l| l.starts_with("    ")).map(|l| l.trim().split(',').next().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(qui("a.f"), ["g", "k"]); // `a.f` désigne f dans tout fichier a.jnv
        assert_eq!(qui("x.a.f"), ["k"]);
        assert_eq!(qui("b.f"), [""; 0]);   // `d` a son propre `f`
        assert_eq!(qui("d.f"), ["h"]);
        assert_eq!(qui("f"), ["g", "h", "k"]);
        let (t, _) = sur(f, &["c.g"]); // `c` n'utilise pas `b` : seul le `f` de `a` est appelé
        assert!(t.contains("    f, dans a.jnv\n") && !t.contains("b.jnv"), "{t}");
        // ni les textes, ni les commentaires, ni les champs, ni les variables ; et un appel à soi-même n'ajoute rien
        dit(&[("a.jnv", "func f(n: &int) { f(n) }\ntype P { f: int }\nfunc g(p: &P) { write \"f(1)\", p.f # f(&1)\n val f = 1 write f }")], &["f"], "f, dans a.jnv, ligne 1\n\nÀ ouvrir : a.jnv\n1 fichier .jnv sur 1.");
    }
    #[test]
    fn impact_programmes_a_relancer() { // un effet que le contrat ne dit pas se voit en lançant les programmes, même à plusieurs appels de là
        let f: &[(&str, &str)] = &[("a.jnv", "type T { n: int } func f() { g() } func g() { f() } func h(t: &T) { } func seule() { }"), ("b.jnv", "using a func k() { f() }"),
            ("p.jnv", "using b func main() { k() }"), ("q.jnv", "using a func main() { val t = T(1) h(&t) }"), ("r.jnv", "using a func main() { write \"f()\" } func autre() { g() }")];
        let qui = |n: &str| sur(f, &[n]).0.lines().find_map(|l| l.strip_prefix("À lancer avant et après, pour comparer le résultat : ").map(str::to_string));
        for (n, p) in [("f", Some("p.jnv")), ("g", Some("p.jnv")), ("h", Some("q.jnv")), ("T", Some("q.jnv")), ("r.main", Some("r.jnv")), ("seule", None), ("autre", None)] { assert_eq!(qui(n).as_deref(), p, "{n}") }
        assert!(sur(f, &["h", "k"]).0.ends_with(" : p.jnv, q.jnv\n"));
    }
    #[test]
    fn impact_autres_fichiers() {
        let lisez = "La fonction `retire` enlève.\nOn ne peut pas retirer, ni retire2, ni déretire, ni _retire.\nAvant:retire.";
        let (t, _) = avec(STOCK, &[("LISEZ.md", lisez), ("essai.py", "rien")], &["retire", "ajoute"]);
        assert!(t.contains("ligne 5\n  cité aussi dans :\n    LISEZ.md, lignes 1, 3\n\najoute, dans") && t.matches("cité").count() == 1, "{t}");
        let gros = "retire\n".repeat(8); // un nom trop courant ne noie pas celui qui lit
        let noms: Vec<String> = (10..22).map(|i| format!("f{i}.txt")).collect();
        let (t, _) = avec(STOCK, &noms.iter().map(|n| (&n[..], &gros[..])).collect::<Vec<_>>(), &["retire"]);
        assert!(t.contains("    f19.txt, lignes 1, 2, 3, 4, 5 et 3 autres\n    et 2 autres fichiers\n") && !t.contains("f20"), "{t}");
        let (t, _) = avec(STOCK, &noms[..11].iter().map(|n| (&n[..], &gros[..42])).collect::<Vec<_>>(), &["retire"]);
        assert!(t.contains("    f19.txt, lignes 1, 2, 3, 4, 5 et 1 autre\n    et 1 autre fichier\n"), "{t}");
        // un mot qui n'est pas un nom se cherche là aussi
        assert_eq!(avec(STOCK, &[("LISEZ.md", "un\nDeux GIRAFES")], &["girafe"]), ("`girafe` : ni fonction ni type de ce nom. Ce mot se trouve dans :\n  LISEZ.md, ligne 2\n".into(), false));
    }
    #[test]
    fn impact_types() { // qui manie une valeur nomme son type, ou un type qui le contient
        let f: &[(&str, &str)] = &[("t.jnv", "type Note { n: int }\ntype Eleve { note: Note }\ntype Seul { n: int }"), ("u.jnv", "using t func lit(e: &Eleve, r: &mut int) { r^ = e.note.n }"), ("v.jnv", "using t func cree() { val x = Note(3) }"), ("w.jnv", "using t func rien(s: &Seul) { }")];
        dit(f, &["Note"], "Note, type, dans t.jnv, ligne 1
  contenu dans :
    Eleve, dans t.jnv, ligne 2
  utilisé par :
    lit, dans u.jnv, ligne 1
    cree, dans v.jnv, ligne 1

À ouvrir : t.jnv
Si le nom ou les champs changent, aussi : u.jnv, v.jnv
3 fichiers .jnv sur 4 ; les autres n'ont pas à être lus.");
        // les champs dont une fonction a besoin sont donnés avec elle
        dit(f, &["lit"], "lit, dans u.jnv, ligne 1
  utilise :
    Note, dans t.jnv
      type Note { n: int }
    Eleve, dans t.jnv
      type Eleve { note: Note }

À ouvrir : u.jnv
1 fichier .jnv sur 4 ; les autres n'ont pas à être lus.");
        // un paramètre de type cache le type du même nom ; un champ ou une variable n'en est pas un
        dit(&[("a.jnv", "type T { n: int }\nfunc f[T](x: &T) { }\ntype P { T: int }\nfunc g(p: &P) { write p.T }")], &["T"], "T, type, dans a.jnv, ligne 1\n\nÀ ouvrir : a.jnv\n1 fichier .jnv sur 1.");
        dit(&[("a.jnv", "type f { n: int }\nfunc f() { }")], &["f"], "f, dans a.jnv, ligne 2\n\nf, type, dans a.jnv, ligne 1\n\nÀ ouvrir : a.jnv\n1 fichier .jnv sur 1."); // même nom, sans rapport
        let (t, _) = sur(f, &["Note", "lit"]);
        assert!(t.contains("À ouvrir : t.jnv, u.jnv\nSi le nom, les arguments, le contrat ou les champs changent, aussi : v.jnv\n"), "{t}");
    }
    #[test]
    fn impact_par_un_mot() { // quand le nom n'est pas connu, un mot de la demande mène aux fonctions qui en parlent
        let (t, ok) = sur(STOCK, &["pièces"]);
        assert_eq!((t.as_str(), ok), ("`pièces` : ni fonction ni type de ce nom. Ce mot se trouve dans :\n  retire, dans stock.jnv, lignes 1 à 4\n", false));
        let (t, ok) = sur(STOCK, &["STOCK"]); // dans le nom d'un fichier, ou ailleurs, majuscules ou non
        assert!(!ok && t.contains("retire, dans") && t.contains("ajoute, dans") && !t.contains("vend"), "{t}");
        assert_eq!(sur(STOCK, &["girafe"]), ("`girafe` : ce mot n'est nulle part dans le projet.\n".into(), false));
        assert_eq!(sur(&[("a.jnv", "# Gestion du dépôt\n\nfunc f() { }")], &["dépôt"]).0, "`dépôt` : ni fonction ni type de ce nom. Ce mot se trouve dans :\n  a.jnv, ligne 1, hors de toute fonction\n");
        let gros: String = (0..50).map(|i| format!("func f{i}() {{ write \"oui\" }}\n")).collect(); // un mot trop courant ne noie pas celui qui lit
        let (t, _) = sur(&[("a.jnv", &gros)], &["oui"]);
        assert!(t.lines().count() == 32 && t.ends_with("  et 20 autres : choisir un mot plus rare\n"), "{t}");
        let (t, ok) = sur(STOCK, &["retire", "girafe"]);
        assert!(!ok && t.contains("À ouvrir : stock.jnv") && t.contains("`girafe`"), "{t}");
    }
    #[test]
    fn impact_projet_en_chantier() { // un fichier faux n'empêche rien
        let f: &[(&str, &str)] = &[("s.jnv", "func f(a: &int) { write 1 +\nfunc g(a: &int) { f(a) ) ] }\nrequire\nfunc h( { f(&1) }"), ("t.jnv", "using s\nusing\nfunc k() { f(&2) \"jamais fermé\n"), ("vide.jnv", "")];
        let t = sur(f, &["f"]).0;
        for m in ["    g, dans s.jnv, ligne 2 : ligne 2\n", "    h, dans s.jnv, lignes 3 à 4 : ligne 4\n", "    k, dans t.jnv, ligne 3 : ligne 3\n"] { assert!(t.contains(m), "{m}{t}") }
    }

    // Le vrai compilateur sert de juge : sur des projets au hasard, les appels qu'il trouve sont exactement ceux que dit `--impact`.
    #[test]
    fn impact_comme_le_compilateur() {
        use crate::{charge, lecture};
        use std::collections::BTreeSet;
        let mut g = 0x2545_F491_4F6C_DD1Du64;
        let mut de = move |n: usize| { g ^= g << 13; g ^= g >> 7; g ^= g << 17; (g >> 20) as usize % n };
        const NOMS: [&str; 5] = ["a", "b", "été", "suite_du_mot", "main"];
        const LIEUX: [&str; 7] = ["p.jnv", "q.jnv", "r.jnv", "s.jnv", "x/p.jnv", "x/q.jnv", "x/t.jnv"];
        let mut total = 0;
        for _ in 0..500 {
            let defs: Vec<Vec<usize>> = LIEUX.iter().map(|_| { let n = 1 + de(3); let mut v: Vec<usize> = (0..n).map(|_| de(5)).collect(); v.sort(); v.dedup(); v }).collect();
            let trouve = |i: usize, nom: &str| LIEUX.iter().position(|l| LIEUX[i].starts_with("x/") && *l == format!("x/{nom}.jnv")).or(LIEUX.iter().position(|l| *l == format!("{nom}.jnv")));
            let mut fichiers: Vec<(&str, String)> = vec![];
            for i in 0..LIEUX.len() {
                let (mut t, mut vus) = (String::new(), vec![]);
                for _ in 0..de(4) { let nom = ["p", "q", "r", "s", "x.p", "x.t"][de(6)]; if let Some(j) = trouve(i, &nom.replace('.', "/")) { t += &format!("using {nom}\n"); if j != i && !vus.contains(&j) { vus.push(j) } } }
                t += &format!("type T{i} {{ a: int, b: int }}\n");
                for &d in &defs[i] {
                    if de(2) == 0 { t += "# a(&1) dans un commentaire }\nrequire n^ > 0 and \"b(\" == \"b(\"\n" }
                    t += &format!("{}func {}(n: &int) {{\n  write \"b(n)\"\n", if NOMS[d] == "main" { "" } else { "write\n" }, NOMS[d]); // toutes affichent, donc l'annoncent
                    for _ in 0..de(5) {
                        let m = de(5);
                        let ok = defs[i].contains(&m) || vus.iter().filter(|&&j| defs[j].contains(&m)).count() == 1;
                        t += &match de(6) { 0 => "  write \"a(&1) { \"\n".to_string(), 1 => "  val a = 1 { val d = a + n^ }\n".into(), 2 => format!("  val t = T{i}(1, 2) write t.b # d(n)\n"), 3 if ok => format!("  if n^ > 1 {{ par {{ {0}(n) {0}(&(n^ - 1)) }} }}\n", NOMS[m]), _ if ok => format!("  {}(n)\n", NOMS[m]), _ => "\n".into() };
                    }
                    t += "}\n";
                }
                fichiers.push((LIEUX[i], t));
            }
            let mut vrai: BTreeSet<[String; 4]> = BTreeSet::new(); // appelée : fichier, nom ; puis qui l'appelle
            for (lieu, texte) in &fichiers {
                let cherche = |depuis: &Path, nom: &str| [depuis.parent().unwrap().join(nom), PathBuf::from(nom)].into_iter().find_map(|c| fichiers.iter().find(|f| Path::new(f.0) == c).map(|f| (c, f.1.clone()))).ok_or("absent".to_string());
                let (tout, f) = charge(Path::new(lieu), texte, &cherche).unwrap();
                let mut g = lecture::sommaire(&tout, &f).unwrap();
                lecture::types(&mut g).unwrap();
                for k in 0..g.sigs.len() { let (ge, a) = lecture::contrat(&g, k).unwrap(); g.sigs[k].params = a.tv[..a.params].to_vec(); g.sigs[k].generiques = ge; g.contrats.push(a) }
                let lieu_de = |k: usize| { let t = &tout[f[g.sigs[k].fichier].debut..f[g.sigs[k].fichier].fin]; fichiers.iter().filter(|f| f.1 == t).map(|f| f.0.to_string()).collect::<Vec<_>>() };
                for k in 0..g.sigs.len() { for v in lecture::corps(&g, k).unwrap_or_else(|e| panic!("{}\n{tout}", e.1)).appels { if v as usize != k {
                    let (a, b) = (lieu_de(v as usize), lieu_de(k)); assert!(a.len() == 1 && b.len() == 1);
                    vrai.insert([a[0].clone(), g.sigs[v as usize].nom.into(), b[0].clone(), g.sigs[k].nom.into()]);
                } } }
            }
            let mut dits = BTreeSet::new();
            for (i, lieu) in LIEUX.iter().enumerate() { for &d in &defs[i] {
                let nom = format!("{}.{}", lieu.trim_end_matches(".jnv").replace('/', "."), NOMS[d]);
                let t = sur(&fichiers.iter().map(|f| (f.0, &f.1[..])).collect::<Vec<_>>(), &[&nom]).0;
                // les programmes à relancer : ceux dont le `main` finit par appeler l'une des fonctions demandées
                let mut atteints: Vec<(&str, &str)> = LIEUX.iter().enumerate().filter(|(j, l)| defs[*j].contains(&d) && (*l == lieu || l.ends_with(&format!("/{lieu}")))).map(|(_, l)| (*l, NOMS[d])).collect();
                let mut i = 0;
                while i < atteints.len() { for v in &vrai { let qui = (&v[2][..], &v[3][..]); if (&v[0][..], &v[1][..]) == atteints[i] && !atteints.contains(&qui) { atteints.push(qui) } } i += 1 }
                let attendus: BTreeSet<&str> = atteints.iter().filter(|a| a.1 == "main").map(|a| a.0).collect();
                let dit = t.lines().find_map(|l| l.strip_prefix("À lancer avant et après, pour comparer le résultat : ")).unwrap_or("");
                assert_eq!(dit.split(", ").filter(|x| !x.is_empty()).collect::<BTreeSet<_>>(), attendus, "{nom}");
                let bloc = t.split("\n\n").find(|b| b.starts_with(&format!("{}, dans {lieu},", NOMS[d]))).unwrap_or_else(|| panic!("{nom}\n{t}"));
                for l in bloc.split("  appelée par :\n").nth(1).unwrap_or("").lines().take_while(|l| l.starts_with("    ")) { let mut m = l.trim().split(", "); let (q, ou) = (m.next().unwrap(), m.next().unwrap()); dits.insert([lieu.to_string(), NOMS[d].to_string(), ou.trim_start_matches("dans ").into(), q.into()]); }
            } }
            assert_eq!(dits, vrai); total += vrai.len();
        }
        assert!(total > 2000, "trop peu d'appels essayés : {total}");
    }
    #[test]
    fn impact_vrais_fichiers() {
        let d = std::env::temp_dir().join(format!("jenova_impact_{}", std::process::id()));
        let (projet, outil) = (d.join("projet"), d.join("outil")); // une bibliothèque rangée à côté de `jenova` compte aussi
        for x in ["projet/é/x", "projet/.cache", "projet/node_modules", "outil/biblio"] { std::fs::create_dir_all(d.join(x)).unwrap() }
        let ecrit = |n: &str, t: &[u8]| std::fs::write(d.join(n), t).unwrap();
        ecrit("projet/é/x/a.jnv", b"using biblio.b func f() { g() }"); ecrit("projet/.cache/a.jnv", b"func f() { }"); ecrit("projet/lis.txt", b"func f() { }"); ecrit("projet/binaire.jnv", &[0xFF, 0xFE]); ecrit("outil/biblio/b.jnv", b"func g() { }"); ecrit("outil/biblio/c.jnv", b"func f() { }");
        ecrit("projet/é/notes.md", b"rien\r\nsur f\r\n"); ecrit("projet/latin.txt", b"\xE9t\xE9 f"); ecrit("projet/image.png", b"PNG\0 f "); ecrit("projet/.cache/x.md", b"f"); ecrit("projet/node_modules/x.md", b"f"); ecrit("projet/gros.txt", " f\n".repeat(2_000_000).as_bytes());
        let r = [sur_disque(&projet, &outil, &["f"]), sur_disque(&projet, &outil, &["g"])];
        std::fs::remove_dir_all(&d).unwrap();
        assert!(r[0].1 && r[0].0.contains("f, dans é/x/a.jnv, ligne 1\n") && !r[0].0.contains("cache") && !r[0].0.contains("c.jnv"), "{}", r[0].0);
        assert!(r[0].0.contains("binaire.jnv : illisible"), "{}", r[0].0);
        assert!(r[0].0.contains("  cité aussi dans :\n    latin.txt, ligne 1\n    lis.txt, ligne 1\n    é/notes.md, ligne 2\n\n") && r[0].0.contains("gros.txt : trop gros"), "{}", r[0].0);
        assert!(r[1].1 && r[1].0.contains("biblio/b.jnv, ligne 1") && r[1].0.contains("    f, dans é/x/a.jnv, ligne 1 : ligne 1\n") && !r[1].0.contains("?"), "{}", r[1].0);
    }
}
