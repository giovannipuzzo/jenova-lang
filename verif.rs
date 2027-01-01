// Jénova, le vérificateur : possession, emprunts, durées de vie, contrats, terminaison et débordements.
// Il exécute chaque fonction une fois, sur des valeurs symboliques, et exige une preuve partout où un programme pourrait échouer.
use crate::lecture::*;
use crate::preuves::*;

const MIN: i128 = i64::MIN as i128;
const MAX: i128 = i64::MAX as i128;
pub const LONGUEUR_MAX: i128 = 1 << 40; // imposée aussi à l'exécution : un `vec` plus grand arrête le programme

// Valeur symbolique. Mut(courante, finale) : la valeur finale est « prophétisée » à l'emprunt et révélée à
// l'expiration, ce qui rend à l'emprunteur d'origine une valeur exacte. Seq : longueur et contenu.
#[derive(Clone, PartialEq, Debug)]
pub enum V { Rien, Int(Lin), Quelconque(Lin), Bool(F), Seq(Lin, Lin), Ptr(Box<V>), Mut(Box<V>, Box<V>), Struct(Vec<V>) }
type Pret = (u32, bool, bool); // (variable prêtée, exclusif ?, pris à travers une référence ?)
#[derive(Clone)]
struct Var { v: V, prets: Vec<Pret>, vivante: bool }
#[derive(Clone)]
struct Env { vars: Vec<Var>, faits: Vec<F>, mort: bool } // mort : après un `ret`
struct R { v: V, prets: Vec<Pret> }
#[derive(Clone, Debug)]
enum P { Deref, Cell(T), Champ(usize), Case(Lin, T), Octet(Lin) }
struct Pl { x: usize, pas: Vec<P>, t: T, via: bool }
struct Fantome { vals: Vec<V>, old: Vec<V>, post: bool, d: Vec<T>, ici: bool } // contexte d'un contrat ; d : types donnés aux génériques ; ici : lit les variables du moment (`keep`, `down` d'une boucle)

const MORTE: Var = Var { v: V::Rien, prets: vec![], vivante: false };
fn seul(v: V) -> R { R { v, prets: vec![] } }

fn egal(a: &V, b: &V, rien: &F) -> F { // `rien` : que dire d'un contenu jamais suivi (`cell`, `refcell`, `mutex`)
    match (a, b) {
        (V::Int(x), V::Int(y)) | (V::Quelconque(x), V::Quelconque(y)) => eq(x, y),
        (V::Bool(x), V::Bool(y)) => ssi(x, y),
        (V::Seq(n, x), V::Seq(m, y)) => F::Et(vec![eq(n, m), eq(x, y)]),
        (V::Ptr(x), V::Ptr(y)) => egal(x, y, rien),
        (V::Mut(a, b), V::Mut(c, d)) => F::Et(vec![egal(a, c, rien), egal(b, d, rien)]),
        (V::Struct(x), V::Struct(y)) => F::Et(x.iter().zip(y).map(|(x, y)| egal(x, y, rien)).collect()),
        _ => rien.clone(),
    }
}

pub struct Verif<'a, 'g> {
    g: &'g Prog<'a>, a: &'g Arbre<'a>, k: usize, t: Termes, env: Env, entree: Vec<V>, fantome: Option<Fantome>,
    temps: Vec<Pret>, sec: bool, verrou: bool, mesure: Option<Lin>, // sec : tour d'essai d'une boucle, sans rien prouver
}

impl<'a, 'g> Verif<'a, 'g> {
    fn neuf(g: &'g Prog<'a>, a: &'g Arbre<'a>, k: usize) -> Self {
        let env = Env { vars: vec![MORTE; a.noms.len()], faits: vec![], mort: false };
        let mut s = Verif { g, a, k, t: Termes::neufs(), env, entree: vec![], fantome: None, temps: vec![], sec: false, verrou: false, mesure: None };
        for i in 0..a.params { let v = s.frais(a.tv[i]); s.entree.push(v.clone()); s.env.vars[i] = Var { v, prets: vec![], vivante: true } }
        s
    }
    // Le contrat seul, avant tout corps : possible à respecter.
    pub fn contrat(g: &'g Prog<'a>, a: &'g Arbre<'a>) -> Res<()> {
        let mut s = Self::neuf(g, a, 0);
        for (l, post, qui) in [(a.req, false, "aucun appel ne peut respecter require"), (a.ens, true, "aucun résultat ne peut respecter ensure")] {
            for &c in a.liste(l) {
                let e = s.entree.clone();
                let (h, texte) = s.clause(a, c, e, post, vec![]); s.env.faits.push(h);
                if s.prouve(&vrai(false)) { return err(a.pos[c as usize], format!("contrat impossible : {qui} `{texte}`")) }
            }
        }
        Ok(())
    }
    pub fn fonction(g: &'g Prog<'a>, k: usize) -> Res<()> {
        let (a, c) = (&g.corps[k], &g.contrats[k]);
        let mut s = Self::neuf(g, a, k);
        for &r in c.liste(c.req) { let e = s.entree.clone(); let (h, _) = s.clause(c, r, e, false, vec![]); s.env.faits.push(h) }
        if c.down != 0 { s.mesure = Some(s.mesure_de(c, s.entree.clone(), vec![])) }
        s.instr(a.racine)?;
        if s.env.mort { Ok(()) } else { s.sortie(a.pos[a.racine as usize]) }
    }

