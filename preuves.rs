// Jénova, le prouveur : entiers mathématiques, sommes et produits de variables, divisions, contenu des `vec`, `all`.
// Il cherche une contradiction entre les faits connus et le contraire du but. S'il abandonne, il répond
// « pas prouvé » : il peut refuser un programme juste, jamais accepter une preuve fausse.
use std::{collections::{HashMap, HashSet}, hash::{BuildHasherDefault, Hasher}, rc::Rc};

pub type Lin = Vec<(u32, i128)>; // somme coef*atome triée par atome ; l'atome 0 est la constante 1
pub const INF: i128 = 1 << 120;
const GRAND: i128 = 1 << 100; // au-delà, un coefficient est abandonné
const RANG_MAX: u32 = 4; // `v[k - 1] <= v[k]` mène de k à k - 1, puis à k - 2, sans fin : on s'arrête là

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Def { // ce qu'un atome représente
    Libre(u32), Fois(Vec<u32>), Div(Lin, Lin),
    Lit(Lin, u32, Lin),          // contenu d'un `vec`, morceau d'élément, indice
    Range(Lin, Lin, Vec<Lin>),   // le même contenu où l'élément d'un indice est remplacé
    Rep(Vec<Lin>),               // le même élément partout
    Texte(String),
}
struct Atome { def: Rc<Def>, lo: i128, hi: i128, vars: u64 } // bornes toujours vraies ; filtre des atomes cités, lui compris

#[derive(Clone, PartialEq, Debug)]
pub enum F { Le(Lin), Zero(Lin), Et(Vec<F>), Ou(Vec<F>), Tous(u32, Box<F>), Existe(u32, Box<F>), Inconnu } // Le(l) : l <= 0

pub fn cst(k: i128) -> Lin { if k == 0 { vec![] } else { vec![(0, k)] } }
pub fn fixe(l: &Lin) -> Option<i128> { match l[..] { [] => Some(0), [(0, k)] => Some(k), _ => None } }
pub fn comb(a: &[(u32, i128)], ka: i128, b: &[(u32, i128)], kb: i128) -> Option<Lin> { // a*ka + b*kb
    let (mut r, mut i, mut j) = (Vec::with_capacity(a.len() + b.len()), 0, 0);
    while i < a.len() || j < b.len() {
        let (x, y) = (a.get(i).map_or(u32::MAX, |t| t.0), b.get(j).map_or(u32::MAX, |t| t.0));
        let (z, mut c) = (x.min(y), 0i128);
        if x == z { c = a[i].1.checked_mul(ka)?; i += 1 }
        if y == z { c = c.checked_add(b[j].1.checked_mul(kb)?)?; j += 1 }
        if !(-GRAND..=GRAND).contains(&c) { return None }
        if c != 0 { r.push((z, c)) }
    }
    Some(r)
}
fn plus_un(l: Option<Lin>) -> Option<Lin> { comb(&l?, 1, &[(0, 1)], 1) }
pub fn le(a: &Lin, b: &Lin) -> F { comb(a, 1, b, -1).map_or(F::Inconnu, F::Le) }
pub fn lt(a: &Lin, b: &Lin) -> F { plus_un(comb(a, 1, b, -1)).map_or(F::Inconnu, F::Le) }
pub fn eq(a: &Lin, b: &Lin) -> F { comb(a, 1, b, -1).map_or(F::Inconnu, F::Zero) }
pub fn vrai(b: bool) -> F { if b { F::Et(vec![]) } else { F::Ou(vec![]) } }
pub fn non(f: &F) -> F {
    match f {
        F::Le(l) => comb(&[(0, 1)], 1, l, -1).map_or(F::Inconnu, F::Le),
        F::Zero(l) => F::Ou(vec![plus_un(Some(l.clone())).map_or(F::Inconnu, F::Le), non(&F::Le(l.clone()))]),
        F::Et(v) => F::Ou(v.iter().map(non).collect()), F::Ou(v) => F::Et(v.iter().map(non).collect()),
        F::Tous(k, f) => F::Existe(*k, Box::new(non(f))), F::Existe(k, f) => F::Tous(*k, Box::new(non(f))), F::Inconnu => F::Inconnu,
    }
}
pub fn ssi(a: &F, b: &F) -> F { F::Ou(vec![F::Et(vec![a.clone(), b.clone()]), F::Et(vec![non(a), non(b)])]) }

#[derive(Default)]
struct Hache(u64); // hachage rapide : les clés viennent de nous, pas d'un inconnu
impl Hasher for Hache {
    fn write(&mut self, b: &[u8]) { for c in b.chunks(8) { let mut x = [0; 8]; x[..c.len()].copy_from_slice(c); self.write_u64(u64::from_le_bytes(x)) } }
    fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95) }
    fn write_u32(&mut self, x: u32) { self.write_u64(x as u64) }
    fn write_usize(&mut self, x: usize) { self.write_u64(x as u64) }
    fn write_i128(&mut self, x: i128) { self.write_u64(x as u64); self.write_u64((x >> 64) as u64) }
    fn finish(&self) -> u64 { self.0 }
}

