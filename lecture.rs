// Jénova, lecture du source : lexer SIMD, puis syntaxe et types en un seul passage.
use std::{cell::RefCell, collections::HashMap, ops::{Deref, DerefMut}};

pub type Id = u32; // numéro de nœud dans l'arbre d'une fonction
pub type Pos = u32; // instant dans le source : 2*octet+1 pour un mot, 2*octet entre deux mots
pub type L = (u32, u32); // tranche d'une liste
pub type Res<X> = Result<X, (Pos, String)>;
pub fn err<X>(p: Pos, m: impl Into<String>) -> Res<X> { Err((p, m.into())) }

// ───────────────────────────── Types ─────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum K { Vec, Box, Rc, Arc, Cell, Refcell, Mutex, Ref, Mut }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ty { Int, Bool, Text, Param(u32), Un(K, T), Struct(u32, &'static [T]) }
pub type T = &'static Ty;

macro_rules! rangee { ($($k:ident)*) => { [$([Ty::Un(K::$k, &Ty::Int), Ty::Un(K::$k, &Ty::Bool), Ty::Un(K::$k, &Ty::Text)]),*] } }
static SIMPLES: [[Ty; 3]; 9] = rangee!(Vec Box Rc Arc Cell Refcell Mutex Ref Mut);
thread_local! { static CONNUS: RefCell<HashMap<Ty, T>> = RefCell::default(); }

pub fn un(k: K, t: T) -> T { // les types vivent jusqu'à la fin du programme ; chacun n'existe qu'une fois par fil
    let i = match t { Ty::Int => 0, Ty::Bool => 1, Ty::Text => 2, _ => return interne(Ty::Un(k, t)) };
    &SIMPLES[k as usize][i]
}
fn interne(t: Ty) -> T {
    CONNUS.with_borrow_mut(|c| {
        if let Some(t) = c.get(&t) { return *t }
        let t = if let Ty::Struct(d, a) = t { Ty::Struct(d, Box::leak(a.into())) } else { t };
        let r: T = Box::leak(Box::new(t)); c.insert(t, r); r
    })
}
pub fn structure(d: u32, args: &[T]) -> T { // SAFETY : `interne` recopie la tranche avant de garder quoi que ce soit
    interne(Ty::Struct(d, unsafe { std::mem::transmute::<&[T], &'static [T]>(args) }))
}
pub fn subst(t: T, args: &[T]) -> T {
    if args.is_empty() { return t }
    match t {
        Ty::Param(i) => args[*i as usize],
        Ty::Un(k, x) => { let y = subst(x, args); if std::ptr::eq(*x, y) { t } else { un(*k, y) } }
        Ty::Struct(d, a) if !a.is_empty() => structure(*d, &a.iter().map(|x| subst(x, args)).collect::<Vec<_>>()),
        _ => t,
    }
}
fn unifie(p: T, t: T, s: &mut [Option<T>]) -> bool { // `p` cite les paramètres à deviner, `t` est connu
    match (p, t) {
        (Ty::Param(i), _) => match s[*i as usize] { Some(x) => x == t, None => { s[*i as usize] = Some(t); true } },
        (Ty::Un(a, x), Ty::Un(b, y)) => a == b && unifie(x, y, s),
        (Ty::Struct(a, x), Ty::Struct(b, y)) => a == b && x.iter().zip(*y).all(|(x, y)| unifie(x, y, s)),
        _ => p == t,
    }
}
pub fn copie(t: T) -> bool { matches!(t, Ty::Int | Ty::Bool | Ty::Un(K::Ref, _)) }

pub struct Champs<'a> { pub nom: &'a str, pub pos: Pos, fichier: usize, debut: usize, pub params: Vec<&'a str>, pub champs: Vec<(&'a str, T)> }
pub struct Sig<'a> { pub nom: &'a str, pub fichier: usize, clauses: Option<usize>, debut: usize, corps: usize, pub params: Vec<T>, pub generiques: Vec<&'a str> }
// Les fichiers se suivent dans un seul texte, chacun fini par sa marge : une position suffit donc à dire où l'on est.
pub struct Fichier { pub nom: String, pub debut: usize, pub code: usize, pub fin: usize, pub utilise: Vec<usize> } // code : après les `using`
#[derive(Default)]
pub struct Noms<'a> { pub fonctions: HashMap<&'a str, u32>, types: HashMap<&'a str, u32> } // ceux d'un fichier
pub struct Prog<'a> {
    pub src: &'a str, fichiers: &'a [Fichier], pub noms: Vec<Noms<'a>>, pub defs: Vec<Champs<'a>>, pub sigs: Vec<Sig<'a>>,
    pub contrats: Vec<Arbre<'a>>, pub corps: Vec<Arbre<'a>>,
    pub groupe: Vec<u32>, pub verrou: Vec<bool>, // fonctions qui s'appellent en rond ; fonctions qui peuvent prendre un `lock`
}