    // ── Valeurs ──
    // Construit une valeur de type t, chaque morceau étant donné par `f` selon ses bornes.
    fn construit(g: &Prog, m: &mut Termes, t: T, f: &mut dyn FnMut(&mut Termes, i128, i128) -> Lin) -> V {
        match t {
            Ty::Int => V::Int(f(m, MIN, MAX)), Ty::Bool => V::Bool(le(&cst(1), &f(m, 0, 1))), Ty::Param(_) => V::Quelconque(f(m, -INF, INF)),
            Ty::Text | Ty::Un(K::Vec, _) => { let n = f(m, 0, LONGUEUR_MAX); V::Seq(n, f(m, -INF, INF)) }
            Ty::Un(K::Box | K::Rc | K::Arc | K::Ref, x) => V::Ptr(Box::new(Self::construit(g, m, x, f))),
            Ty::Un(K::Mut, x) => { let c = Self::construit(g, m, x, f); V::Mut(Box::new(c), Box::new(Self::construit(g, m, x, f))) }
            Ty::Un(K::Cell | K::Refcell | K::Mutex, _) => V::Rien, // contenu jamais suivi
            Ty::Struct(d, _) => V::Struct((0..g.defs[*d as usize].champs.len()).map(|i| Self::construit(g, m, g.champ(t, i as u32), f)).collect()),
        }
    }
    fn frais(&mut self, t: T) -> V { Self::construit(self.g, &mut self.t, t, &mut |m, lo, hi| m.libre(lo, hi)) }
    fn element(&mut self, t: T, id: &Lin, i: &Lin) -> V { let mut n = 0; Self::construit(self.g, &mut self.t, t, &mut |m, lo, hi| { n += 1; m.lit(id, n - 1, i, lo, hi) }) }
    fn morceaux(&mut self, v: &V, r: &mut Vec<Lin>) { // l'inverse de `construit`, dans le même ordre
        match v {
            V::Int(l) | V::Quelconque(l) => r.push(l.clone()),
            V::Seq(n, id) => r.extend([n.clone(), id.clone()]),
            V::Ptr(x) => self.morceaux(x, r), V::Struct(v) => for x in v { self.morceaux(x, r) }, V::Rien => {}
            V::Mut(..) => unreachable!("un `&mut` ne se range pas"),
            V::Bool(F::Le(l)) if matches!(l[..], [(0, 1), (_, -1)]) => r.push(vec![(l[1].0, 1)]),
            V::Bool(f) => match f {
                F::Et(v) if v.is_empty() => r.push(cst(1)), F::Ou(v) if v.is_empty() => r.push(cst(0)),
                _ => { let b = self.t.libre(0, 1); self.env.faits.push(ssi(&le(&cst(1), &b), f)); r.push(b) }
            },
        }
    }
    // Valeur couvrant a et b. Un atome créé après `seuil` est déjà général : on le garde.
    fn elargit(&mut self, a: &V, b: &V, seuil: u32) -> V {
        let lin = |s: &mut Self, x: &Lin, y: &Lin, lo, hi| if x == y || matches!(x[..], [(a, 1)] if a >= seuil) { x.clone() } else { s.t.libre(lo, hi) };
        match (a, b) {
            _ if a == b => a.clone(),
            (V::Int(x), V::Int(y)) => V::Int(lin(self, x, y, MIN, MAX)),
            (V::Quelconque(x), V::Quelconque(y)) => V::Quelconque(lin(self, x, y, -INF, INF)),
            (V::Seq(n, x), V::Seq(m, y)) => V::Seq(lin(self, n, m, 0, LONGUEUR_MAX), lin(self, x, y, -INF, INF)),
            (V::Bool(F::Le(l)), _) if matches!(l[..], [(0, 1), (a, -1)] if a >= seuil) => a.clone(),
            (V::Bool(_), _) => self.frais(&Ty::Bool),
            (V::Ptr(x), V::Ptr(y)) => V::Ptr(Box::new(self.elargit(x, y, seuil))),
            (V::Mut(c, f), V::Mut(d, g)) => { let c = self.elargit(c, d, seuil); V::Mut(Box::new(c), Box::new(self.elargit(f, g, seuil))) }
            (V::Struct(x), V::Struct(y)) => V::Struct(x.iter().zip(y).map(|(x, y)| self.elargit(x, y, seuil)).collect()),
            _ => a.clone(),
        }
    }
    fn prouve(&mut self, but: &F) -> bool { !self.sec && self.t.prouve(&self.env.faits, but) }
    fn exige(&mut self, but: &F, p: Pos, quoi: impl FnOnce() -> String) -> Res<()> { if self.sec || self.prouve(but) { Ok(()) } else { err(p, format!("preuve impossible : {}", quoi())) } }

