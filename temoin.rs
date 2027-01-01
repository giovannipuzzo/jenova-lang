// Jénova, la machine témoin : elle interprète l'arbre en contrôlant tout, y compris chaque contrat que le vérificateur
// dit avoir prouvé. Lente mais simple, elle sert à vérifier le vérificateur et le code machine.
use crate::lecture::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum D { Vide, Int(i128), Bool(bool), Obj(usize), Part(usize), Ref(usize, usize) } // Obj : possédé seul ; Part : `rc` et `arc` ; Ref : objet, case
type A = (usize, usize);

pub struct Temoin<'a, 'g> {
    g: &'g Prog<'a>, a: &'g Arbre<'a>, mem: Vec<(u32, Vec<D>)>, libres: Vec<usize>, // l'objet 0 est la pile
    base: usize, vieux: usize, contrat: bool, flou: bool, // flou : le contrat lit hors d'un `vec` ou divise par zéro, rien à contrôler
    pub allocs: u64, pub frees: u64, pub sortie: Vec<u8>,
}

impl<'a, 'g> Temoin<'a, 'g> {
    pub fn neuf(g: &'g Prog<'a>) -> Self { Temoin { g, a: &g.corps[0], mem: vec![(1, vec![])], libres: vec![], base: 0, vieux: 0, contrat: false, flou: false, allocs: 0, frees: 0, sortie: vec![] } }
    fn alloue(&mut self, d: Vec<D>) -> usize {
        self.allocs += 1;
        match self.libres.pop() { Some(o) => { self.mem[o] = (1, d); o } None => { self.mem.push((1, d)); self.mem.len() - 1 } }
    }
    fn detruit(&mut self, d: D) {
        if let D::Obj(o) | D::Part(o) = d {
            assert!(self.mem[o].0 > 0, "BUG : double libération");
            self.mem[o].0 -= 1;
            if self.mem[o].0 == 0 { for x in std::mem::take(&mut self.mem[o].1) { self.detruit(x) } self.libres.push(o); self.frees += 1 }
        }
    }
    fn double(&mut self, d: D) -> D {
        match d {
            D::Obj(o) => { let v = self.mem[o].1.clone(); let v = v.into_iter().map(|x| self.double(x)).collect(); D::Obj(self.alloue(v)) }
            D::Part(o) => { self.mem[o].0 += 1; d } D::Vide => panic!("BUG : copie du vide"), _ => d,
        }
    }
    fn egaux(&self, a: D, b: D) -> bool {
        match (a, b) { (D::Obj(x), D::Obj(y)) | (D::Part(x), D::Part(y)) => { let (x, y) = (&self.mem[x].1, &self.mem[y].1); x.len() == y.len() && x.iter().zip(y).all(|(x, y)| self.egaux(*x, *y)) } _ => a == b }
    }
    fn lit(&self, (o, i): A) -> D { assert!(self.mem[o].0 > 0, "BUG : lecture après libération"); assert!(self.mem[o].1[i] != D::Vide, "BUG : lecture du vide"); self.mem[o].1[i] }
    fn var(&self, x: u32) -> A { (0, self.base + x as usize) }
    fn place(&mut self, id: Id) -> Res<A> {
        let N::Place(x, l) = self.a.n[id as usize] else { unreachable!() };
        let (pas, mut indices) = (self.a.chemin(l), vec![]);
        for s in pas { if let Pas::Case(e) | Pas::Octet(e) = s { indices.push(self.int(*e)?) } }
        let (mut a, mut indices) = (self.var(x), indices.into_iter());
        for s in pas {
            a = match s {
                Pas::Deref(K::Cell) => a,
                Pas::Deref(_) => match self.lit(a) { D::Ref(o, i) => (o, i), D::Obj(o) | D::Part(o) => (o, 0), d => panic!("BUG : {d:?}") },
                Pas::Champ(i) => { let D::Obj(o) = self.lit(a) else { panic!("BUG : structure attendue") }; (o, *i as usize) }
                Pas::Case(_) | Pas::Octet(_) => {
                    let (D::Obj(o), i) = (self.lit(a), indices.next().unwrap()) else { panic!("BUG : `vec` attendu") };
                    let n = self.mem[o].1.len();
                    if i < 0 || i >= n as i128 { assert!(self.contrat, "BUG : indice {i} hors d'un `vec` de {n}"); self.flou = true; return err(0, "") } else { (o, i as usize) }
                }
            }
        }
        Ok(a)
    }
    fn int(&mut self, e: Id) -> Res<i128> { match self.expr(e)? { D::Int(k) => Ok(k), d => panic!("BUG : {d:?}") } }
    fn bool(&mut self, e: Id) -> Res<bool> { match self.expr(e)? { D::Bool(b) => Ok(b), d => panic!("BUG : {d:?}") } }
    fn objet(&mut self, e: Id) -> Res<usize> { let a = self.place(e)?; match self.lit(a) { D::Obj(o) => Ok(o), d => panic!("BUG : {d:?}") } }
    fn tous(&mut self, l: L) -> Res<Vec<D>> { self.a.liste(l).iter().map(|&e| self.expr(e)).collect() }
    fn expr(&mut self, id: Id) -> Res<D> {
        Ok(match self.a.n[id as usize] {
            N::Int(k) => D::Int(k as i128), N::Bool(b) => D::Bool(b), N::Non(a) => D::Bool(!self.bool(a)?),
            N::Texte(i) => { let t = self.a.textes[i as usize].bytes().map(|c| D::Int(c as i128)).collect(); D::Obj(self.alloue(t)) }
            N::Bin(op, a, b) => self.bin(op, a, b)?,
            N::Place(..) => {
                let a = self.place(id)?;
                let d = self.lit(a);
                if let (false, D::Obj(_) | D::Part(_)) = (self.contrat, d) { self.mem[a.0].1[a.1] = D::Vide } d
            }
            N::Cite(a) => { let a = self.place(a)?; self.lit(a) }
            N::Len(a) => D::Int(self.objet(a).map(|o| self.mem[o].1.len())? as i128),
            N::Old(a) => { std::mem::swap(&mut self.base, &mut self.vieux); let r = self.expr(a); std::mem::swap(&mut self.base, &mut self.vieux); r? }
            N::Tous(x, a, b, e) => {
                let (a, b) = (self.int(a)?, self.int(b)?);
                for k in a..b { for base in [self.base, self.vieux] { self.mem[0].1[base + x as usize] = D::Int(k) } if !self.bool(e)? { return Ok(D::Bool(false)) } }
                D::Bool(true)
            }
            N::Ref(_, a, avant) => { self.instr(avant)?; let (o, i) = self.place(a)?; self.lit((o, i)); D::Ref(o, i) }
            N::New(k, a) => { let d = self.expr(a)?; match k { K::Box => D::Obj(self.alloue(vec![d])), K::Rc | K::Arc => D::Part(self.alloue(vec![d])), _ => d } } // `cell`, `refcell`, `mutex` : sur place
            N::Construit(l) | N::Liste(l) => { let v = self.tous(l)?; D::Obj(self.alloue(v)) }
            N::Rep(e, n) => { let (d, n) = (self.expr(e)?, self.int(n)?); assert!(n >= 0, "BUG : longueur négative"); if n > 1 << 26 { return err(self.a.pos[id as usize], "arrêt : mémoire insuffisante") } D::Obj(self.alloue(vec![d; n as usize])) }
            N::Clone(a) => { let a = self.place(a)?; let d = self.lit(a); self.double(d) }
            N::Pop(a) => { let o = self.objet(a)?; self.mem[o].1.pop().expect("BUG : `pop` sur un `vec` vide") }
            n => unreachable!("{n:?}"),
        })
    }
    fn bin(&mut self, op: Op, a: Id, b: Id) -> Res<D> {
        if op == Op::Et { return Ok(D::Bool(self.bool(a)? && self.bool(b)?)) }
        if op == Op::Ou { return Ok(D::Bool(self.bool(a)? || self.bool(b)?)) }
        let (x, y) = (self.expr(a)?, self.expr(b)?);
        let (D::Int(i), D::Int(j)) = (x, y) else {
            let r = self.egaux(x, y) == (op == Op::Eq);
            for (e, d) in [(a, x), (b, y)] { if let N::Texte(_) = self.a.n[e as usize] { self.detruit(d) } } return Ok(D::Bool(r))
        };
        let r = match op {
            Op::Eq => return Ok(D::Bool(i == j)), Op::Ne => return Ok(D::Bool(i != j)), Op::Lt => return Ok(D::Bool(i < j)),
            Op::Le => return Ok(D::Bool(i <= j)), Op::Gt => return Ok(D::Bool(i > j)), Op::Ge => return Ok(D::Bool(i >= j)),
            Op::Plus => i.checked_add(j), Op::Moins => i.checked_sub(j), Op::Fois => i.checked_mul(j),
            _ if j == 0 => { assert!(self.contrat, "BUG : division par zéro"); None }
            _ => Some(if op == Op::Div { i / j } else { i % j }),
        };
        // un calcul de programme a été prouvé tenir sur 64 bits ; un contrat, lui, compte sans limite
        match r { Some(r) if self.contrat || i64::try_from(r).is_ok() => Ok(D::Int(r)), _ => { assert!(self.contrat, "BUG : débordement de {i} {} {j}", op.nom()); self.flou = true; Ok(D::Int(0)) } }
    }
    fn morceaux(&mut self, l: L) -> Res<Vec<u8>> {
        let mut r = vec![];
        for &e in self.a.liste(l) {
            match self.a.n[e as usize] {
                N::Texte(i) => r.extend(self.a.textes[i as usize].bytes()),
                _ => match self.expr(e)? { D::Int(k) => r.extend(k.to_string().bytes()), D::Bool(b) => r.extend(b.to_string().bytes()), D::Obj(o) => r.extend(self.mem[o].1.iter().map(|d| if let D::Int(c) = d { *c as u8 } else { 0 })), d => panic!("BUG : {d:?}") },
            }
        }
        Ok(r)
    }
    // Contrôle une liste de clauses, écrites dans l'arbre `a`, dont les variables sont à `base` et leurs anciennes valeurs à `vieux`.
    fn controle(&mut self, a: &'g Arbre<'a>, l: L, base: usize, vieux: usize, quoi: &str) -> Res<()> {
        for &c in a.liste(l) {
            let N::Clause(e, fin) = a.n[c as usize] else { unreachable!() };
            let r = self.logique(a, e, base, vieux)?;
            if let Some(r) = r { assert!(r == D::Bool(true), "BUG : {quoi} `{}` est faux", &self.g.src[a.pos[c as usize] as usize / 2..fin as usize / 2]) }
        }
        Ok(())
    }
    fn logique(&mut self, a: &'g Arbre<'a>, e: Id, base: usize, vieux: usize) -> Res<Option<D>> {
        let avant = (self.a, self.base, self.vieux, self.contrat);
        (self.a, self.base, self.vieux, self.contrat, self.flou) = (a, base, vieux, true, false);
        let r = self.expr(e);
        (self.a, self.base, self.vieux, self.contrat) = avant;
        if self.flou { Ok(None) } else { r.map(Some) }
    }
    pub fn demarre(&mut self, k: usize) -> Res<()> { self.lance(k, vec![], 0) }
    fn lance(&mut self, k: usize, args: Vec<D>, p: Pos) -> Res<()> {
        let (a, c) = (&self.g.corps[k], &self.g.contrats[k]);
        let (avant, base) = ((self.a, self.base, self.vieux), self.mem[0].1.len());
        if base > 1 << 20 { return err(p, "arrêt : pile épuisée") }
        let n = a.noms.len().max(c.noms.len()); // trois cadres : le corps, les arguments d'origine, leurs anciennes valeurs
        for _ in 0..3 { self.mem[0].1.extend(&args); let l = self.mem[0].1.len() + n - args.len(); self.mem[0].1.resize(l, D::Vide) }
        self.controle(c, c.req, base + n, base + n, "require")?;
        if a.vieux || c.vieux { for (i, &d) in args.iter().enumerate() { let D::Ref(o, j) = d else { panic!("BUG : argument {d:?}") }; let v = self.double(self.mem[o].1[j]); let o = self.alloue(vec![v]); self.mem[0].1[base + 2 * n + i] = D::Ref(o, 0) } }
        (self.a, self.base, self.vieux) = (a, base, base + 2 * n);
        let deja = self.sortie.len();
        self.instr(a.racine)?; // les arguments sont des références : rien à libérer pour eux
        assert!(self.sortie.len() == deja || c.affiche != 0 || self.g.sigs[k].nom == "main", "BUG : `{}` affiche du texte sans l'avoir annoncé", self.g.sigs[k].nom);
        (self.a, self.base, self.vieux) = avant;
        self.controle(c, c.ens, base + n, base + 2 * n, "ensure")?;
        if a.vieux || c.vieux { for i in 0..args.len() { if let D::Ref(o, _) = self.mem[0].1[base + 2 * n + i] { self.detruit(D::Obj(o)) } } }
        self.mem[0].1.truncate(base); Ok(())
    }
    fn instr(&mut self, id: Id) -> Res<bool> { // vrai : un `ret` est en cours
        let a = self.a;
        match a.n[id as usize] {
            N::Vide => {}
            N::Val(x, e) => { let d = self.expr(e)?; let (o, i) = self.var(x); self.mem[o].1[i] = d }
            N::Set(p, e) => { let d = self.expr(e)?; let (o, i) = self.place(p)?; assert!(self.mem[o].0 > 0, "BUG : écriture après libération"); let vieux = std::mem::replace(&mut self.mem[o].1[i], d); self.detruit(vieux) }
            N::Swap(p, q) => { let (x, y) = (self.place(p)?, self.place(q)?); let (d, e) = (self.lit(x), self.lit(y)); self.mem[x.0].1[x.1] = e; self.mem[y.0].1[y.1] = d }
            N::Push(p, e) => { let d = self.expr(e)?; let o = self.objet(p)?; self.mem[o].1.push(d) }
            N::Append(p, l) => { let o = self.objet(p)?; let t = self.morceaux(l)?; self.mem[o].1.extend(t.into_iter().map(|c| D::Int(c as i128))) }
            N::Write(l) => { let t = self.morceaux(l)?; self.sortie.extend(t) }
            N::Ret => return Ok(true),
            N::Call(k, l, _) => { let v = self.tous(l)?; self.lance(k as usize, v, a.pos[id as usize])? }
            N::Par(l) => {
                let mut appels = vec![];
                for &c in a.liste(l) { let N::Call(k, l, _) = a.n[c as usize] else { unreachable!() }; appels.push((k, self.tous(l)?)) }
                for (k, v) in appels { self.lance(k as usize, v, a.pos[id as usize])? }
            }
            N::Lock(x, p, b) => { let (o, i) = self.place(p)?; let (_, s) = self.var(x); self.mem[0].1[s] = D::Ref(o, i); return self.instr(b) }
            N::If(c, x, y) => { let c = self.bool(c)?; return self.instr(if c { x } else { y }) }
            N::While(c, inv, down, corps) => {
                let mut avant = None;
                loop {
                    self.controle(a, inv, self.base, self.vieux, "keep")?;
                    if !self.bool(c)? { break }
                    if down != 0 {
                        let N::Clause(e, _) = a.n[down as usize] else { unreachable!() };
                        if let Some(D::Int(m)) = self.logique(a, e, self.base, self.vieux)? { assert!(m >= 0 && avant.is_none_or(|a| m < a), "BUG : `down` ne baisse pas"); avant = Some(m) }
                    }
                    if self.instr(corps)? { return Ok(true) }
                }
            }
            N::Bloc(l, lo, hi) => {
                let mut r = false;
                for &s in a.liste(l) { r = self.instr(s)?; if r { break } }
                for s in (lo as usize..hi as usize).rev() { let i = self.base + s; let d = std::mem::replace(&mut self.mem[0].1[i], D::Vide); self.detruit(d) }
                return Ok(r);
            }
            n => unreachable!("{n:?}"),
        }
        Ok(false)
    }
}