type B = (i128, i128); // bornes
fn borne(x: i128) -> i128 { x.clamp(-INF, INF) }
fn prod(a: B, b: B) -> B {
    let m = |x: i128, y: i128| x.checked_mul(y).map_or(if (x < 0) == (y < 0) { INF } else { -INF }, borne);
    let v = [m(a.0, b.0), m(a.0, b.1), m(a.1, b.0), m(a.1, b.1)];
    (*v.iter().min().unwrap(), *v.iter().max().unwrap())
}

#[derive(Clone, Default)]
struct Monde { les: Vec<Lin>, ous: Vec<Vec<F>>, tous: Vec<(u32, F)>, cible: HashSet<u32>, vus: HashSet<(u32, Lin)>, tours: u32, nommes: u32, subs: Vec<(u32, Lin)>, rang: HashMap<u32, u32> } // subs : atomes déjà remplacés, dans l'ordre ; rang : combien de `all` à la suite ont fait naître une case

pub struct Termes { at: Vec<Atome>, memo: HashMap<Rc<Def>, u32, BuildHasherDefault<Hache>>, cour: Vec<B>, touches: Vec<u32> }
impl Termes {
    pub fn neufs() -> Self { let mut t = Termes { at: vec![], memo: HashMap::default(), cour: vec![], touches: vec![] }; t.atome(Def::Libre(0), 1, 1); t.at[0].vars = 0; t }
    pub fn nombre(&self) -> u32 { self.at.len() as u32 }
    fn atome(&mut self, d: Def, lo: i128, hi: i128) -> u32 {
        if let Some(&a) = self.memo.get(&d) { return a }
        let (a, m) = (self.at.len() as u32, |l: &Lin| self.masque(l));
        let vars = 1 << (a % 64) | match &d {
            Def::Libre(_) | Def::Texte(_) => 0, Def::Fois(v) => v.iter().fold(0, |s, &x| s | self.at[x as usize].vars), Def::Div(x, y) | Def::Lit(x, _, y) => m(x) | m(y),
            Def::Range(x, y, v) => v.iter().fold(m(x) | m(y), |s, l| s | m(l)), Def::Rep(v) => v.iter().fold(0, |s, l| s | m(l)),
        };
        let def = Rc::new(d);
        self.at.push(Atome { def: def.clone(), lo, hi, vars }); self.cour.push((lo, hi)); self.memo.insert(def, a); a
    }
    fn oublie(&mut self, n: usize) { // les atomes nés pendant une preuve ne servent qu'à elle
        self.touches.clear();
        for a in self.at.drain(n..) { self.memo.remove(&a.def); }
        self.cour.truncate(n);
        for (c, a) in self.cour.iter_mut().zip(&self.at) { *c = (a.lo, a.hi) }
    }
    fn masque(&self, l: &Lin) -> u64 { l.iter().fold(0, |m, t| m | self.at[t.0 as usize].vars) }
    pub fn libre(&mut self, lo: i128, hi: i128) -> Lin { let n = self.at.len() as u32; vec![(self.atome(Def::Libre(n), lo, hi), 1)] }
    pub fn texte(&mut self, t: &str) -> Lin { vec![(self.atome(Def::Texte(t.into()), -INF, INF), 1)] }
    pub fn rep(&mut self, v: Vec<Lin>) -> Lin { vec![(self.atome(Def::Rep(v), -INF, INF), 1)] }
    pub fn range(&mut self, base: &Lin, i: &Lin, v: Vec<Lin>) -> Lin {
        let mut b = base.clone();
        if let [(a, 1)] = b[..] { if let Def::Range(c, j, _) = &*self.at[a as usize].def { if j == i { b = c.clone() } } }
        vec![(self.atome(Def::Range(b, i.clone(), v), -INF, INF), 1)]
    }
    pub fn lit(&mut self, id: &Lin, m: u32, i: &Lin, lo: i128, hi: i128) -> Lin {
        let mut id = id.clone();
        while let [(a, 1)] = id[..] {
            id = match &*self.at[a as usize].def {
                Def::Rep(v) => return v[m as usize].clone(),
                Def::Range(b, j, v) => match comb(i, 1, j, -1).as_ref().and_then(fixe) { Some(0) => return v[m as usize].clone(), Some(_) => b.clone(), None => break },
                _ => break,
            }
        }
        vec![(self.atome(Def::Lit(id, m, i.clone()), lo, hi), 1)]
    }
    pub fn fois(&mut self, a: &Lin, b: &Lin) -> Option<Lin> { // produit développé : (a+b)*(a+b) et a*a+2*a*b+b*b sont la même chose
        if let Some(k) = fixe(a) { return comb(b, k, &[], 0) }
        if let Some(k) = fixe(b) { return comb(a, k, &[], 0) }
        if a.len() * b.len() > 64 { return None }
        let mut r = vec![];
        for &(x, c) in a { for &(y, d) in b {
            let t = if x == 0 { y } else if y == 0 { x } else {
                let mut v: Vec<u32> = [x, y].iter().flat_map(|&z| match &*self.at[z as usize].def { Def::Fois(v) => v.clone(), _ => vec![z] }).collect();
                if v.len() > 4 { return None }
                v.sort();
                let (lo, hi) = self.produit(&v, |t, x| (t.at[x].lo, t.at[x].hi)); self.atome(Def::Fois(v), lo, hi)
            };
            r = comb(&r, 1, &[(t, c.checked_mul(d)?)], 1)?;
        } }
        Some(r)
    }
    fn produit(&self, v: &[u32], b: impl Fn(&Self, usize) -> B) -> B {
        let mut r = v.iter().fold((1, 1), |r, &x| prod(r, b(self, x as usize)));
        if v.chunks(2).all(|c| c.len() == 2 && c[0] == c[1]) { r.0 = r.0.max(0) } // un carré
        r
    }
    pub fn div(&mut self, x: &Lin, y: &Lin) -> Lin { // quotient tronqué vers zéro
        match (fixe(x), fixe(y)) {
            (Some(a), Some(b)) if b != 0 => return cst(a / b), (_, Some(1)) => return x.clone(),
            (_, Some(k)) if k != 0 && x.iter().all(|t| t.1 % k == 0) => return x.iter().map(|t| (t.0, t.1 / k)).collect(), _ => {}
        }
        vec![(self.atome(Def::Div(x.clone(), y.clone()), -INF, INF), 1)]
    }