impl<'a> Prog<'a> {
    pub fn champ(&self, t: T, i: u32) -> T { let Ty::Struct(d, args) = t else { unreachable!() }; subst(self.defs[*d as usize].champs[i as usize].1, args) }
    pub fn apres(&self, t: T, p: Pas) -> T { match (p, t) { (Pas::Champ(i), _) => self.champ(t, i), (Pas::Octet(_), _) => &Ty::Int, (_, Ty::Un(_, x)) => x, _ => unreachable!() } }
    // Un nom se cherche dans son fichier, puis dans ceux que ce fichier utilise, sans aller plus loin.
    fn trouve(&self, fichier: usize, nom: &str, p: Pos, dans: for<'x> fn(&'x Noms<'a>) -> &'x HashMap<&'a str, u32>) -> Res<Option<u32>> {
        if let Some(&k) = dans(&self.noms[fichier]).get(nom) { return Ok(Some(k)) }
        let mut r = None;
        for &u in &self.fichiers[fichier].utilise {
            let Some(&k) = dans(&self.noms[u]).get(nom) else { continue };
            if let Some((j, v)) = r && j != k { let f: &Fichier = &self.fichiers[v]; return err(p, format!("`{nom}` existe dans `{}` et dans `{}` : impossible de choisir", f.nom, self.fichiers[u].nom)) }
            r = Some((k, u));
        }
        Ok(r.map(|r| r.0))
    }
    // Cherche dans un type et dans les champs de ses structures. `f` tranche, ou rend `None` pour regarder plus loin.
    pub fn contient(&self, t: T, f: &dyn Fn(T) -> Option<bool>) -> bool { self.cherche(t, f, &mut vec![]) }
    fn cherche(&self, t: T, f: &dyn Fn(T) -> Option<bool>, vus: &mut Vec<T>) -> bool {
        if let Some(b) = f(t) { return b }
        match t {
            Ty::Un(_, x) => self.cherche(x, f, vus),
            Ty::Struct(d, _) if !vus.contains(&t) && vus.len() < 500 => { vus.push(t); (0..self.defs[*d as usize].champs.len()).any(|i| self.cherche(self.champ(t, i as u32), f, vus)) }
            _ => false,
        }
    }
    pub fn a_ref(&self, t: T) -> bool { !matches!(t, Ty::Int | Ty::Bool | Ty::Text) && self.contient(t, &|t| matches!(t, Ty::Un(K::Ref | K::Mut, _)).then_some(true)) }
    fn clonable(&self, t: T) -> bool {
        !self.contient(t, &|t| match t { Ty::Un(K::Rc | K::Arc | K::Ref, _) => Some(false), Ty::Un(K::Refcell | K::Mutex | K::Mut, _) | Ty::Param(_) => Some(true), _ => None })
    }
    fn entre_threads(&self, t: T) -> bool { !self.contient(t, &|t| matches!(t, Ty::Un(K::Rc | K::Cell | K::Refcell, _) | Ty::Param(_)).then_some(true)) }
    pub fn montre(&self, t: T, g: &[&str]) -> String {
        match t {
            Ty::Int => "int".into(), Ty::Bool => "bool".into(), Ty::Text => "text".into(), Ty::Param(i) => g.get(*i as usize).unwrap_or(&"?").to_string(),
            Ty::Un(k, x) => ["vec ", "box ", "rc ", "arc ", "cell ", "refcell ", "mutex ", "&", "&mut "][*k as usize].to_string() + &self.montre(x, g),
            Ty::Struct(d, a) => { let n = self.defs[*d as usize].nom; if a.is_empty() { n.into() } else { format!("{n}[{}]", a.iter().map(|x| self.montre(x, g)).collect::<Vec<_>>().join(", ")) } }
        }
    }
    fn enveloppe(&self, k: K, t: T, p: Pos) -> Res<T> {
        if let Ty::Un(K::Mut, _) = t { return err(p, "un `&mut` ne se range nulle part : seule une référence `&` peut être rangée") }
        if k == K::Cell && !matches!(t, Ty::Int | Ty::Bool) { return err(p, "`cell` ne contient que `int` ou `bool` : pour le reste, `refcell`") }
        if matches!(k, K::Mut | K::Refcell | K::Mutex) && self.a_ref(t) {
            return err(p, "ni `&mut`, ni `refcell`, ni `mutex` sur un type qui contient une référence : elle pourrait y être remplacée par une autre qui vit moins longtemps");
        }
        Ok(un(k, t))
    }
    fn sain(&self, t: T, p: Pos) -> Res<()> { // revérifie un type une fois toutes les structures connues
        match t {
            Ty::Un(k, x) => { self.enveloppe(*k, x, p)?; self.sain(x, p) }
            Ty::Struct(_, a) => {
                for x in *a { self.sain(x, p)? }
                if a.iter().any(|x| self.a_ref(x)) && self.contient(t, &|t| matches!(t, Ty::Un(K::Refcell | K::Mutex, _)).then_some(true)) { return err(p, "`refcell` ou `mutex` sur un type qui contient une référence") }
                let mut n = 0;
                if self.trop_gros(t, &mut n) { return err(p, "type trop gros : passer par un `vec`") }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    fn trop_gros(&self, t: T, n: &mut u32) -> bool {
        *n += 1;
        *n > 5000 || match t { Ty::Un(K::Vec, _) => false, Ty::Un(_, x) => self.trop_gros(x, n), Ty::Struct(d, _) => (0..self.defs[*d as usize].champs.len()).any(|i| self.trop_gros(self.champ(t, i as u32), n)), _ => false }
    }
}

// Composantes fortement connexes (Tarjan) : même numéro = on peut aller de l'un à l'autre et revenir.
pub fn composantes(suivants: &[Vec<u32>]) -> Vec<u32> {
    struct E<'x> { s: &'x [Vec<u32>], vu: Vec<u32>, bas: Vec<u32>, comp: Vec<u32>, pile: Vec<u32>, n: u32 }
    fn va(e: &mut E, u: usize) {
        e.n += 1; (e.vu[u], e.bas[u]) = (e.n, e.n); e.pile.push(u as u32);
        for &v in &e.s[u] {
            let v = v as usize;
            if e.vu[v] == 0 { va(e, v); e.bas[u] = e.bas[u].min(e.bas[v]) } else if e.comp[v] == u32::MAX { e.bas[u] = e.bas[u].min(e.vu[v]) }
        }
        if e.bas[u] == e.vu[u] { while let Some(v) = e.pile.pop() { e.comp[v as usize] = u as u32; if v as usize == u { break } } }
    }
    let n = suivants.len();
    let mut e = E { s: suivants, vu: vec![0; n], bas: vec![0; n], comp: vec![u32::MAX; n], pile: vec![], n: 0 };
    for u in 0..n { if e.vu[u] == 0 { va(&mut e, u) } }
    e.comp
}

// ───────────────────────────── Lexer SIMD ─────────────────────────────
// Le source se lit par blocs de 64 octets, 16 à la fois. Chaque bloc donne des masques d'un bit par octet : débuts de mots,
// intérieurs de mots, signes doubles (`<=`, `..`), caractères à part (`#`, `"`, la fin). Trouver le mot suivant et sa fin
// prend alors deux instructions, sans tester les caractères un par un ni deviner s'il vient un nom, un blanc ou un signe.
#[cfg(all(target_arch = "x86_64", not(portable)))]
mod simd {
    use std::arch::x86_64::*;
    #[derive(Clone, Copy)]
    pub struct V(__m128i);
    #[allow(unused_unsafe)] // SAFETY : SSE2 existe sur tout x86-64 ; `lit` reçoit bien 16 octets
    impl V {
        #[inline(always)] pub fn lit(s: &[u8; 16]) -> V { V(unsafe { _mm_loadu_si128(s.as_ptr().cast()) }) }
        #[inline(always)] pub fn est(self, c: u8) -> V { V(unsafe { _mm_cmpeq_epi8(self.0, _mm_set1_epi8(c as i8)) }) }
        #[inline(always)] pub fn entre(self, a: u8, b: u8) -> V { V(unsafe { _mm_and_si128(_mm_cmpgt_epi8(self.0, _mm_set1_epi8(a as i8 - 1)), _mm_cmplt_epi8(self.0, _mm_set1_epi8(b as i8 + 1))) }) }
        #[inline(always)] pub fn minuscule(self) -> V { V(unsafe { _mm_or_si128(self.0, _mm_set1_epi8(32)) }) }
        #[inline(always)] pub fn accent(self) -> V { V(unsafe { _mm_cmplt_epi8(self.0, _mm_setzero_si128()) }) }
        #[inline(always)] pub fn ou(self, o: V) -> V { V(unsafe { _mm_or_si128(self.0, o.0) }) }
        #[inline(always)] pub fn bits(self) -> u64 { unsafe { _mm_movemask_epi8(self.0) as u64 } }
    }
}
#[cfg(not(all(target_arch = "x86_64", not(portable))))]
mod simd { // mêmes opérations en Rust ordinaire, pour les autres processeurs
    #[derive(Clone, Copy)]
    pub struct V([u8; 16]);
    impl V {
        pub fn lit(s: &[u8; 16]) -> V { V(*s) }
        fn par(self, f: impl Fn(u8) -> bool) -> V { V(self.0.map(|c| if f(c) { 255 } else { 0 })) }
        pub fn est(self, c: u8) -> V { self.par(|x| x == c) }
        pub fn entre(self, a: u8, b: u8) -> V { self.par(|x| a <= x && x <= b) }
        pub fn minuscule(self) -> V { V(self.0.map(|c| c | 32)) }
        pub fn accent(self) -> V { self.par(|x| x >= 128) }
        pub fn ou(self, o: V) -> V { V(std::array::from_fn(|i| self.0[i] | o.0[i])) }
        pub fn bits(self) -> u64 { self.0.iter().enumerate().fold(0, |m, (i, &c)| m | (c as u64 >> 7) << i) }
    }
}
use simd::V;

pub const MARGE: usize = 64; // octets nuls à mettre après le source : un bloc entier se lit toujours
#[inline(always)]
fn masque(s: &[u8], b: usize, f: impl Fn(V) -> V) -> u64 {
    let (morceaux, _) = s[b..b + 64].as_chunks::<16>();
    morceaux.iter().enumerate().fold(0, |m, (k, c)| m | f(V::lit(c)).bits() << (16 * k))
}
fn du_mot(v: V) -> V { v.minuscule().entre(b'a', b'z').ou(v.entre(b'0', b'9')).ou(v.est(b'_')).ou(v.accent()) }
fn blanc(v: V) -> V { v.est(b' ').ou(v.est(b'\n')).ou(v.est(b'\r')).ou(v.est(b'\t')) }
fn fin_ligne(s: &[u8], i: usize) -> usize {
    let (mut b, mut filtre) = (i & !63, !0 << (i & 63));
    loop {
        let m = masque(s, b, |v| v.est(b'\n').ou(v.est(0))) & filtre;
        if m != 0 { return b + m.trailing_zeros() as usize }
        (b, filtre) = (b + 64, !0);
    }
}
fn fin_texte(s: &[u8], mut i: usize) -> Option<usize> { // juste après le guillemet fermant ; rien si la ligne finit avant
    i += 1;
    while !matches!(s[i], b'"' | b'\n' | 0) { i += 1 + (s[i] == b'\\' && s[i + 1] != 0) as usize }
    (s[i] == b'"').then_some(i + 1)
}
fn traduit(t: &str) -> Option<String> { // échappements d'un texte ; rien si l'un d'eux n'existe pas
    let (mut r, mut c) = (String::new(), t.chars());
    while let Some(x) = c.next() { r.push(if x != '\\' { x } else { match c.next()? { 'n' => '\n', 't' => '\t', '"' => '"', '\\' => '\\', _ => return None } }) }
    Some(r)
}

// Un mot de 7 octets au plus tient dans un `u64` : le reconnaître est une seule comparaison d'entiers.
const fn cle(m: &str) -> u64 { let (b, mut i, mut c) = (m.as_bytes(), 0, 0); while i < b.len() { c |= (b[i] as u64) << (8 * i); i += 1 } c }
#[inline(always)]
pub fn debut(s: &[u8], a: usize, f: usize) -> u64 { // la clé du mot s[a..f] ; au-delà de 8 octets, elle ne ressemble à aucun mot réservé
    const COUPE: [u64; 9] = [0, 0xFF, 0xFFFF, 0xFF_FFFF, 0xFFFF_FFFF, 0xFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF, 0xFF_FFFF_FFFF_FFFF, !0];
    u64::from_le_bytes(*s[a..].first_chunk().unwrap()) & COUPE[(f - a).min(8)]
}
macro_rules! mots_reserves { ($($n:ident $m:literal)*) => { $(const $n: u64 = cle($m);)* fn reserve(c: u64) -> bool { matches!(c, $($n)|*) } #[cfg(test)] pub const RESERVES: &[&str] = &[$($m),*]; } }
mots_reserves! { USING "using" FUNC "func" TYPE "type" REQUIRE "require" ENSURE "ensure" KEEP "keep" DOWN "down" ALL "all" IN "in" VAL "val" IF "if" ELSE "else" WHILE "while"
    RET "ret" WRITE "write" PUSH "push" POP "pop" APPEND "append" SWAP "swap" LOCK "lock" PAR "par" TRUE "true" FALSE "false" AND "and" OR "or" NOT "not"
    BOX "box" RC "rc" ARC "arc" CELL "cell" REFCELL "refcell" MUTEX "mutex" MUT "mut" CLONE "clone" OLD "old" INT "int" BOOL "bool" TEXT "text" VEC "vec" LEN "len"
    MAXINT "maxint" MININT "minint" }
fn preuve(c: u64) -> bool { matches!(c, REQUIRE | ENSURE | DOWN | WRITE) } // ce qui peut précéder `func`

pub struct Lexer<'a> { src: &'a str, s: &'a [u8], i: usize, fin: usize, a: usize, cle: u64, bloc: usize, reste: u64, mots: u64, doubles: u64, a_part: u64 } // reste : débuts de mots pas encore lus dans le bloc
impl<'a> Lexer<'a> {
    pub fn neuf(src: &'a str, i: usize) -> Self { // `src` finit par MARGE octets nuls
        let mut l = Lexer { src, s: src.as_bytes(), i, fin: 0, a: 0, cle: 0, bloc: usize::MAX, reste: 0, mots: 0, doubles: 0, a_part: 0 };
        l.va(i); l.avance(); l
    }
    fn examine(&mut self, b: usize) {
        let (mut mots, mut blancs, mut egal, mut compare, mut point, mut a_part) = (0, 0, 0, 0, 0, 0);
        for (k, c) in self.s[b..b + 64].as_chunks::<16>().0.iter().enumerate() {
            let (v, k) = (V::lit(c), 16 * k);
            let e = v.est(b'=');
            mots |= du_mot(v).bits() << k; blancs |= blanc(v).bits() << k; egal |= e.bits() << k; point |= v.est(b'.').bits() << k;
            compare |= v.est(b'<').ou(v.est(b'>')).ou(v.est(b'!')).ou(e).bits() << k; a_part |= v.est(b'#').ou(v.est(b'"')).ou(v.est(0)).bits() << k;
        }
        let (avant, apres) = (if b > 0 { self.s[b - 1] } else { 0 }, *self.s.get(b + 64).unwrap_or(&0));
        let coupe = (self.bloc.wrapping_add(64) == b) as u64 & self.doubles >> 63; // le bloc d'avant finit sur la moitié d'un signe double
        let mut d = (compare & (egal >> 1 | ((apres == b'=') as u64) << 63) | point & (point >> 1 | ((apres == b'.') as u64) << 63)) & !coupe;
        if d & d << 1 != 0 { let mut k = 0; while k < 63 { if d >> k & 1 == 1 { d &= !(2 << k); } k += 1 } } // `===` se lit `==` puis `=`
        let commence = matches!(avant, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | 128..) as u64; // un mot commencé dans le bloc d'avant
        self.reste = !(blancs | mots & (mots << 1 | commence) | d << 1 | coupe);
        (self.bloc, self.mots, self.doubles, self.a_part) = (b, mots, d, a_part);
    }
    fn va(&mut self, i: usize) { if i & !63 != self.bloc { self.examine(i & !63) } self.reste &= !0 << (i & 63) }
    #[inline]
    fn avance(&mut self) {
        self.fin = self.i;
        loop {
            while self.reste == 0 { self.examine(self.bloc + 64) }
            let k = self.reste.trailing_zeros() as usize;
            self.reste &= self.reste - 1;
            let (a, n) = (self.bloc + k, (self.mots >> k).trailing_ones() as usize);
            let mut f = a + n.max(1 + (self.doubles >> k & 1) as usize); // un signe fait un octet, ou deux
            if self.a_part >> k & 1 == 1 {
                match self.s[a] {
                    b'#' => { self.va(fin_ligne(self.s, a)); continue }
                    b'"' => { f = fin_texte(self.s, a).unwrap_or(a + 1); self.va(f) }
                    _ => { f = a; self.reste |= 1 << k } // la fin, autant de fois qu'on la demande
                }
            } else if k + n == 64 { // le mot continue dans le bloc suivant
                loop { self.examine(self.bloc + 64); let n = self.mots.trailing_ones() as usize; f += n; if n < 64 { break } }
            }
            (self.a, self.i) = (a, f);
            self.cle = debut(self.s, a, f);
            return;
        }
    }
    fn mot(&self) -> &'a str { &self.src[self.a..self.i] }
    fn ici(&self) -> Pos { 2 * self.a as Pos + 1 }
    fn apres(&self) -> Pos { 2 * self.fin as Pos }
    #[inline(always)] fn mange(&mut self, m: &str) -> bool { let ok = self.cle == cle(m); if ok { self.avance() } ok }
    #[inline(always)] fn veut(&mut self, m: &str) -> Res<()> { if self.mange(m) { Ok(()) } else { self.manque(m) } }
    #[cold] fn manque(&self, m: &str) -> Res<()> { err(self.ici(), format!("`{m}` attendu, `{}` trouvé", self.mot())) }
    fn nom(&mut self) -> Res<&'a str> {
        let c = self.s[self.a];
        if !(c.is_ascii_alphabetic() || c == b'_' || c >= 128) || reserve(self.cle) { return err(self.ici(), format!("nom attendu, `{}` trouvé", self.mot())) }
        let m = self.mot(); self.avance(); Ok(m)
    }
    // Va à la `{` qui suit, puis juste après la `}` qui la ferme, sans rien analyser. Rend la place de la `{`.
    fn saute(&mut self) -> Res<usize> {
        let (s, mut i, mut n, mut debut) = (self.s, self.a, 0, 0);
        loop {
            let (b, filtre) = (i & !63, !0u64 << (i & 63));
            let [o, f, x] = [masque(s, b, |v| v.est(b'{')), masque(s, b, |v| v.est(b'}')), masque(s, b, |v| v.est(b'#').ou(v.est(b'"')).ou(v.est(0)))].map(|m| m & filtre);
            i = b + 64;
            if x == 0 && n > f.count_ones() { n = n + o.count_ones() - f.count_ones(); continue } // le bloc ne peut pas tout refermer
            let mut m = o | f | x;
            while m != 0 {
                let k = b + m.trailing_zeros() as usize; m &= m - 1;
                match s[k] {
                    b'{' => { if n == 0 { debut = k } n += 1 }
                    b'}' if n == 0 => return err(2 * k as Pos + 1, "`{` attendu, `}` trouvé"),
                    b'}' => { n -= 1; if n == 0 { self.i = k + 1; self.va(k + 1); self.avance(); return Ok(debut) } }
                    b'#' => { i = fin_ligne(s, k); break }
                    b'"' => match fin_texte(s, k) { Some(f) => { i = f; break } None => return err(2 * k as Pos + 1, "texte jamais fermé : `\"` manquant") },
                    _ if n == 0 => return err(2 * k as Pos + 1, "`{` attendu"),
                    _ => return err(2 * debut as Pos + 1, "bloc jamais fermé : `}` manquant"),
                }
            }
        }
    }
}

// Les mots d'un texte à partir de `i`, sans blancs ni commentaires : place, mot, et si c'est un nom.
pub fn mots(src: &str, i: usize) -> impl Iterator<Item = (usize, &str, bool)> {
    let mut l = Lexer::neuf(src, i);
    std::iter::from_fn(move || {
        if l.s[l.a] == 0 { return None }
        let (a, c) = (l.a, l.cle);
        Some(match l.nom() { Ok(m) => (a, m, true), _ => { let m = l.mot(); l.avance(); debug_assert!(c != 0); (a, m, false) } })
    })
}

// ───────────────────────────── Arbre typé ─────────────────────────────
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op { Ou, Et, Eq, Ne, Lt, Le, Gt, Ge, Plus, Moins, Fois, Div, Mod }
impl Op { pub fn nom(self) -> &'static str { ["or", "and", "==", "!=", "<", "<=", ">", ">=", "+", "-", "*", "/", "%"][self as usize] } }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum N {
    Vide, Int(i64), Bool(bool), Texte(u32), Bin(Op, Id, Id), Non(Id), Tous(u32, Id, Id, Id), Old(Id), Len(Id),
    Place(u32, L), Cite(Id), Ref(bool, Id, Id), // Cite : un texte lu sur place. Ref : exclusif ?, place, `val` de la valeur temporaire à exécuter avant (ou 0)
    Clone(Id), Pop(Id), New(K, Id), Rep(Id, Id), Liste(L), Construit(L),
    Val(u32, Id), Set(Id, Id), Swap(Id, Id), Push(Id, Id), Append(Id, L), Write(L), If(Id, Id, Id), While(Id, L, Id, Id), // condition, keep, down, corps
    Call(u32, L, u32), Ret, Lock(u32, Id, Id), Par(L), Bloc(L, u32, u32), Clause(Id, Pos), // Lock : la variable d'avant tient le verrou. Clause : expression, fin de son texte
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pas { Deref(K), Champ(u32), Case(Id), Octet(Id) } // un pas vers l'intérieur d'une variable

#[derive(Default)]
pub struct Arbre<'a> {
    pub n: Vec<N>, pub pos: Vec<Pos>, pub t: Vec<T>, pub listes: Vec<Id>, pub pas: Vec<Pas>, pub textes: Vec<String>, pub versions: Vec<Vec<T>>,
    pub noms: Vec<&'a str>, pub tv: Vec<T>, pub dernier: Vec<Pos>, // par variable : nom, type, dernière mention
    pub params: usize, pub req: L, pub ens: L, pub down: Id, pub affiche: Pos, pub racine: Id, pub appels: Vec<u32>, pub verrou: bool, pub vieux: bool,
}
impl Arbre<'_> {
    pub fn liste(&self, l: L) -> &[Id] { &self.listes[l.0 as usize..l.1 as usize] }
    pub fn chemin(&self, l: L) -> &[Pas] { &self.pas[l.0 as usize..l.1 as usize] }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode { Corps, Require, Ensure, Keep }
struct Parser<'a, 'g> { l: Lexer<'a>, g: &'g Prog<'a>, fichier: usize, x: Arbre<'a>, generiques: Vec<&'a str>, portee: Vec<(&'a str, u32)>, mode: Mode, vieux: bool, lies: Vec<u32> }
impl<'a> Deref for Parser<'a, '_> { type Target = Lexer<'a>; fn deref(&self) -> &Lexer<'a> { &self.l } }
impl<'a> DerefMut for Parser<'a, '_> { fn deref_mut(&mut self) -> &mut Lexer<'a> { &mut self.l } }

// ───────────────────────────── Les lectures ─────────────────────────────
pub fn utilise(src: &str, debut: usize) -> Res<(usize, Vec<(Pos, String)>)> { // 0. les `using` d'un fichier : `a.b` y désigne a/b.jnv
    let (mut l, mut v) = (Lexer::neuf(src, debut), vec![]);
    while l.mange("using") {
        let (p, mut nom) = (l.ici(), l.nom()?.to_string());
        while l.mange(".") { nom.push('/'); nom.push_str(l.nom()?) }
        v.push((p, nom + ".jnv"));
    }
    Ok((l.a, v))
}
pub fn sommaire<'a>(src: &'a str, fichiers: &'a [Fichier]) -> Res<Prog<'a>> { // 1. les noms de tous les fichiers, sans analyser ni contrat ni corps
    let mut g = Prog { src, fichiers, noms: vec![], defs: vec![], sigs: vec![], contrats: vec![], corps: vec![], groupe: vec![], verrou: vec![] };
    for (fichier, x) in fichiers.iter().enumerate() {
        let (mut l, mut noms) = (Lexer::neuf(src, x.code), Noms::default());
        loop {
            let clauses = preuve(l.cle).then_some(l.a);
            if clauses.is_some() { // ni accolade ni `func` dans un contrat : sa fonction est au premier `func` qui suit
                while !matches!(l.cle, FUNC | TYPE | USING) && !matches!(l.s[l.a], b'{' | b'}' | 0) { let seul = l.cle == WRITE; l.avance(); if seul && l.cle != FUNC && !preuve(l.cle) { l.manque("func")? } }
                if l.cle != FUNC { l.manque("func")? }
            }
            let f = l.cle == FUNC;
            if !f && l.cle != TYPE { break }
            l.avance();
            let (pos, nom, debut) = (l.ici(), l.nom()?, l.a);
            let corps = l.saute()?;
            if f {
                if noms.fonctions.insert(nom, g.sigs.len() as u32).is_some() { return err(pos, format!("`{nom}` est déjà définie")) }
                g.sigs.push(Sig { nom, fichier, clauses, debut, corps, params: vec![], generiques: vec![] });
            } else {
                if noms.types.insert(nom, g.defs.len() as u32).is_some() { return err(pos, format!("le type `{nom}` est déjà défini")) }
                g.defs.push(Champs { nom, pos, fichier, debut, params: vec![], champs: vec![] });
            }
        }
        if l.cle == USING { return err(l.ici(), "`using` se place en tête du fichier, avant tout `type` et tout `func`") }
        if l.a != x.fin { return err(l.ici(), format!("`func` attendu (ou `type`), `{}` trouvé", l.mot())) }
        g.noms.push(noms);
    }
    Ok(g)
}
pub fn types(g: &mut Prog) -> Res<()> { // 2. les structures
    for k in 0..g.defs.len() { let r = Parser::neuf(g, g.defs[k].fichier, g.defs[k].debut).generiques()?; g.defs[k].params = r }
    for k in 0..g.defs.len() {
        let mut p = Parser::neuf(g, g.defs[k].fichier, g.defs[k].debut);
        p.generiques = p.generiques()?; p.veut("{")?;
        let mut v: Vec<(&str, T)> = vec![];
        while !p.mange("}") {
            let (q, x) = (p.ici(), p.nom()?);
            if v.iter().any(|c| c.0 == x) { return err(q, format!("le champ `{x}` est déjà défini")) }
            p.veut(":")?; v.push((x, p.ty()?));
            if p.cle != cle("}") { p.veut(",")? }
        }
        g.defs[k].champs = v;
    }
    // Un type doit avoir une taille et une première valeur ; un `rc` ne doit jamais pouvoir revenir à lui-même.
    const DANS_VEC: u8 = 1; const POINTEUR: u8 = 2; const COMPTE: u8 = 4; const VERROU: u8 = 8;
    fn aretes(t: T, d: u8, v: &mut Vec<(T, u8)>) {
        match t {
            Ty::Un(k, x) => aretes(x, d | match k { K::Vec => DANS_VEC, K::Rc | K::Arc => POINTEUR | COMPTE, K::Box | K::Ref | K::Mut => POINTEUR, K::Refcell | K::Mutex => VERROU, K::Cell => 0 }, v),
            Ty::Struct(..) => v.push((t, d)), _ => {}
        }
    }
    let mut noeuds: Vec<T> = (0..g.defs.len()).map(|d| structure(d as u32, &(0..g.defs[d].params.len()).map(|i| interne(Ty::Param(i as u32))).collect::<Vec<_>>())).collect();
    let mut connus: HashMap<T, u32> = noeuds.iter().enumerate().map(|(i, &t)| (t, i as u32)).collect();
    let (mut a, mut u) = (vec![], 0);
    while u < noeuds.len() {
        let Ty::Struct(d, _) = noeuds[u] else { unreachable!() };
        let d = &g.defs[*d as usize];
        if noeuds.len() > 4 * g.defs.len() + 1000 { return err(d.pos, format!("`{}` contient une suite sans fin de types différents", d.nom)) }
        let mut v = vec![];
        for i in 0..d.champs.len() { aretes(g.champ(noeuds[u], i as u32), 0, &mut v) }
        for (t, d) in v { let n = *connus.entry(t).or_insert_with(|| { noeuds.push(t); noeuds.len() as u32 - 1 }); a.push((u as u32, n, d)) }
        u += 1;
    }
    let boucle = |sauf: u8| -> Vec<(u32, u32, u8)> { // arêtes prises dans un cycle qui évite `sauf`
        let mut s = vec![vec![]; noeuds.len()];
        for &(u, v, d) in &a { if d & sauf == 0 { s[u as usize].push(v) } }
        let c = composantes(&s);
        a.iter().filter(|(u, v, d)| d & sauf == 0 && c[*u as usize] == c[*v as usize]).map(|&(u, _, d)| (u, c[u as usize], d)).collect()
    };
    let nom = |u: u32| { let Ty::Struct(d, _) = noeuds[u as usize] else { unreachable!() }; let d = &g.defs[*d as usize]; (d.pos, d.nom) };
    if let Some(e) = boucle(DANS_VEC | POINTEUR).first() { let (p, n) = nom(e.0); return err(p, format!("`{n}` se contient elle-même : taille infinie")) }
    if let Some(e) = boucle(DANS_VEC).first() { let (p, n) = nom(e.0); return err(p, format!("`{n}` ne pourrait jamais être construite : il en faudrait déjà une ; passer par un `vec`, qui peut être vide")) }
    let ronds = boucle(0);
    if let Some(e) = ronds.iter().find(|e| e.2 & COMPTE != 0 && ronds.iter().any(|f| f.1 == e.1 && f.2 & VERROU != 0)) {
        let (p, n) = nom(e.0); return err(p, format!("`{n}` pourrait former un cycle de `rc`, jamais libéré : retirer le `rc` ou le `refcell`"));
    }
    for d in &g.defs { for c in &d.champs { g.sain(c.1, d.pos)? } }
    for &t in &noeuds { let mut n = 0; if g.trop_gros(t, &mut n) { return err(g.defs[0].pos, "type trop gros : passer par un `vec`") } }
    Ok(())
}
pub fn contrat<'a>(g: &Prog<'a>, k: usize) -> Res<(Vec<&'a str>, Arbre<'a>)> { // 3. paramètres, `require`, `ensure` et `down` de la fonction k
    let mut p = Parser::neuf(g, g.sigs[k].fichier, g.sigs[k].debut);
    p.generiques = p.generiques()?; p.veut("(")?;
    while !p.mange(")") {
        let x = p.nom()?; p.veut(":")?;
        let q = p.ici();
        if !p.mange("&") { return err(q, format!("`{x}` se passe par référence : écrire `&` ou `&mut` devant son type")) }
        let k = if p.mange("mut") { K::Mut } else { K::Ref };
        let t = p.ty()?; let t = g.enveloppe(k, t, q)?; p.declare(x, t);
        if p.cle != cle(")") { p.veut(",")? }
    }
    if p.cle == cle(":") { return err(p.ici(), "une fonction ne renvoie rien : écrire le résultat dans un argument `&mut`") }
    p.x.params = p.x.noms.len();
    if preuve(p.cle) { return err(p.ici(), format!("`{}` se place avant `func`", p.mot())) }
    if p.cle != cle("{") { p.veut("{")? }
    let (mut req, mut ens) = (vec![], vec![]);
    if let Some(i) = g.sigs[k].clauses { // les paramètres sont connus : revenir lire ce qui précède `func`
        p.l = Lexer::neuf(g.src, i);
        loop {
            match p.cle {
                REQUIRE => req.push(p.clause(Mode::Require, &Ty::Bool)?), ENSURE => ens.push(p.clause(Mode::Ensure, &Ty::Bool)?),
                DOWN if p.x.down == 0 => p.x.down = p.clause(Mode::Require, &Ty::Int)?, WRITE if p.x.affiche == 0 => { p.x.affiche = p.ici(); p.avance() } FUNC => break, _ => p.manque("func")?,
            }
        }
    }
    p.x.req = p.liste(&req); p.x.ens = p.liste(&ens);
    Ok((p.generiques, p.x))
}
pub fn corps<'a>(g: &Prog<'a>, k: usize) -> Res<Arbre<'a>> { // 4. le corps de la fonction k
    let (s, c) = (&g.sigs[k], &g.contrats[k]);
    let mut p = Parser::neuf(g, s.fichier, s.corps);
    p.generiques = s.generiques.clone();
    for i in 0..c.params { p.declare(c.noms[i], c.tv[i]); }
    p.x.params = c.params; p.x.racine = p.bloc()?;
    // `write` avant `func` dit vrai, dans les deux sens. Le contrat de chaque fonction appelée suffit à le savoir ; `main` n'annonce rien.
    let libre = |k: usize| g.sigs[k].nom == "main";
    let premier = p.x.n.iter().zip(&p.x.pos).filter(|(n, _)| match **n { N::Write(_) => true, N::Call(v, ..) => v as usize != k && (g.contrats[v as usize].affiche != 0 || libre(v as usize)), _ => false }).min_by_key(|x| *x.1);
    match premier {
        Some((n, &q)) if c.affiche == 0 && !libre(k) => {
            let par = if let N::Call(v, ..) = *n { format!(" en appelant `{}`,", g.sigs[v as usize].nom) } else { String::new() };
            return err(q, format!("`{}` affiche du texte{par} sans l'annoncer : écrire `write` avant `func`", s.nom));
        }
        None if c.affiche != 0 => return err(c.affiche, format!("`write` en trop : `{}` n'affiche rien", s.nom)),
        _ => {}
    }
    Ok(p.x)
}
pub fn graphe(g: &mut Prog) { // qui appelle qui, une fois tous les corps lus
    let appels: Vec<Vec<u32>> = g.corps.iter().map(|c| c.appels.clone()).collect();
    g.groupe = composantes(&appels);
    let mut inverse = vec![vec![]; appels.len()];
    for (u, v) in appels.iter().enumerate() { for &v in v { inverse[v as usize].push(u) } }
    g.verrou = g.corps.iter().map(|c| c.verrou).collect();
    let mut a_voir: Vec<usize> = (0..appels.len()).filter(|&k| g.verrou[k]).collect();
    while let Some(v) = a_voir.pop() { for &u in &inverse[v] { if !g.verrou[u] { g.verrou[u] = true; a_voir.push(u) } } }
}