    // ── Contrats ──
    // Évalue une clause ; `post` : p^ désigne la valeur finale d'un &mut. Ici les entiers sont ceux des mathématiques.
    fn clause(&mut self, a: &'g Arbre<'a>, c: Id, vals: Vec<V>, post: bool, d: Vec<T>) -> (F, &'a str) { let old = vals.clone(); self.lue(a, c, Fantome { vals, old, post, d, ici: false }).expect("un contrat déjà typé s'évalue toujours") }
    fn lue(&mut self, a: &'g Arbre<'a>, c: Id, f: Fantome) -> Res<(F, &'a str)> {
        let N::Clause(e, fin) = a.n[c as usize] else { unreachable!() };
        let V::Bool(f) = self.dans(a, e, f)? else { unreachable!() };
        Ok((f, &self.g.src[a.pos[c as usize] as usize / 2..fin as usize / 2]))
    }
    fn dans(&mut self, a: &'g Arbre<'a>, e: Id, f: Fantome) -> Res<V> {
        let (avant, arbre) = (self.fantome.replace(f), std::mem::replace(&mut self.a, a));
        let r = self.expr(e);
        self.fantome = avant; self.a = arbre; Ok(r?.v)
    }
    fn mesure_de(&mut self, a: &'g Arbre<'a>, vals: Vec<V>, d: Vec<T>) -> Lin {
        let N::Clause(e, _) = a.n[a.down as usize] else { unreachable!() };
        let Ok(V::Int(l)) = self.dans(a, e, Fantome { old: vals.clone(), vals, post: false, d, ici: false }) else { unreachable!() }; l
    }
    fn ici(&self) -> Vec<V> { self.env.vars.iter().map(|v| if v.vivante { v.v.clone() } else { V::Rien }).collect() } // valeurs du moment
    fn invariants(&mut self, l: L, preuve: Option<(Pos, &str)>) -> Res<()> {
        for &c in self.a.liste(l) {
            let (vals, old) = (self.ici(), self.entree.clone());
            let (f, texte) = self.lue(self.a, c, Fantome { vals, old, post: false, d: vec![], ici: true })?;
            match preuve { Some((p, quand)) => self.exige(&f, p, || format!("keep `{texte}` {quand}"))?, None => self.env.faits.push(f) }
        }
        Ok(())
    }

    // ── Emprunts ──
    fn nom(&self, x: usize) -> &'a str { self.a.noms[x] }
    // Lire x interdit tout &mut encore utilisé ; écrire/déplacer/emprunter en &mut interdit tout emprunt encore utilisé.
    fn acces(&mut self, x: usize, excl: bool, p: Pos) -> Res<()> {
        let gene = |q: &[Pret]| q.iter().any(|l| l.0 as usize == x && (excl || l.1));
        if gene(&self.temps) { return err(p, format!("`{}` est déjà empruntée dans ce même appel", self.nom(x))) }
        for h in 0..self.env.vars.len() {
            if gene(&self.env.vars[h].prets) {
                if self.a.dernier[h] > p { return err(p, format!("`{}` est encore empruntée par `{}`", self.nom(x), self.nom(h))) }
                self.expire(h);
            }
        }
        Ok(())
    }
    fn expire(&mut self, h: usize) {
        if let V::Mut(c, f) = &self.env.vars[h].v { let e = egal(c, f, &vrai(true)); self.env.faits.push(e) }
        self.env.vars[h].prets.clear();
    }
    fn accessible(&mut self, x: usize, p: Pos) -> Res<()> { if self.env.vars[x].vivante { self.acces(x, false, p) } else { err(p, format!("`{}` a été déplacée : elle n'est plus utilisable", self.nom(x))) } }
    fn place(&mut self, id: Id, init: bool) -> Res<Pl> {
        let (a, p) = (self.a, self.a.pos[id as usize]);
        let N::Place(x, l) = a.n[id as usize] else { unreachable!() };
        let (x, pas, mut indices) = (x as usize, a.chemin(l), vec![]);
        for s in pas { if let Pas::Case(e) | Pas::Octet(e) = s { indices.push(self.int(*e)?) } }
        let t = match &self.fantome {
            Some(f) => {
                let t = subst(a.tv[x], &f.d);
                if f.ici && (self.env.vars[x].vivante || matches!(f.vals[x], V::Rien)) { self.accessible(x, p)? } // sinon : la variable d'un `all`
                t
            }
            None => {
                if init { self.acces(x, false, p)? } else { self.accessible(x, p)? } a.tv[x]
            }
        };
        let (mut l, mut indices) = (Pl { x, pas: Vec::with_capacity(pas.len()), t, via: false }, indices.into_iter());
        for &s in pas {
            let t = self.g.apres(l.t, s);
            let s = match s {
                Pas::Deref(k) => { l.via |= matches!(k, K::Ref | K::Mut); if k == K::Cell { P::Cell(t) } else { P::Deref } }
                Pas::Champ(i) => P::Champ(i as usize),
                Pas::Case(_) | Pas::Octet(_) => {
                    let i = indices.next().unwrap();
                    if self.fantome.is_none() && !self.sec {
                        let V::Seq(n, _) = self.lit(&l) else { unreachable!() };
                        self.exige(&F::Et(vec![le(&cst(0), &i), lt(&i, &n)]), p, || format!("indice dans les bornes de `{}`", a.noms[x]))?;
                    }
                    if let Pas::Case(_) = s { P::Case(i, t) } else { P::Octet(i) }
                }
            };
            l.pas.push(s); l.t = t;
        }
        Ok(l)
    }
    fn lit(&mut self, l: &Pl) -> V {
        let (mut v, post) = match &self.fantome { Some(f) => (&f.vals[l.x], f.post), None => (&self.env.vars[l.x].v, false) };
        let mut n = 0;
        while let Some(p) = l.pas.get(n) { // tant que la valeur existe déjà, pas de copie
            v = match (p, v) { (P::Deref, V::Ptr(x)) => x, (P::Deref, V::Mut(c, f)) => if post { f } else { c }, (P::Champ(i), V::Struct(v)) => &v[*i], _ => break };
            n += 1;
        }
        let mut v = v.clone();
        for p in &l.pas[n..] {
            v = match (p, v) {
                (P::Deref, V::Ptr(x)) => *x, (P::Champ(i), V::Struct(mut v)) => v.swap_remove(*i),
                (P::Case(i, t), V::Seq(_, id)) => self.element(t, &id, i), (P::Octet(i), V::Seq(_, id)) => V::Int(self.t.lit(&id, 0, i, 0, 255)),
                (P::Cell(t), _) => self.frais(t), x => unreachable!("{x:?}"),
            }
        }
        v
    }
    fn ecrit(&mut self, l: &Pl, v: V) { let x = std::mem::replace(&mut self.env.vars[l.x].v, V::Rien); let x = self.pose(x, &l.pas, v); self.env.vars[l.x].v = x }
    fn pose(&mut self, dans: V, pas: &[P], v: V) -> V {
        let Some((p, reste)) = pas.split_first() else { return v };
        match (p, dans) {
            (P::Deref, V::Ptr(x)) => V::Ptr(Box::new(self.pose(*x, reste, v))),
            (P::Deref, V::Mut(c, f)) => V::Mut(Box::new(self.pose(*c, reste, v)), f),
            (P::Champ(i), V::Struct(mut c)) => { let x = std::mem::replace(&mut c[*i], V::Rien); c[*i] = self.pose(x, reste, v); V::Struct(c) }
            (P::Case(i, t), V::Seq(n, id)) => {
                let e = if reste.is_empty() { v } else { let e = self.element(t, &id, i); self.pose(e, reste, v) };
                let mut m = vec![]; self.morceaux(&e, &mut m);
                V::Seq(n, if m.is_empty() { id } else { self.t.range(&id, i, m) })
            }
            (_, x) => x, // un `cell` : rien n'est suivi
        }
    }
    fn emprunte(&mut self, excl: bool, l: &Pl, p: Pos) -> Res<R> {
        self.acces(l.x, excl, p)?;
        let v = Box::new(self.lit(l));
        let v = if excl { let f = self.frais(l.t); self.ecrit(l, f.clone()); V::Mut(v, Box::new(f)) } else { V::Ptr(v) };
        let mut prets = vec![(l.x as u32, excl, l.via)];
        prets.extend(&self.env.vars[l.x].prets); Ok(R { v, prets })
    }

    // ── Expressions ──
    fn int(&mut self, e: Id) -> Res<Lin> { let V::Int(l) = self.expr(e)?.v else { unreachable!() }; Ok(l) }
    fn bool(&mut self, e: Id) -> Res<F> { let V::Bool(f) = self.expr(e)?.v else { unreachable!() }; Ok(f) }
    fn tous(&mut self, l: L) -> Res<(Vec<V>, Vec<Pret>)> { let (mut v, mut q) = (vec![], vec![]); for &e in self.a.liste(l) { let r = self.expr(e)?; v.push(r.v); q.extend(r.prets) } Ok((v, q)) }
    fn expr(&mut self, id: Id) -> Res<R> {
        let (n, p) = (self.a.n[id as usize], self.a.pos[id as usize]);
        Ok(match n {
            N::Int(k) => seul(V::Int(cst(k as i128))), N::Bool(b) => seul(V::Bool(vrai(b))),
            N::Texte(i) => { let t = &self.a.textes[i as usize]; seul(V::Seq(cst(t.len() as i128), self.t.texte(t))) }
            N::Non(a) => seul(V::Bool(non(&self.bool(a)?))),
            N::Bin(op, a, b) => seul(self.bin(op, a, b, p)?),
            N::Len(a) => { let l = self.place(a, false)?; let V::Seq(n, _) = self.lit(&l) else { unreachable!() }; seul(V::Int(n)) }
            N::Cite(a) => { let l = self.place(a, false)?; seul(self.lit(&l)) }
            N::Old(a) => {
                let f = self.fantome.as_mut().unwrap();
                std::mem::swap(&mut f.vals, &mut f.old); let avant = (f.post, f.ici); (f.post, f.ici) = (false, false);
                let r = self.expr(a)?;
                let f = self.fantome.as_mut().unwrap();
                std::mem::swap(&mut f.vals, &mut f.old); (f.post, f.ici) = avant; r
            }
            N::Tous(x, a, b, e) => {
                let (a, b, k) = (self.int(a)?, self.int(b)?, self.t.libre(-INF, INF));
                let (f, n) = (self.fantome.as_mut().unwrap(), self.a.noms.len());
                for v in [&mut f.vals, &mut f.old] { v.resize(n, V::Rien); v[x as usize] = V::Int(k.clone()) }
                let e = self.bool(e)?;
                seul(V::Bool(F::Tous(k[0].0, Box::new(F::Ou(vec![lt(&k, &a), le(&b, &k), e])))))
            }
            N::Place(..) => {
                let l = self.place(id, false)?;
                if self.fantome.is_some() { return Ok(seul(self.lit(&l))) }
                match l.t {
                    Ty::Int | Ty::Bool => seul(self.lit(&l)), // copie
                    Ty::Un(K::Ref, _) => R { v: self.lit(&l), prets: self.env.vars[l.x].prets.clone() },
                    Ty::Un(K::Mut, t) => return self.emprunte(true, &Pl { x: l.x, pas: vec![P::Deref], t, via: true }, p), // réemprunt
                    _ => { // déplacement ; les emprunts rangés dans la valeur la suivent
                        self.acces(l.x, true, p)?;
                        let x = &mut self.env.vars[l.x]; x.vivante = false; R { v: x.v.clone(), prets: std::mem::take(&mut x.prets) }
                    }
                }
            }
            N::Ref(excl, a, avant) => { self.instr(avant)?; let l = self.place(a, false)?; self.emprunte(excl, &l, p)? }
            N::New(k, a) => { let r = self.expr(a)?; R { v: if matches!(k, K::Cell | K::Refcell | K::Mutex) { V::Rien } else { V::Ptr(Box::new(r.v)) }, prets: r.prets } }
            N::Construit(l) => { let (v, prets) = self.tous(l)?; R { v: V::Struct(v), prets } }
            N::Rep(e, n) => {
                let (r, n) = (self.expr(e)?, self.int(n)?);
                self.exige(&le(&cst(0), &n), p, || "longueur de `vec` positive ou nulle".into())?;
                self.env.faits.push(le(&n, &cst(LONGUEUR_MAX)));
                let mut m = vec![]; self.morceaux(&r.v, &mut m); R { v: V::Seq(n, self.t.rep(m)), prets: r.prets }
            }
            N::Liste(l) => {
                let ((v, prets), mut id) = (self.tous(l)?, self.t.libre(-INF, INF));
                for (i, x) in v.iter().enumerate() { let mut m = vec![]; self.morceaux(x, &mut m); if !m.is_empty() { id = self.t.range(&id, &cst(i as i128), m) } }
                R { v: V::Seq(cst(v.len() as i128), id), prets }
            }
            N::Clone(a) => { let l = self.place(a, false)?; R { v: self.lit(&l), prets: if self.g.a_ref(l.t) { self.env.vars[l.x].prets.clone() } else { vec![] } } }
            N::Pop(a) => {
                let l = self.place(a, false)?; self.acces(l.x, true, p)?;
                let (V::Seq(n, id), Ty::Un(_, t)) = (self.lit(&l), l.t) else { unreachable!() };
                self.exige(&le(&cst(1), &n), p, || "`vec` non vide avant `pop`".into())?;
                let n = comb(&n, 1, &[(0, 1)], -1).unwrap();
                let v = self.element(t, &id, &n); self.ecrit(&l, V::Seq(n, id));
                R { v, prets: if self.g.a_ref(t) { self.env.vars[l.x].prets.clone() } else { vec![] } }
            }
            _ => unreachable!(),
        })
    }
    fn bin(&mut self, op: Op, a: Id, b: Id, p: Pos) -> Res<V> {
        if matches!(op, Op::Et | Op::Ou) { // l'opérande droit n'est évalué que si le gauche le permet
            let (x, n) = (self.bool(a)?, self.env.faits.len());
            self.env.faits.push(if op == Op::Et { x.clone() } else { non(&x) });
            let y = self.bool(b)?;
            self.env.faits.truncate(n);
            return Ok(V::Bool(if op == Op::Et { F::Et(vec![x, y]) } else { F::Ou(vec![x, y]) }));
        }
        let (x, y) = match (self.expr(a)?.v, self.expr(b)?.v) {
            (V::Int(x), V::Int(y)) => (x, y),
            (V::Seq(_, x), V::Seq(_, y)) if op == Op::Eq => return Ok(V::Bool(eq(&x, &y))), // deux textes égaux ont le même contenu
            (V::Seq(_, x), V::Seq(_, y)) => return Ok(V::Bool(non(&eq(&x, &y)))),
            (x, y) => { let e = egal(&x, &y, &F::Inconnu); return Ok(V::Bool(if op == Op::Eq { e } else { non(&e) })) }
        };
        let f = match op {
            Op::Lt => lt(&x, &y), Op::Le => le(&x, &y), Op::Gt => lt(&y, &x), Op::Ge => le(&y, &x), Op::Eq => eq(&x, &y), Op::Ne => non(&eq(&x, &y)),
            _ => return self.calcul(op, x, y, p).map(V::Int),
        };
        Ok(V::Bool(f))
    }
    fn calcul(&mut self, op: Op, x: Lin, y: Lin, p: Pos) -> Res<Lin> {
        let (vrai_calcul, zero) = (self.fantome.is_none(), cst(0));
        let r = match op {
            Op::Plus => comb(&x, 1, &y, 1), Op::Moins => comb(&x, 1, &y, -1), Op::Fois => self.t.fois(&x, &y),
            _ => {
                let ky = fixe(&y);
                if vrai_calcul {
                    if ky.is_none_or(|k| k == 0) { self.exige(&non(&eq(&y, &zero)), p, || "diviseur différent de zéro".into())? }
                    if ky.is_none_or(|k| k == -1) { self.exige(&F::Ou(vec![non(&eq(&y, &cst(-1))), lt(&cst(MIN), &x)]), p, || format!("`{}` tient sur 64 bits", op.nom()))? }
                }
                let q = self.t.div(&x, &y);
                let r = self.t.fois(&q, &y).and_then(|m| comb(&x, 1, &m, -1)); // x == q*y + r, même si les signes varient
                if let Some(r) = &r { if fixe(&q).is_none() && ky != Some(1) {
                    let mut f = vec![];
                    let (pos, neg) = (le(&zero, &x), le(&x, &zero));
                    if let Some(k) = ky { if k != 0 { // reste plus petit que le diviseur, du signe de x
                        f.extend([lt(r, &cst(k.abs())), lt(&cst(-k.abs()), r)]);
                        f.push(if self.prouve(&pos) { le(&zero, r) } else if self.prouve(&neg) { le(r, &zero) } else { F::Ou(vec![F::Et(vec![pos, le(&zero, r)]), F::Et(vec![neg, le(r, &zero)])]) });
                    } } else if self.prouve(&lt(&zero, &y)) {
                        f.extend([lt(r, &y), lt(&zero, &comb(r, 1, &y, 1).unwrap_or(cst(1)))]);
                        if self.prouve(&pos) { f.extend([le(&zero, r), le(&zero, &q), le(&q, &x)]) }
                    } else if vrai_calcul { f.push(F::Ou(vec![lt(&zero, &y), F::Et(vec![lt(r, &comb(&y, -1, &[], 0).unwrap_or(cst(INF))), lt(&y, r)])])) }
                    for f in f { if !self.env.faits.contains(&f) { self.env.faits.push(f) } }
                } }
                return Ok(if op == Op::Div { q } else { r.unwrap_or_else(|| self.t.libre(-INF, INF)) });
            }
        };
        let r = r.unwrap_or_else(|| self.t.libre(-INF, INF)); // démesuré : une valeur dont on ne sait rien
        if vrai_calcul && fixe(&r).is_none_or(|k| !(MIN..=MAX).contains(&k)) {
            self.exige(&F::Et(vec![le(&cst(MIN), &r), le(&r, &cst(MAX))]), p, || format!("`{}` tient sur 64 bits", op.nom()))?;
        }
        Ok(r)
    }

    // ── Instructions ──
    fn sortie(&mut self, p: Pos) -> Res<()> {
        for h in 0..self.env.vars.len() { self.expire(h) }
        let (c, nom) = (&self.g.contrats[self.k], self.g.sigs[self.k].nom);
        for &e in c.liste(c.ens) { let v = self.entree.clone(); let (h, texte) = self.clause(c, e, v, true, vec![]); self.exige(&h, p, || format!("ensure `{texte}` de `{nom}`"))? }
        self.env.mort = true; Ok(())
    }
    fn appel(&mut self, k: u32, args: L, d: u32, p: Pos) -> Res<()> {
        let (k, c, nom, d) = (k as usize, &self.g.contrats[k as usize], self.g.sigs[k as usize].nom, self.a.versions[d as usize].clone());
        let mut vals = vec![];
        for &e in self.a.liste(args) { let r = self.expr(e)?; self.temps.extend(&r.prets); vals.push(r.v) }
        if self.verrou && self.g.verrou[k] { return err(p, format!("déjà sous un `lock` : `{nom}` pourrait en prendre un autre, et attendre pour toujours")) }
        for &r in c.liste(c.req) { let (h, texte) = self.clause(c, r, vals.clone(), false, d.clone()); self.exige(&h, p, || format!("require `{texte}` de `{nom}`"))? }
        if self.g.groupe[k] == self.g.groupe[self.k] { // appel en rond : la mesure doit baisser
            let (Some(m), true) = (self.mesure.clone(), c.down != 0) else { return err(p, format!("`{nom}` s'appelle en rond : donner une mesure avec `down`, un entier positif qui baisse à chaque appel")) };
            let n = self.mesure_de(c, vals.clone(), d.clone());
            self.exige(&F::Et(vec![le(&cst(0), &m), lt(&n, &m)]), p, || format!("la récursion se termine (`down` de `{nom}` doit baisser)"))?;
        }
        for &e in c.liste(c.ens) { let (h, _) = self.clause(c, e, vals.clone(), true, d.clone()); self.env.faits.push(h) }
        Ok(())
    }
    // Range la valeur r dans la place l, dont la variable prend aussi les emprunts.
    fn range(&mut self, l: &Pl, r: R, p: Pos) -> Res<()> {
        if r.prets.iter().any(|q| q.0 as usize == l.x && !q.2) { return err(p, format!("`{}` ne peut pas s'emprunter elle-même", self.nom(l.x))) }
        let prets = r.prets.into_iter().filter(|q| q.0 as usize != l.x);
        if l.pas.is_empty() { let prets = prets.collect(); self.expire(l.x); self.env.vars[l.x] = Var { v: r.v, prets, vivante: true } }
        else { self.ecrit(l, r.v); for q in prets { if !self.env.vars[l.x].prets.contains(&q) { self.env.vars[l.x].prets.push(q) } } }
        Ok(())
    }
    fn instr(&mut self, id: Id) -> Res<()> {
        let (n, p, a) = (self.a.n[id as usize], self.a.pos[id as usize], self.a);
        match n {
            N::Vide => {}
            N::Val(x, e) => { let r = self.expr(e)?; self.env.vars[x as usize] = Var { v: r.v, prets: r.prets, vivante: true } }
            N::Set(d, e) => {
                let r = self.expr(e)?;
                let N::Place(_, pas) = a.n[d as usize] else { unreachable!() };
                let l = self.place(d, pas.0 == pas.1)?;
                self.acces(l.x, !matches!(l.pas.last(), Some(P::Cell(_))), p)?; self.range(&l, r, p)?;
            }
            N::Swap(d, e) => {
                let (l, m) = (self.place(d, false)?, self.place(e, false)?);
                // chacune peut prendre les emprunts de l'autre : à relever avant `acces`, qui efface ceux d'une variable qui ne sert plus
                let q: Vec<Pret> = self.env.vars[l.x].prets.iter().chain(&self.env.vars[m.x].prets).copied().collect();
                self.acces(l.x, true, p)?; self.acces(m.x, true, p)?;
                let (v, w) = (self.lit(&l), self.lit(&m));
                self.ecrit(&l, w); self.ecrit(&m, v);
                if l.x != m.x && self.g.a_ref(l.t) {
                    for x in [l.x, m.x] { if q.iter().any(|q| q.0 as usize == x) { return err(p, format!("`{}` ne peut pas s'emprunter elle-même", self.nom(x))) } self.env.vars[x].prets = q.clone() }
                }
            }
            N::Push(d, e) => {
                let r = self.expr(e)?; let l = self.place(d, false)?; self.acces(l.x, true, p)?;
                let V::Seq(n, id) = self.lit(&l) else { unreachable!() };
                let mut m = vec![]; self.morceaux(&r.v, &mut m);
                let id = if m.is_empty() { id } else { self.t.range(&id, &n, m) };
                let n = comb(&n, 1, &[(0, 1)], 1).unwrap();
                self.env.faits.push(le(&n, &cst(LONGUEUR_MAX)));
                let mut prets = r.prets; prets.extend(&self.env.vars[l.x].prets); // les emprunts déjà rangés restent
                self.range(&l, R { v: V::Seq(n, id), prets }, p)?;
            }
            N::Append(d, v) => {
                let q = a.pos[d as usize];
                let l = self.place(d, false)?; self.acces(l.x, true, q)?;
                self.temps.push((l.x as u32, true, l.via)); let prets = self.env.vars[l.x].prets.clone(); self.temps.extend(prets);
                let V::Seq(mut n, _) = self.lit(&l) else { unreachable!() };
                let mut chiffres = 0; // un `int` prend de 1 à 20 caractères, un `bool` 4 ou 5
                for &e in a.liste(v) { match self.expr(e)?.v { V::Seq(m, _) => n = comb(&n, 1, &m, 1).unwrap(), V::Bool(_) => { n = comb(&n, 1, &[(0, 4)], 1).unwrap(); chiffres += 1 } _ => { n = comb(&n, 1, &[(0, 1)], 1).unwrap(); chiffres += 19 } } }
                self.temps.clear();
                let (m, id) = (self.t.libre(0, LONGUEUR_MAX), self.t.libre(-INF, INF));
                self.env.faits.extend([le(&n, &m), le(&m, &comb(&n, 1, &cst(chiffres), 1).unwrap())]);
                self.ecrit(&l, V::Seq(m, id));
            }
            N::Write(l) => { self.tous(l)?; }
            N::Ret => self.sortie(p)?,
            N::Call(k, l, d) => { self.appel(k, l, d, p)?; self.temps.clear() } // rien n'est renvoyé : les emprunts de l'appel finissent avec lui
            N::Par(l) => { // tous les emprunts tiennent ensemble ; chaque contrat vaut une fois le bloc fini
                for &c in a.liste(l) { let N::Call(k, l, d) = a.n[c as usize] else { unreachable!() }; self.appel(k, l, d, a.pos[c as usize])? }
                self.temps.clear();
            }
            N::Lock(x, d, corps) => {
                if self.verrou { return err(p, "déjà sous un `lock` : un seul à la fois, pour qu'aucun ne puisse en attendre un autre") }
                let l = self.place(d, false)?; let r = self.emprunte(false, &l, p)?;
                let (x, Ty::Un(_, t)) = (x as usize, l.t) else { unreachable!() };
                self.env.vars[x - 1] = Var { v: V::Rien, prets: r.prets, vivante: true }; // tient le verrou jusqu'à la fin du bloc
                let v = V::Mut(Box::new(self.frais(t)), Box::new(self.frais(t)));
                self.env.vars[x] = Var { v, prets: vec![(x as u32 - 1, true, false)], vivante: true };
                self.verrou = true; let r = self.instr(corps); self.verrou = false; r?
            }
            N::Bloc(l, lo, hi) => {
                for &s in a.liste(l) { self.instr(s)?; if self.env.mort { return Ok(()) } }
                for s in lo..hi { self.expire(s as usize) }
                for h in 0..self.env.vars.len() {
                    if let Some(q) = self.env.vars[h].prets.iter().find(|q| (lo..hi).contains(&q.0) && !q.2) {
                        if a.dernier[h] > p { return err(p, format!("`{}` ne vit pas assez longtemps : `{}` l'emprunte encore", self.nom(q.0 as usize), self.nom(h))) }
                    }
                }
                for s in lo..hi { self.env.vars[s as usize] = MORTE }
            }
            N::If(c, x, y) => {
                let c = self.bool(c)?;
                let (mut autre, n) = (self.env.clone(), self.env.faits.len());
                self.env.faits.push(c.clone()); autre.faits.push(non(&c));
                self.instr(x)?; std::mem::swap(&mut self.env, &mut autre); self.instr(y)?;
                self.jonction(autre, n);
            }
            N::While(c, inv, down, corps) => self.boucle(c, inv, down, corps, p)?,
            _ => unreachable!(),
        }
        Ok(())
    }
    fn jonction(&mut self, a: Env, n: usize) {
        if a.mort { return }
        if self.env.mort { self.env = a; return }
        let mut fb = self.env.faits.split_off(n);
        let (mut fa, mut change) = (a.faits[n..].to_vec(), false);
        for (i, x) in a.vars.iter().enumerate() {
            let y = self.env.vars[i].clone();
            if x.v != y.v {
                let m = self.elargit(&x.v, &y.v, u32::MAX);
                fa.push(egal(&m, &x.v, &vrai(true))); fb.push(egal(&m, &y.v, &vrai(true))); self.env.vars[i].v = m; change = true;
            }
            let z = &mut self.env.vars[i];
            z.vivante &= x.vivante;
            for q in &x.prets { if !z.prets.contains(q) { z.prets.push(*q) } }
        }
        if change { self.env.faits.push(F::Ou(vec![F::Et(fa), F::Et(fb)])) }
    }
    // Un tour d'essai après l'autre, on oublie ce que le corps modifie, jusqu'à ce que plus rien ne change ; seul `keep`
    // survit. Le tour suivant est alors n'importe lequel : c'est le seul où l'on prouve.
    fn boucle(&mut self, c: Id, inv: L, down: Id, corps: Id, p: Pos) -> Res<()> {
        self.invariants(inv, Some((p, "à l'entrée de la boucle")))?;
        let (seuil, sec, mut debut) = (self.t.nombre(), self.sec, self.env.clone());
        loop {
            self.env = debut.clone(); self.sec = true;
            let sortie = self.tour(c, inv, 0, corps, p)?;
            self.sec = sec;
            let fin = std::mem::replace(&mut self.env, debut.clone());
            let mut stable = true;
            if !fin.mort { for (i, f) in fin.vars.iter().enumerate() {
                let d = &debut.vars[i];
                if d.vivante && !f.vivante { return err(p, format!("`{}` est déplacée par la boucle : absente au tour suivant", self.nom(i))) }
                let m = self.elargit(&d.v, &f.v, seuil);
                if m != d.v { self.env.vars[i].v = m; stable = false }
                for q in &f.prets { if !d.prets.contains(q) { self.env.vars[i].prets.push(*q); stable = false } }
            } }
            if stable { self.env = if sec { sortie } else { self.tour(c, inv, down, corps, p)? }; return Ok(()) }
            debut = self.env.clone();
        }
    }
    // Un tour : rend l'état où la condition devient fausse, et laisse dans `env` celui de la fin du corps.
    fn tour(&mut self, c: Id, inv: L, down: Id, corps: Id, p: Pos) -> Res<Env> {
        self.invariants(inv, None)?;
        let vc = self.bool(c)?;
        let mut sortie = self.env.clone();
        sortie.faits.push(non(&vc)); self.env.faits.push(vc);
        let mut mesures = vec![]; // `down`, sinon l'écart entre les deux côtés de chaque comparaison de la condition
        if !self.sec { if down != 0 { mesures.push((down, 0)) } else { self.ecarts(c, &mut mesures) } }
        let avant: Vec<Lin> = mesures.iter().map(|&m| self.ecart(m)).collect::<Res<_>>()?;
        self.instr(corps)?;
        if self.env.mort { return Ok(sortie) }
        self.invariants(inv, Some((p, "après un tour de boucle")))?;
        if self.sec { return Ok(sortie) }
        for (&m, a) in mesures.iter().zip(&avant) { let b = self.ecart(m)?; if self.prouve(&F::Et(vec![le(&cst(0), a), lt(&b, a)])) { return Ok(sortie) } }
        err(p, format!("preuve impossible : la boucle se termine ({})", if down != 0 { "`down` doit rester positif et baisser à chaque tour" } else { "ajouter `down` avant `while`, avec un entier positif qui baisse à chaque tour" }))
    }
    fn ecarts(&self, e: Id, r: &mut Vec<(Id, Id)>) { // (a, b) se lit a - b
        if let N::Bin(op, a, b) = self.a.n[e as usize] {
            match op {
                Op::Et | Op::Ou => { self.ecarts(a, r); self.ecarts(b, r) }
                Op::Lt | Op::Le => r.push((b, a)), Op::Gt | Op::Ge => r.push((a, b)),
                Op::Ne if *self.a.t[a as usize] == Ty::Int => r.extend([(a, b), (b, a)]), _ => {}
            }
        }
    }
    fn ecart(&mut self, (a, b): (Id, Id)) -> Res<Lin> {
        let mut f = |e: Id| { let (e, vals) = (if let N::Clause(e, _) = self.a.n[e as usize] { e } else { e }, self.ici()); let old = self.entree.clone(); let V::Int(l) = self.dans(self.a, e, Fantome { vals, old, post: false, d: vec![], ici: true })? else { unreachable!() }; Ok(l) };
        let x = f(a)?;
        Ok(if b == 0 { x } else { comb(&x, 1, &f(b)?, -1).unwrap_or_default() })
    }
}