    // ── Remplacer un atome par une somme, jusque dans la définition des autres ──
    fn remplace(&mut self, l: &Lin, x: u32, d: &Lin) -> Option<Lin> {
        let bit = 1 << (x % 64);
        if self.masque(l) & bit == 0 { return Some(l.clone()) }
        let mut r = vec![];
        for &(a, c) in l { let v = if a == x { d.clone() } else if self.at[a as usize].vars & bit == 0 { vec![(a, 1)] } else { self.refait(a, x, d)? }; r = comb(&r, 1, &v, c)? }
        Some(r)
    }
    fn refait(&mut self, a: u32, x: u32, d: &Lin) -> Option<Lin> {
        let (def, lo, hi) = (self.at[a as usize].def.clone(), self.at[a as usize].lo, self.at[a as usize].hi);
        Some(match &*def {
            Def::Libre(_) | Def::Texte(_) => vec![(a, 1)],
            Def::Fois(v) => { let mut r = cst(1); for &y in v { let y = self.remplace(&vec![(y, 1)], x, d)?; r = self.fois(&r, &y)? } r }
            Def::Div(p, q) => { let (p, q) = (self.remplace(p, x, d)?, self.remplace(q, x, d)?); self.div(&p, &q) }
            Def::Lit(id, m, i) => { let (id, i) = (self.remplace(id, x, d)?, self.remplace(i, x, d)?); self.lit(&id, *m, &i, lo, hi) }
            Def::Range(b, i, v) => { let (b, i) = (self.remplace(b, x, d)?, self.remplace(i, x, d)?); let v = v.iter().map(|l| self.remplace(l, x, d)).collect::<Option<_>>()?; self.range(&b, &i, v) }
            Def::Rep(v) => { let v = v.iter().map(|l| self.remplace(l, x, d)).collect::<Option<_>>()?; self.rep(v) }
        })
    }
    fn remplace_f(&mut self, f: &F, x: u32, d: &Lin) -> F {
        match f {
            F::Le(l) => self.remplace(l, x, d).map_or(F::Inconnu, F::Le), F::Zero(l) => self.remplace(l, x, d).map_or(F::Inconnu, F::Zero),
            F::Et(v) => F::Et(v.iter().map(|f| self.remplace_f(f, x, d)).collect()), F::Ou(v) => F::Ou(v.iter().map(|f| self.remplace_f(f, x, d)).collect()),
            F::Tous(k, f) => F::Tous(*k, Box::new(self.remplace_f(f, x, d))), F::Existe(k, f) => F::Existe(*k, Box::new(self.remplace_f(f, x, d))), F::Inconnu => F::Inconnu,
        }
    }
    fn masque_f(&self, f: &F) -> u64 { match f { F::Le(l) | F::Zero(l) => self.masque(l), F::Et(v) | F::Ou(v) => v.iter().fold(0, |m, f| m | self.masque_f(f)), F::Tous(_, f) | F::Existe(_, f) => self.masque_f(f), F::Inconnu => 0 } }
    fn atomes(&self, l: &Lin, vus: &mut HashSet<u32>) { // tous les atomes dont l dépend
        for &(a, _) in l {
            if a == 0 || !vus.insert(a) { continue }
            match &*self.at[a as usize].def {
                Def::Libre(_) | Def::Texte(_) => {} Def::Fois(v) => for &y in v { self.atomes(&vec![(y, 1)], vus) }, Def::Div(p, q) | Def::Lit(p, _, q) => { self.atomes(p, vus); self.atomes(q, vus) }
                Def::Range(p, q, v) => { self.atomes(p, vus); self.atomes(q, vus); for l in v { self.atomes(l, vus) } } Def::Rep(v) => for l in v { self.atomes(l, vus) },
            }
        }
    }
    fn atomes_f(&self, f: &F, vus: &mut HashSet<u32>) {
        match f { F::Le(l) | F::Zero(l) => self.atomes(l, vus), F::Et(v) | F::Ou(v) => for f in v { self.atomes_f(f, vus) }, F::Tous(_, f) | F::Existe(_, f) => self.atomes_f(f, vus), F::Inconnu => {} }
    }
    fn cite(&self, a: u32, x: u32) -> bool { // l'atome x entre-t-il dans la définition de a ?
        let l = |l: &Lin| l.iter().any(|t| self.cite(t.0, x));
        a == x || self.at[a as usize].vars >> (x % 64) & 1 == 1 && match &*self.at[a as usize].def {
            Def::Libre(_) | Def::Texte(_) => false, Def::Fois(v) => v.iter().any(|&y| self.cite(y, x)), Def::Div(p, q) | Def::Lit(p, _, q) => l(p) || l(q),
            Def::Range(p, q, v) => l(p) || l(q) || v.iter().any(l), Def::Rep(v) => v.iter().any(l),
        }
    }
    fn oriente(&self, l: &Lin) -> Option<(u32, Lin)> { // l == 0 donne x = d, où x est le plus récent des atomes libres possibles
        let &(x, c) = l.iter().rev().find(|&&(x, c)| x != 0 && c.abs() == 1 && matches!(*self.at[x as usize].def, Def::Libre(_)) && !l.iter().any(|&(a, _)| a != x && self.cite(a, x)))?;
        Some((x, l.iter().filter(|t| t.0 != x).map(|&(a, k)| (a, -k * c)).collect()))
    }