// ───────────────────────────── Syntaxe et types ─────────────────────────────
impl<'a, 'g> Parser<'a, 'g> {
    fn neuf(g: &'g Prog<'a>, fichier: usize, i: usize) -> Self {
        let mut p = Parser { l: Lexer::neuf(g.src, i), g, fichier, x: Arbre::default(), generiques: vec![], portee: vec![], mode: Mode::Corps, vieux: false, lies: vec![] };
        p.ajoute(N::Vide, 0, &Ty::Int); p.x.versions.push(vec![]); p
    }
    fn ajoute(&mut self, n: N, p: Pos, t: T) -> Id { self.x.n.push(n); self.x.pos.push(p); self.x.t.push(t); self.x.n.len() as Id - 1 }
    fn liste(&mut self, v: &[Id]) -> L { let a = self.x.listes.len() as u32; self.x.listes.extend(v); (a, self.x.listes.len() as u32) }
    fn declare(&mut self, x: &'a str, t: T) -> u32 {
        let s = self.x.noms.len() as u32; self.portee.push((x, s));
        self.x.noms.push(x); self.x.tv.push(t); self.x.dernier.push(0); s
    }
    fn t(&self, e: Id) -> T { self.x.t[e as usize] }
    fn montre(&self, t: T) -> String { self.g.montre(t, &self.generiques) }
    // Les variables citées depuis `debut` restent en usage jusqu'ici (boucle, affectation).
    fn prolonge(&mut self, debut: Pos, avant: usize) { let f = self.apres(); for d in &mut self.x.dernier[..avant] { if *d >= debut { *d = f } } }
    fn suite(&mut self, fin: &str, mut lit: impl FnMut(&mut Self) -> Res<Id>) -> Res<Vec<Id>> { // a, b, c fin
        let mut v = vec![];
        while !self.mange(fin) { v.push(lit(self)?); if self.cle != cle(fin) { self.veut(",")? } }
        Ok(v)
    }
    fn generiques(&mut self) -> Res<Vec<&'a str>> {
        let mut v = vec![];
        if self.mange("[") { while !self.mange("]") { v.push(self.nom()?); if self.cle != cle("]") { self.veut(",")? } } }
        Ok(v)
    }
    fn ty(&mut self) -> Res<T> {
        let p = self.ici();
        let k = match self.cle {
            INT => { self.avance(); return Ok(&Ty::Int) } BOOL => { self.avance(); return Ok(&Ty::Bool) } TEXT => { self.avance(); return Ok(&Ty::Text) }
            VEC => K::Vec, BOX => K::Box, RC => K::Rc, ARC => K::Arc, CELL => K::Cell, REFCELL => K::Refcell, MUTEX => K::Mutex,
            c if c == cle("&") => K::Ref,
            _ => {
                let Ok(x) = self.nom() else { return err(p, format!("type attendu, `{}` trouvé", self.mot())) };
                if let Some(i) = self.generiques.iter().position(|g| *g == x) { return Ok(interne(Ty::Param(i as u32))) }
                let Some(d) = self.g.trouve(self.fichier, x, p, |n| &n.types)? else { return err(p, format!("type inconnu `{x}`")) };
                let (n, mut a) = (self.g.defs[d as usize].params.len(), vec![]);
                if self.mange("[") { while !self.mange("]") { a.push(self.ty()?); if self.cle != cle("]") { self.veut(",")? } } }
                if a.len() != n { return err(p, format!("`{x}` attend {n} type(s) entre crochets, {} donné(s)", a.len())) }
                let t = structure(d, &a); self.g.sain(t, p)?; return Ok(t);
            }
        };
        self.avance();
        if k == K::Ref && self.cle == MUT { return err(p, "un `&mut` ne se range nulle part : seule une référence `&` peut être rangée") }
        let t = self.ty()?; self.g.enveloppe(k, t, p)
    }
    fn clause(&mut self, m: Mode, t: T) -> Res<Id> {
        self.avance();
        let (p, avant) = (self.ici(), std::mem::replace(&mut self.mode, m));
        let e = self.typee(0, t)?; let f = self.apres();
        self.mode = avant; Ok(self.ajoute(N::Clause(e, f), p, t))
    }

    // ── Instructions ──
    fn bloc(&mut self) -> Res<Id> { let (n, lo) = (self.portee.len(), self.x.noms.len()); self.bloc_dans(n, lo) }
    fn bloc_dans(&mut self, n: usize, lo: usize) -> Res<Id> {
        self.veut("{")?;
        let mut v = vec![];
        while self.cle != cle("}") { v.push(self.instr()?) }
        let p = self.ici();
        self.avance(); self.portee.truncate(n);
        let l = self.liste(&v); Ok(self.ajoute(N::Bloc(l, lo as u32, self.x.noms.len() as u32), p, &Ty::Int))
    }
    fn instr(&mut self) -> Res<Id> {
        let (p, c) = (self.ici(), self.cle);
        if c == cle("{") { return self.bloc() }
        if matches!(c, VAL | WRITE | RET | IF | PUSH | APPEND | SWAP | LOCK | PAR) { self.avance() }
        let n = match c {
            VAL => { let x = self.nom()?; self.veut("=")?; let e = self.valeur()?; let t = self.t(e); N::Val(self.declare(x, t), e) }
            WRITE => { let v = self.morceaux("write` affiche")?; N::Write(v) }
            RET => { if self.cle != cle("}") { return err(p, "`ret` ne renvoie rien et termine son bloc : `}` attendu juste après") } N::Ret }
            IF => {
                let (c, a) = (self.typee(0, &Ty::Bool)?, self.bloc()?);
                N::If(c, a, if !self.mange("else") { 0 } else if self.cle == IF { self.instr()? } else { self.bloc()? })
            }
            KEEP | DOWN | WHILE => { // les variables citées par `keep` et `down` servent jusqu'au bout de la boucle, comme celles du test
                let (avant, mut inv, mut down) = (self.x.noms.len(), vec![], 0);
                loop { match self.cle { KEEP => inv.push(self.clause(Mode::Keep, &Ty::Bool)?), DOWN if down == 0 => down = self.clause(Mode::Keep, &Ty::Int)?, _ => break } }
                let q = self.ici(); self.veut("while")?;
                let c = self.typee(0, &Ty::Bool)?;
                if matches!(self.cle, KEEP | DOWN) { return err(self.ici(), format!("`{}` se place avant `while`", self.mot())) }
                let (inv, b) = (self.liste(&inv), self.bloc()?);
                self.prolonge(p, avant); return Ok(self.ajoute(N::While(c, inv, down, b), q, &Ty::Int));
            }
            PUSH => { // la valeur est évaluée d'abord, la place ensuite
                let d = self.vers("push", |t| matches!(t, Ty::Un(K::Vec, _)))?; self.veut(",")?;
                let (q, e) = (self.ici(), self.valeur()?);
                if un(K::Vec, self.t(e)) != self.t(d) { return err(q, format!("valeur de mauvais type : `{}` dans un `{}`", self.montre(self.t(e)), self.montre(self.t(d)))) }
                self.prolonge(p, self.x.noms.len()); let f = self.apres(); return Ok(self.ajoute(N::Push(d, e), f, &Ty::Int));
            }
            APPEND => { let d = self.vers("append", |t| *t == Ty::Text)?; if self.cle != cle(",") { self.veut(",")? } self.avance(); let v = self.morceaux("append` ajoute")?; N::Append(d, v) }
            SWAP => {
                let a = self.a_modifier()?; self.veut(",")?; let b = self.a_modifier()?;
                if self.t(a) != self.t(b) { return err(p, "types différents de part et d'autre de `swap`") }
                let (N::Place(x, l), N::Place(y, m)) = (self.x.n[a as usize], self.x.n[b as usize]) else { unreachable!() };
                if x == y && l.1 - l.0 != m.1 - m.0 { return err(p, "les deux places de `swap` se chevauchent") }
                self.prolonge(p, self.x.noms.len()); let f = self.apres(); return Ok(self.ajoute(N::Swap(a, b), f, &Ty::Int));
            }
            LOCK => {
                let (n, lo, x) = (self.portee.len(), self.x.noms.len(), self.nom()?); self.veut("=")?;
                let (q, d) = (self.ici(), self.citee()?);
                let Some(d) = self.suit(d, |t| matches!(t, Ty::Un(K::Refcell | K::Mutex, _))) else { return err(q, "`lock` ouvre un `refcell` ou un `mutex`") };
                let Ty::Un(_, t) = self.t(d) else { unreachable!() };
                let (g, s) = (self.declare("ce `lock`", &Ty::Bool), self.declare(x, un(K::Mut, t)));
                let b = self.bloc_dans(n, lo)?;
                self.x.verrou = true; self.x.dernier[g as usize] = self.x.pos[b as usize]; N::Lock(s, d, b)
            }
            PAR => {
                self.veut("{")?;
                let mut v = vec![];
                while !self.mange("}") {
                    let (q, x) = (self.ici(), self.nom()?); self.veut("(")?;
                    let c = self.appel(x, q)?; v.push(c);
                    let N::Call(_, l, _) = self.x.n[c as usize] else { unreachable!() };
                    if let Some(a) = self.x.liste(l).iter().find(|a| !self.g.entre_threads(self.t(**a))) {
                        return err(self.x.pos[*a as usize], format!("`{}` ne se partage pas entre threads : ni `rc`, ni `cell`, ni `refcell`, ni type générique ; prendre `arc` et `mutex`", self.montre(self.t(*a))));
                    }
                }
                N::Par(self.liste(&v))
            }
            _ => {
                let x = self.nom()?;
                if self.mange("(") { return self.appel(x, p) }
                let d = self.place(x, p)?;
                if let N::Len(_) = self.x.n[d as usize] { return err(p, "une longueur ne s'affecte pas : `push` et `pop` la changent") }
                self.veut("=")?; let v = self.valeur()?;
                if self.t(d) != self.t(v) { return err(p, format!("types différents de part et d'autre de `=` : `{}` et `{}`", self.montre(self.t(d)), self.montre(self.t(v)))) }
                self.modifiable(d)?;
                self.prolonge(p, self.x.noms.len()); let f = self.apres(); return Ok(self.ajoute(N::Set(d, v), f, &Ty::Int));
            }
        };
        Ok(self.ajoute(n, p, &Ty::Int))
    }
    fn appel(&mut self, nom: &'a str, p: Pos) -> Res<Id> {
        let Some(k) = self.g.trouve(self.fichier, nom, p, |n| &n.fonctions)? else { return err(p, format!("fonction inconnue `{nom}`")) };
        let (s, v) = (&self.g.sigs[k as usize], self.suite(")", Self::valeur)?);
        if v.len() != s.params.len() { return err(p, format!("`{nom}` attend {} argument(s), {} donné(s)", s.params.len(), v.len())) }
        let mut d = vec![None; s.generiques.len()];
        for (&a, &t) in v.iter().zip(&s.params) {
            let (r, q) = (self.t(a), self.x.pos[a as usize]);
            if unifie(t, r, &mut d) { continue }
            if let Ty::Un(k, x) = t { if unifie(x, r, &mut d.clone()) { return err(q, format!("argument de `{nom}` à passer par référence : écrire `{}` devant", if *k == K::Mut { "&mut" } else { "&" })) } }
            return err(q, format!("argument de mauvais type pour `{nom}` : `{}` attendu, `{}` donné", self.g.montre(t, &s.generiques), self.montre(r)));
        }
        let v = self.liste(&v); let d = self.devine(&d, &s.generiques, p)?;
        self.x.appels.push(k);
        let i = if d.is_empty() { 0 } else { self.x.versions.push(d); self.x.versions.len() as u32 - 1 };
        Ok(self.ajoute(N::Call(k, v, i), p, &Ty::Int))
    }
    fn devine(&self, d: &[Option<T>], noms: &[&str], p: Pos) -> Res<Vec<T>> {
        d.iter().zip(noms).map(|(t, n)| t.map_or_else(|| err(p, format!("type `{n}` impossible à deviner d'après les valeurs données")), Ok)).collect()
    }
    fn morceaux(&mut self, qui: &str) -> Res<L> { // pour `write` et `append`
        let mut v = vec![];
        loop {
            let (q, e) = (self.ici(), self.expr(0)?);
            v.push(match self.texte(e) { Some(e) => e, None if matches!(self.t(e), Ty::Int | Ty::Bool) => e, _ => return err(q, format!("`{qui} un `text`, un `int` ou un `bool`, pas un `{}`", self.montre(self.t(e)))) });
            if !self.mange(",") { return Ok(self.liste(&v)) }
        }
    }

    // ── Places ──
    fn suit(&mut self, e: Id, but: impl Fn(T) -> bool) -> Option<Id> { // traverse les pointeurs jusqu'au type voulu
        let N::Place(x, l) = self.x.n[e as usize] else { return None };
        let (mut t, mut pas) = (self.t(e), vec![]);
        while !but(t) { let Ty::Un(k @ (K::Ref | K::Mut | K::Box | K::Rc | K::Arc), y) = t else { return None }; pas.push(Pas::Deref(*k)); t = y }
        if pas.is_empty() { return Some(e) }
        let a = self.x.pas.len() as u32; self.x.pas.extend_from_within(l.0 as usize..l.1 as usize); self.x.pas.extend(pas);
        Some(self.ajoute(N::Place(x, (a, self.x.pas.len() as u32)), self.x.pos[e as usize], t))
    }
    fn texte(&mut self, e: Id) -> Option<Id> { // un texte à lire sans le déplacer
        if let N::Texte(_) = self.x.n[e as usize] { return Some(e) }
        let e = self.suit(e, |t| *t == Ty::Text)?; Some(self.ajoute(N::Cite(e), self.x.pos[e as usize], &Ty::Text))
    }
    fn citee(&mut self) -> Res<Id> {
        let p = self.ici(); let x = self.nom()?; let e = self.place(x, p)?;
        if let N::Place(..) = self.x.n[e as usize] { Ok(e) } else { err(p, "une place est attendue ici, pas une longueur") }
    }
    fn a_modifier(&mut self) -> Res<Id> { let e = self.citee()?; self.modifiable(e)?; Ok(e) }
    fn vers(&mut self, qui: &str, but: impl Fn(T) -> bool) -> Res<Id> {
        let (p, e) = (self.ici(), self.citee()?);
        let Some(e) = self.suit(e, but) else { return err(p, format!("`{qui}` ne s'applique pas à un `{}`", self.montre(self.t(e)))) };
        self.modifiable(e)?; Ok(e)
    }
    fn modifiable(&self, e: Id) -> Res<()> {
        let N::Place(_, l) = self.x.n[e as usize] else { unreachable!() };
        let mut partage = false;
        for s in self.x.chemin(l) {
            match s {
                Pas::Deref(K::Cell) => return Ok(()), Pas::Deref(K::Rc | K::Arc | K::Ref) => partage = true,
                Pas::Octet(_) => return err(self.x.pos[e as usize], "un `text` ne se modifie que par `append`"), _ => {}
            }
        }
        if partage { err(self.x.pos[e as usize], "écriture à travers un pointeur partagé (`&` ou `rc`)") } else { Ok(()) }
    }
    fn dereference(&self, pas: &mut Vec<Pas>, t: T, p: Pos) -> Res<T> {
        match t {
            Ty::Un(K::Refcell | K::Mutex, _) => err(p, "le contenu d'un `refcell` ou d'un `mutex` se prend avec `lock x = … { … }`"),
            Ty::Un(K::Cell, _) if self.mode != Mode::Corps => err(p, "le contenu d'un `cell` n'est pas suivi par les preuves"),
            Ty::Un(k, x) if *k != K::Vec => { pas.push(Pas::Deref(*k)); Ok(x) }
            _ => err(p, format!("ce n'est pas un pointeur mais un `{}`", self.montre(t))),
        }
    }
    fn place(&mut self, x: &'a str, p: Pos) -> Res<Id> { // variable et chemin ; peut finir par `.len`
        let Some(&(_, s)) = self.portee.iter().rev().find(|v| v.0 == x) else { return err(p, format!("variable inconnue `{x}`")) };
        if self.vieux && s as usize >= self.x.params && !self.lies.contains(&s) { return err(p, "`old` ne vise que les paramètres") }
        self.x.dernier[s as usize] = p;
        let (mut t, mut pas, mut longueur) = (self.x.tv[s as usize], vec![], false);
        loop {
            if self.mange("^") { t = self.dereference(&mut pas, t, p)? }
            else if self.mange("[") {
                while !matches!(t, Ty::Un(K::Vec, _) | Ty::Text) { t = self.dereference(&mut pas, t, p)? }
                let e = self.typee(0, &Ty::Int)?; self.veut("]")?;
                if let Ty::Un(_, y) = t { pas.push(Pas::Case(e)); t = y } else { pas.push(Pas::Octet(e)); t = &Ty::Int }
            } else if self.mange(".") {
                if self.mange("len") { while !matches!(t, Ty::Un(K::Vec, _) | Ty::Text) { t = self.dereference(&mut pas, t, p)? } longueur = true; break }
                let (q, c) = (self.ici(), self.nom()?);
                while !matches!(t, Ty::Struct(..)) { t = self.dereference(&mut pas, t, p)? }
                let Ty::Struct(d, _) = t else { unreachable!() };
                let Some(i) = self.g.defs[*d as usize].champs.iter().position(|x| x.0 == c) else { return err(q, format!("`{}` n'a pas de champ `{c}`", self.montre(t))) };
                pas.push(Pas::Champ(i as u32)); t = self.g.champ(t, i as u32);
            } else { break }
        }
        let a = self.x.pas.len() as u32; self.x.pas.extend(pas);
        let e = self.ajoute(N::Place(s, (a, self.x.pas.len() as u32)), p, t);
        Ok(if longueur { self.ajoute(N::Len(e), p, &Ty::Int) } else { e })
    }

    // ── Expressions ──
    fn valeur(&mut self) -> Res<Id> { let e = if self.cle == POP { self.pop()? } else { self.expr(0)? }; self.deplacable(e) }
    fn pop(&mut self) -> Res<Id> { let p = self.ici(); self.avance(); let d = self.vers("pop", |t| matches!(t, Ty::Un(K::Vec, _)))?; let Ty::Un(_, t) = self.t(d) else { unreachable!() }; Ok(self.ajoute(N::Pop(d), p, t)) }
    fn deplacable(&self, e: Id) -> Res<Id> {
        if let N::Place(_, l) = self.x.n[e as usize] { if l.0 != l.1 && !copie(self.t(e)) {
            return err(self.x.pos[e as usize], "impossible de déplacer hors d'un pointeur, d'un `vec` ou d'un champ : emprunter avec `&`, copier avec `clone` ou échanger avec `swap`");
        } }
        Ok(e)
    }
    fn typee(&mut self, min: u8, t: T) -> Res<Id> {
        let e = self.expr(min)?;
        if self.t(e) == t { Ok(e) } else { err(self.x.pos[e as usize], format!("`{}` attendu, `{}` trouvé", self.montre(t), self.montre(self.t(e)))) }
    }
    fn expr(&mut self, min: u8) -> Res<Id> {
        let mut g = self.unaire()?;
        loop {
            let (p, (op, prio)) = (self.ici(), match self.cle {
                OR => (Op::Ou, 1), AND => (Op::Et, 2), c => {
                    const EQ: u64 = cle("=="); const NE: u64 = cle("!="); const LT: u64 = cle("<"); const LE: u64 = cle("<="); const GT: u64 = cle(">"); const GE: u64 = cle(">=");
                    const PL: u64 = cle("+"); const MO: u64 = cle("-"); const FO: u64 = cle("*"); const DI: u64 = cle("/"); const RE: u64 = cle("%");
                    match c { EQ => (Op::Eq, 3), NE => (Op::Ne, 3), LT => (Op::Lt, 3), LE => (Op::Le, 3), GT => (Op::Gt, 3), GE => (Op::Ge, 3),
                              PL => (Op::Plus, 4), MO => (Op::Moins, 4), FO => (Op::Fois, 5), DI => (Op::Div, 5), RE => (Op::Mod, 5), _ => return Ok(g) }
                }
            });
            if prio <= min { return Ok(g) }
            self.avance();
            let mut d = self.expr(prio)?;
            let (x, y) = (self.t(g), self.t(d));
            let t: Option<T> = match op {
                Op::Ou | Op::Et => (*x == Ty::Bool && *y == Ty::Bool).then_some(&Ty::Bool),
                Op::Eq | Op::Ne if x == y && (matches!(x, Ty::Int | Ty::Bool) || self.mode != Mode::Corps && matches!(x, Ty::Text | Ty::Param(_))) => Some(&Ty::Bool),
                Op::Eq | Op::Ne => match (self.texte(g), self.texte(d)) { (Some(a), Some(b)) => { (g, d) = (a, b); Some(&Ty::Bool) } _ => None },
                _ => (*x == Ty::Int && *y == Ty::Int).then_some(if prio == 3 { &Ty::Bool } else { &Ty::Int }),
            };
            let Some(t) = t else { return err(p, format!("opérandes incompatibles avec `{}` : `{}` et `{}`", op.nom(), self.montre(x), self.montre(y))) };
            g = self.ajoute(N::Bin(op, g, d), p, t);
        }
    }
    fn unaire(&mut self) -> Res<Id> {
        let (p, c, o) = (self.ici(), self.cle, self.s[self.a]);
        if o.is_ascii_digit() {
            let m = self.mot(); self.avance();
            return match m.parse() { Ok(k) => Ok(self.ajoute(N::Int(k), p, &Ty::Int)), _ => err(p, format!("nombre invalide `{m}`")) };
        }
        if o == b'"' && self.i > self.a + 1 {
            let Some(t) = traduit(&self.src[self.a + 1..self.i - 1]) else { return err(p, "échappement inconnu dans ce texte : il n'y a que `\\n`, `\\t`, `\\\"` et `\\\\`") };
            self.avance(); self.x.textes.push(t);
            return Ok(self.ajoute(N::Texte(self.x.textes.len() as u32 - 1), p, &Ty::Text));
        }
        if self.mode != Mode::Corps && (matches!(c, BOX | RC | ARC | CELL | REFCELL | MUTEX | VEC | CLONE | POP) || matches!(o, b'&' | b'[')) { return err(p, "un contrat ne peut ni allouer, ni emprunter") }
        let k = match c { BOX => Some(K::Box), RC => Some(K::Rc), ARC => Some(K::Arc), CELL => Some(K::Cell), REFCELL => Some(K::Refcell), MUTEX => Some(K::Mutex), _ => None };
        if let Some(k) = k {
            self.avance();
            let e = self.unaire()?; self.deplacable(e)?;
            let t = self.g.enveloppe(k, self.t(e), p)?; return Ok(self.ajoute(N::New(k, e), p, t));
        }
        match c {
            VEC => { let t = self.ty()?; return Ok(self.ajoute(N::Liste((0, 0)), p, t)) }
            POP => return err(p, "`pop` s'écrit seul à droite de `=` : `val x = pop v`"),
            TRUE | FALSE | MAXINT | MININT | NOT | CLONE | OLD | ALL => self.avance(),
            _ if matches!(o, b'(' | b'[' | b'-' | b'&') => self.avance(),
            _ => {
                let x = self.nom()?;
                if !self.mange("(") { return self.place(x, p) }
                let Some(d) = self.g.trouve(self.fichier, x, p, |n| &n.types)? else { return err(p, format!("`{x}(…)` ne renvoie rien : un appel est une instruction, pas une valeur")) };
                if self.mode != Mode::Corps { return err(p, "un contrat ne peut ni allouer, ni emprunter") }
                let (v, d2) = (self.suite(")", Self::valeur)?, &self.g.defs[d as usize]);
                if v.len() != d2.champs.len() { return err(p, format!("`{x}` attend {} valeur(s), {} donnée(s)", d2.champs.len(), v.len())) }
                let mut s = vec![None; d2.params.len()];
                for (&a, (c, t)) in v.iter().zip(&d2.champs) {
                    if !unifie(t, self.t(a), &mut s) { return err(self.x.pos[a as usize], format!("champ `{c}` de mauvais type : `{}` attendu, `{}` donné", self.g.montre(t, &d2.params), self.montre(self.t(a)))) }
                    if let Ty::Un(K::Mut, _) = self.t(a) { return err(self.x.pos[a as usize], "un `&mut` ne se range nulle part") }
                }
                let t = structure(d, &self.devine(&s, &d2.params, p)?); self.g.sain(t, p)?;
                let v = self.liste(&v); return Ok(self.ajoute(N::Construit(v), p, t));
            }
        }
        let (n, t): (N, T) = match c {
            TRUE | FALSE => (N::Bool(c == TRUE), &Ty::Bool),
            MAXINT => (N::Int(i64::MAX), &Ty::Int), MININT => (N::Int(i64::MIN), &Ty::Int),
            NOT => (N::Non(self.typee(2, &Ty::Bool)?), &Ty::Bool),
            CLONE => {
                let e = self.citee()?; let t = self.t(e);
                if !self.g.clonable(t) { return err(p, format!("`clone` impossible sur un `{}`", self.montre(t))) }
                (N::Clone(e), t)
            }
            OLD => {
                if !matches!(self.mode, Mode::Ensure | Mode::Keep) { return err(p, "`old` n'existe que dans `ensure` et `keep`, pas dans `require`") }
                self.vieux = true; self.x.vieux = true;
                let q = self.ici(); let x = self.nom()?; let e = self.place(x, q); self.vieux = false; let e = e?; (N::Old(e), self.t(e))
            }
            ALL => {
                if self.mode == Mode::Corps { return err(p, "`all` n'existe que dans les contrats") }
                let x = self.nom()?; self.veut("in")?;
                let a = self.typee(3, &Ty::Int)?; self.veut("..")?; let b = self.typee(3, &Ty::Int)?; self.veut(":")?;
                let s = self.declare(x, &Ty::Int); self.lies.push(s);
                let e = self.typee(0, &Ty::Bool)?;
                self.lies.pop(); self.portee.pop(); (N::Tous(s, a, b, e), &Ty::Bool)
            }
            _ => match o {
                b'(' => { let e = self.expr(0)?; self.veut(")")?; return Ok(e) }
                b'-' => {
                    let e = self.unaire()?;
                    if *self.t(e) != Ty::Int { return err(p, format!("opérandes incompatibles avec `-` : `{}`", self.montre(self.t(e)))) }
                    if let N::Int(k) = self.x.n[e as usize] { if k != i64::MIN { self.x.n[e as usize] = N::Int(-k); return Ok(e) } }
                    (N::Bin(Op::Moins, self.ajoute(N::Int(0), p, &Ty::Int), e), &Ty::Int)
                }
                b'[' => {
                    if self.cle == cle("]") { return err(p, "liste vide : écrire `vec` et le type de ses éléments, par exemple `vec int`") }
                    let e = self.valeur()?; let t = self.t(e); let tv = self.g.enveloppe(K::Vec, t, p)?;
                    if self.mange(";") {
                        if !copie(t) { return err(p, format!("un `{}` ne se copie pas : écrire chaque élément", self.montre(t))) }
                        let n = self.typee(0, &Ty::Int)?; self.veut("]")?; (N::Rep(e, n), tv)
                    } else {
                        if self.cle != cle("]") { self.veut(",")? } else { self.avance(); let l = self.liste(&[e]); return Ok(self.ajoute(N::Liste(l), p, tv)) }
                        let mut v = self.suite("]", Self::valeur)?; v.insert(0, e);
                        if let Some(&f) = v.iter().find(|&&f| self.t(f) != t) { return err(self.x.pos[f as usize], "les éléments d'un `vec` ont tous le même type") }
                        (N::Liste(self.liste(&v)), tv)
                    }
                }
                _ => { // « & »
                    let excl = self.mange("mut"); let k = if excl { K::Mut } else { K::Ref };
                    let e = self.unaire()?;
                    let N::Place(_, l) = self.x.n[e as usize] else { // une valeur : on la range dans une variable cachée du bloc
                        let t = self.t(e); let r = self.g.enveloppe(k, t, p)?;
                        let s = self.declare("valeur temporaire", t);
                        let (avant, lieu) = (self.ajoute(N::Val(s, e), p, t), self.ajoute(N::Place(s, (0, 0)), p, t));
                        return Ok(self.ajoute(N::Ref(excl, lieu, avant), p, r));
                    };
                    let (pas, r) = (self.x.chemin(l), self.g.enveloppe(k, self.t(e), p)?);
                    let par = |f: fn(&Pas) -> bool| pas.iter().any(f);
                    if excl && par(|s| matches!(s, Pas::Deref(K::Rc | K::Arc | K::Ref))) { return err(p, "pas de `&mut` à travers un pointeur partagé (`&` ou `rc`)") }
                    if par(|s| matches!(s, Pas::Deref(K::Cell) | Pas::Octet(_))) { return err(p, "l'intérieur d'un `cell` ou d'un `text` se lit par copie, sans emprunt") }
                    (N::Ref(excl, e, 0), r)
                }
            },
        };
        Ok(self.ajoute(n, p, t))
    }
}
#[cfg(test)]
impl<'a> Lexer<'a> { // pour comparer au lexer d'origine, un test par caractère
    pub fn tous(src: &'a str) -> Vec<&'a str> { let (mut l, mut v) = (Lexer::neuf(src, 0), vec![]); while l.a < l.i { v.push(l.mot()); l.avance() } let a = l.a; for _ in 0..200 { l.avance(); assert_eq!((l.a, l.i), (a, a), "la fin ne bouge pas") } v }
    pub fn compte(src: &'a str) -> (usize, u64) { let (mut l, mut n, mut c) = (Lexer::neuf(src, 0), 0, 0u64); while l.a < l.i { n += 1; c = c.wrapping_add(l.cle); l.avance() } (n, c) }
}