    fn nomme(&mut self, l: &Lin, m: &mut Monde, neufs: &mut Vec<F>) -> Option<(u32, Lin)> { // x == 2*(x/2) : nommer q le quotient, puis x devient 2*q
        let &(x, c) = l.iter().rev().find(|&&(x, c)| x != 0 && c.abs() == 1 && matches!(*self.at[x as usize].def, Def::Libre(_)) && l.iter().all(|&(a, _)| a == x || !self.cite(a, x) || matches!(*self.at[a as usize].def, Def::Div(..))))?;
        if m.nommes >= 6 { return None }
        m.nommes += 1;
        let (mut d, mut q) = (vec![], vec![]);
        for &(a, k) in l { if a != x {
            let y = if self.cite(a, x) { let y = self.libre(-INF, INF); q.push((a, y.clone())); y } else { vec![(a, 1)] };
            d = comb(&d, 1, &y, -k * c)?;
        } }
        for (a, y) in q { neufs.push(self.refait(a, x, &d).map_or(F::Inconnu, |v| eq(&y, &v))) }
        Some((x, d))
    }

    // ── Bornes de chaque atome, resserrées par les faits ──
    fn etendue(&self, l: &Lin) -> B {
        l.iter().fold((0, 0), |r, &(a, c)| { let (lo, hi) = prod(self.cour[a as usize], (c, c)); (if r.0 <= -INF || lo <= -INF { -INF } else { borne(r.0 + lo) }, if r.1 >= INF || hi >= INF { INF } else { borne(r.1 + hi) }) })
    }
    fn touche(&mut self, a: u32) {
        if self.touches.contains(&a) { return }
        self.cour[a as usize] = (self.at[a as usize].lo, self.at[a as usize].hi); self.touches.push(a);
        if let Def::Fois(v) = &*self.at[a as usize].def.clone() { for &x in v { self.touche(x) } }
    }
    fn intervalles(&mut self, les: &[Lin]) -> bool { // vrai : contradiction
        for a in std::mem::take(&mut self.touches) { self.cour[a as usize] = (self.at[a as usize].lo, self.at[a as usize].hi) }
        for l in les { for &(a, _) in l { if a != 0 { self.touche(a) } } }
        for _ in 0..4 {
            let mut change = false;
            for &a in &self.touches {
                if let Def::Fois(v) = &*self.at[a as usize].def {
                    let (p, c) = (self.produit(v, |t, x| t.cour[x]), self.cour[a as usize]);
                    let n = (c.0.max(p.0), c.1.min(p.1));
                    if n.0 > n.1 { return true }
                    if n != c { self.cour[a as usize] = n; change = true }
                }
            }
            for l in les {
                let (mut s, mut infinis) = (0i128, 0); // plus petite valeur de la somme
                for &(a, c) in l { let m = prod(self.cour[a as usize], (c, c)).0; if m <= -INF { infinis += 1 } else { s = borne(s + m) } }
                if infinis == 0 && s > 0 { return true }
                if infinis > 1 || s.abs() >= INF { continue }
                for &(a, c) in l {
                    if a == 0 { continue }
                    let ((lo, hi), m) = (self.cour[a as usize], prod(self.cour[a as usize], (c, c)).0);
                    if infinis == 1 && m > -INF { continue }
                    let b = -(if m <= -INF { s } else { s - m }); // c*x <= b
                    let n = if c > 0 { (lo, hi.min(b.div_euclid(c))) } else { (lo.max(-b.div_euclid(-c)), hi) };
                    if n.0 > n.1 { return true }
                    if n != (lo, hi) { self.cour[a as usize] = n; change = true }
                }
            }
            if !change { break }
        }
        false
    }
    fn juge(&self, f: &F) -> Option<bool> { // ce que les bornes seules permettent d'affirmer
        match f {
            F::Le(l) => { let (lo, hi) = self.etendue(l); if hi <= 0 { Some(true) } else if lo > 0 { Some(false) } else { None } }
            F::Zero(l) => { let (lo, hi) = self.etendue(l); if lo > 0 || hi < 0 { Some(false) } else if (lo, hi) == (0, 0) { Some(true) } else { None } }
            F::Et(v) => { let mut r = Some(true); for f in v { match self.juge(f) { Some(false) => return Some(false), None => r = None, _ => {} } } r }
            F::Ou(v) => { let mut r = Some(false); for f in v { match self.juge(f) { Some(true) => return Some(true), None => r = None, _ => {} } } r }
            _ => None,
        }
    }

    // ── Recherche d'une contradiction ──
    pub fn prouve(&mut self, faits: &[F], but: &F) -> bool {
        let n = self.at.len();
        let mut m = Monde::default();
        self.atomes_f(but, &mut m.cible);
        let r = self.ajoute(&mut m, faits.to_vec()) || {
            let mut essence = 1500;
            let cas = match non(but) { F::Ou(v) => v, f => vec![f] };
            cas.into_iter().all(|c| self.absurde(m.clone(), vec![c], &mut essence))
        };
        self.oublie(n); r
    }
    fn absurde(&mut self, mut m: Monde, neufs: Vec<F>, essence: &mut u32) -> bool {
        if *essence == 0 { return false }
        *essence -= 1;
        if self.ajoute(&mut m, neufs) || self.elimine(&m.les, &self.touches) { return true }
        loop {
            while m.tours < 40 && *essence > 0 { // les tours comptent aussi : une preuve abandonnée doit l'être vite
                *essence -= 1;
                let (l, n) = (self.lemmes(&mut m), m.les.len());
                if l.is_empty() { break }
                m.tours += 1;
                if self.ajoute(&mut m, l) || (m.les.len() != n && self.elimine(&m.les, &self.touches)) { return true }
            }
            // Avant de se diviser : un « ou » dont un cas est déjà acquis n'apprend rien, et un cas que les inégalités
            // contredisent disparaît. S'il n'en reste qu'un, il est sûr, et peut mener plus loin.
            let mut surs = vec![];
            for mut v in std::mem::take(&mut m.ous) {
                if v.iter().any(|f| matches!(f, F::Le(_)) && self.contredit(&m.les, &non(f))) { continue }
                v.retain(|f| !self.contredit(&m.les, f));
                match v.len() { 0 => return true, 1 => surs.extend(v), _ => m.ous.push(v) }
            }
            if surs.is_empty() { break }
            if self.ajoute(&mut m, surs) || self.elimine(&m.les, &self.touches) { return true }
        }
        let proche = |v: &Vec<F>| { let mut a = HashSet::new(); for f in v { self.atomes_f(f, &mut a) } let c = a.iter().filter(|a| m.cible.contains(a)).count(); (1000 * v.len()).checked_div(c).unwrap_or(usize::MAX) }; // d'abord les cas qui parlent du but
        let Some(i) = (0..m.ous.len()).min_by_key(|&i| proche(&m.ous[i])) else { return false };
        let cas = m.ous.swap_remove(i);
        cas.into_iter().all(|c| self.absurde(m.clone(), vec![c], essence))
    }
    // Les faits se contredisent-ils avec f ? Eux seuls ne le font pas : seuls comptent donc ceux que des atomes relient à f.
    fn contredit(&mut self, les: &[Lin], f: &F) -> bool {
        fn plat(f: &F, r: &mut Vec<Lin>) { match f { F::Le(l) => r.push(l.clone()), F::Zero(l) => r.extend([l.clone(), l.iter().map(|t| (t.0, -t.1)).collect()]), F::Et(v) => for f in v { plat(f, r) }, _ => {} } }
        let (mut lies, mut atomes, mut n, mut reste) = (vec![], vec![], 0, les.iter().collect::<Vec<_>>());
        plat(f, &mut lies);
        while n < lies.len() {
            for &(a, _) in &lies[n].clone() { if a != 0 && !atomes.contains(&a) {
                atomes.push(a); self.touche(a);
                reste.retain(|l| { let lie = l.iter().any(|t| t.0 == a); if lie { lies.push(l.to_vec()) } !lie });
            } }
            n += 1;
        }
        n > 0 && self.elimine(&lies, &atomes)
    }
    // Range de nouveaux faits : égalités remplacées partout, « ou » tranchés par les bornes. Vrai si une contradiction apparaît.
    fn ajoute(&mut self, m: &mut Monde, mut neufs: Vec<F>) -> bool {
        let mut egal: Vec<Lin> = vec![];
        for f in &mut neufs { for (x, d) in &m.subs { if self.masque_f(f) >> (x % 64) & 1 == 1 { *f = self.remplace_f(f, *x, d) } } }
        loop {
            while let Some(f) = neufs.pop() {
                match f {
                    F::Le(l) => match fixe(&l) { Some(k) => if k > 0 { return true }, None => if !m.les.contains(&l) { m.les.push(l) } },
                    F::Zero(l) => match fixe(&l) { Some(k) => if k != 0 { return true }, None => egal.push(l) },
                    F::Et(v) => neufs.extend(v),
                    F::Ou(v) => { if v.is_empty() { return true } m.ous.push(v) }
                    F::Tous(k, f) => m.tous.push((k, *f)),
                    F::Existe(k, f) => { let c = self.libre(-INF, INF); neufs.push(self.remplace_f(&f, k, &c)) }
                    F::Inconnu => {}
                }
            }
            if let Some(l) = egal.pop() {
                let Some((x, d)) = self.oriente(&l).or_else(|| self.nomme(&l, m, &mut neufs)) else { neufs.push(F::Le(l.iter().map(|t| (t.0, -t.1)).collect())); neufs.push(F::Le(l)); continue };
                let (bit, a) = (1u64 << (x % 64), &self.at[x as usize]);
                if m.cible.contains(&x) { self.atomes(&d, &mut m.cible) }
                if a.lo > -INF { neufs.push(le(&cst(a.lo), &d)) } // x disparaît, pas ce qu'on savait de ses bornes
                if a.hi < INF { neufs.push(le(&d, &cst(a.hi))) }
                for l in std::mem::take(&mut egal) { neufs.push(self.remplace(&l, x, &d).map_or(F::Inconnu, F::Zero)) }
                for l in std::mem::take(&mut m.les) { if self.masque(&l) & bit == 0 { m.les.push(l) } else { neufs.push(self.remplace(&l, x, &d).map_or(F::Inconnu, F::Le)) } }
                for v in &mut m.ous { for f in v { if self.masque_f(f) & bit != 0 { *f = self.remplace_f(f, x, &d) } } }
                for (_, f) in &mut m.tous { if self.masque_f(f) & bit != 0 { *f = self.remplace_f(f, x, &d) } }
                m.subs.push((x, d)); continue;
            }
            if self.intervalles(&m.les) { return true }
            for v in std::mem::take(&mut m.ous) {
                let mut reste = vec![];
                let mut sur = false;
                for f in v { match self.juge(&f) { Some(true) => { sur = true; break } Some(false) => {} None => reste.push(f) } }
                if sur { continue }
                match reste.len() { 0 => return true, 1 => neufs.extend(reste), _ => m.ous.push(reste) }
            }
            if neufs.is_empty() && !(m.ous.is_empty() && m.tous.is_empty() && m.les.iter().flatten().all(|t| matches!(*self.at[t.0 as usize].def, Def::Libre(_)))) {
                // a <= b et b <= a : une égalité cachée, utile aux produits et aux indices
                let mut par: HashMap<&[(u32, i128)], i128, BuildHasherDefault<Hache>> = HashMap::default();
                let coupe = |l: &Lin| if l[0].0 == 0 { (1, l[0].1) } else { (0, 0) };
                for l in &m.les { let (d, k) = coupe(l); let e = par.entry(&l[d..]).or_insert(k); *e = k.max(*e) }
                for l in &m.les {
                    let (d, k) = coupe(l);
                    let moins: Lin = l[d..].iter().map(|t| (t.0, -t.1)).collect();
                    if par.get(&moins[..]) == Some(&-k) && self.oriente(l).is_some() { egal.push(l.clone()); break }
                }
            }
            if neufs.is_empty() && egal.is_empty() { return false }
        }
    }
    // Fourier-Motzkin : éliminer les atomes un à un, avec arrondi entier (2x <= 1 devient x <= 0).
    fn elimine(&self, les: &[Lin], atomes: &[u32]) -> bool { // atomes : ceux dont les bornes comptent
        fn pgcd(a: i128, b: i128) -> i128 { if b == 0 { a } else { pgcd(b, a % b) } }
        let mut lignes: Vec<(Lin, i128)> = vec![];
        let ajoute = |mut l: Lin, v: &mut Vec<(Lin, i128)>| -> bool { // vrai : contradiction
            let k = if l.first().is_some_and(|t| t.0 == 0) { l.remove(0).1 } else { 0 };
            let g = l.iter().fold(0, |g, t| pgcd(g, t.1)).abs();
            if g == 0 { return k > 0 }
            for t in &mut l { t.1 /= g }
            v.push((l, -(-k).div_euclid(g))); false
        };
        for l in les { if ajoute(l.clone(), &mut lignes) { return true } }
        for &a in atomes { let (lo, hi) = self.cour[a as usize]; if lo > -INF { ajoute(vec![(0, lo), (a, -1)], &mut lignes); } if hi < INF { ajoute(vec![(0, -hi), (a, 1)], &mut lignes); } }
        let mut signes: Vec<(u32, u32, u32)> = vec![];
        loop {
            lignes.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1))); lignes.dedup_by(|b, a| a.0 == b.0);
            signes.clear();
            for (l, _) in &lignes { for &(x, c) in l { let i = signes.iter().position(|s| s.0 == x).unwrap_or_else(|| { signes.push((x, 0, 0)); signes.len() - 1 }); if c > 0 { signes[i].1 += 1 } else { signes[i].2 += 1 } } }
            let Some(&(x, p, q)) = signes.iter().min_by_key(|s| s.1 * s.2) else { return false };
            if p * q > 400 || lignes.len() > 500 { return false }
            let (mut plus, mut moins, mut reste) = (vec![], vec![], vec![]);
            for (l, k) in lignes.drain(..) { match l.iter().find(|t| t.0 == x).map(|t| t.1) { None => reste.push((l, k)), Some(c) if c > 0 => plus.push((l, k, c)), Some(c) => moins.push((l, k, -c)) } }
            for (a, ka, ca) in &plus { for (b, kb, cb) in &moins {
                let Some(mut l) = comb(a, *cb, b, *ca) else { continue }; // une conséquence de moins : sans danger
                let Some(k) = ka.checked_mul(*cb).and_then(|x| x.checked_add(kb.checked_mul(*ca)?)) else { continue };
                if k != 0 { l.insert(0, (0, k)) }
                if ajoute(l, &mut reste) { return true }
            } }
            lignes = reste;
        }
    }
    // Faits vrais par définition, ajoutés seulement quand les précédents n'ont pas suffi.
    fn lemmes(&mut self, m: &mut Monde) -> Vec<F> {
        let (mut r, mut lits, mut fois, mut vus) = (vec![], vec![], vec![], HashSet::new());
        let mut a_voir: Vec<u32> = m.les.iter().flatten().map(|t| t.0).collect();
        while let Some(a) = a_voir.pop() {
            if a == 0 || !vus.insert(a) { continue }
            match &*self.at[a as usize].def {
                Def::Lit(id, _, i) => { lits.push(a); a_voir.extend(id.iter().chain(i).map(|t| t.0)) }
                Def::Fois(v) => { fois.push(a); a_voir.extend(v) }
                Def::Div(p, q) => a_voir.extend(p.iter().chain(q).map(|t| t.0)), _ => {}
            }
        }
        lits.sort(); fois.sort();
        let lu = |t: &Self, a: u32| { let Def::Lit(id, m, i) = &*t.at[a as usize].def else { unreachable!() }; (id.clone(), *m, i.clone()) };
        for (n, &a) in lits.iter().enumerate() {
            let ((id, e, i), s) = (lu(self, a), vec![(a, 1)]);
            // une case d'un contenu modifié : soit la case écrite, soit une autre, inchangée
            let def = if let [(x, 1)] = id[..] { Some(self.at[x as usize].def.clone()) } else { None };
            if let Some(Def::Range(b, j, v)) = def.as_deref() {
                if m.vus.insert((0, s.clone())) {
                    let (lo, hi) = (self.at[a as usize].lo, self.at[a as usize].hi);
                    let autre = eq(&s, &self.lit(b, e, &i, lo, hi));
                    r.push(F::Ou(vec![F::Et(vec![eq(&i, j), eq(&s, &v[e as usize])]), F::Et(vec![lt(&i, j), autre.clone()]), F::Et(vec![lt(j, &i), autre])]));
                }
            }
            // deux cases du même contenu : indices égaux, valeurs égales
            for &b in lits[..n].iter().rev().take(12) {
                let (id2, e2, j) = lu(self, b);
                if id != id2 || e != e2 || comb(&i, 1, &j, -1).as_ref().and_then(fixe).is_some() || !m.vus.insert((b, s.clone())) { continue }
                r.push(F::Ou(vec![lt(&i, &j), lt(&j, &i), eq(&s, &vec![(b, 1)])]));
            }
        }
        // `all k` : appliqué à chaque case citée ailleurs
        for q in 0..m.tous.len() {
            let ((k, f), mut motifs) = (m.tous[q].clone(), vec![]);
            self.motifs(&f, k, &mut motifs);
            let mut ks: Vec<(Lin, u32)> = vec![];
            for (id, e, i) in &motifs {
                let c = i.iter().find(|t| t.0 == k).unwrap().1;
                for &a in &lits { let (g, (id2, e2, j)) = (m.rang.get(&a).map_or(0, |g| *g), lu(self, a)); if g < RANG_MAX && *id == id2 && *e == e2 { if let Some(l) = comb(&j, c, i, -c) { let mut l = l; if let Some(p) = l.iter().position(|t| t.0 == k) { l.remove(p); } if !ks.iter().any(|x| x.0 == l) { ks.push((l, g)) } } } }
            }
            for (t, g) in ks.into_iter().take(24) { if m.vus.insert((u32::MAX - q as u32, t.clone())) {
                let (f, mut cites) = (self.remplace_f(&f, k, &t), HashSet::new());
                self.atomes_f(&f, &mut cites);
                for a in cites { if matches!(*self.at[a as usize].def, Def::Lit(..)) && lits.binary_search(&a).is_err() { m.rang.entry(a).or_insert(g + 1); } }
                r.push(f);
            } }
        }
        // produits : le produit de deux quantités positives est positif, si cela ne crée pas de nouveau produit
        if !fois.is_empty() {
            let simple = |l: &Lin, t: &Self| l.len() <= 4 && l.iter().all(|x| !matches!(*t.at[x.0 as usize].def, Def::Fois(_)));
            let signes = |x: u32, t: &Self| {
                let mut v: Vec<Lin> = m.les.iter().filter(|l| l.iter().any(|t| t.0 == x) && simple(l, t)).take(10).cloned().collect();
                let (lo, hi) = t.cour[x as usize];
                if lo > -GRAND { v.push(comb(&cst(lo), 1, &[(x, 1)], -1).unwrap()) } if hi < GRAND { v.push(comb(&[(x, 1)], 1, &cst(hi), -1).unwrap()) } v
            };
            for &a in &fois {
                let Def::Fois(v) = &*self.at[a as usize].def.clone() else { unreachable!() };
                let [x, y] = v[..] else { continue };
                let mut neufs = vec![];
                if x == y { for k in [0, 1, -1] { neufs.extend(comb(&[(x, k)], (k != 0) as i128, &[(a, 1)], -1)) } }
                let (p, q) = (signes(x, self), signes(y, self));
                for p in &p { for q in &q { if let Some(l) = self.fois(p, q) { neufs.push(l.iter().map(|t| (t.0, -t.1)).collect()) } } }
                for l in neufs { if l.iter().all(|t| !matches!(*self.at[t.0 as usize].def, Def::Fois(_)) || fois.contains(&t.0)) && fixe(&l).is_none() && m.vus.insert((u32::MAX / 2, l.clone())) { r.push(F::Le(l)) } }
            }
        }
        r
    }
    fn motifs(&self, f: &F, k: u32, r: &mut Vec<(Lin, u32, Lin)>) { // cases lues à un indice qui suit k, comme v[k] ou v[k + 1]
        match f {
            F::Le(l) | F::Zero(l) => for t in l { self.motifs_a(t.0, k, r) }, F::Et(v) | F::Ou(v) => for f in v { self.motifs(f, k, r) }, F::Tous(_, f) | F::Existe(_, f) => self.motifs(f, k, r), F::Inconnu => {}
        }
    }
    fn motifs_a(&self, a: u32, k: u32, r: &mut Vec<(Lin, u32, Lin)>) {
        if !self.cite(a, k) || a == k { return }
        match &*self.at[a as usize].def {
            Def::Lit(id, m, i) => {
                let pur = i.iter().all(|t| if t.0 == k { t.1.abs() == 1 } else { !self.cite(t.0, k) }) && i.iter().any(|t| t.0 == k);
                let x = (id.clone(), *m, i.clone());
                if pur && !id.iter().any(|t| self.cite(t.0, k)) && !r.contains(&x) { r.push(x) }
                for t in id.iter().chain(i) { self.motifs_a(t.0, k, r) }
            }
            Def::Fois(v) => for &x in v { self.motifs_a(x, k, r) }, Def::Div(p, q) => for t in p.iter().chain(q) { self.motifs_a(t.0, k, r) }, _ => {}
        }
    }
}
