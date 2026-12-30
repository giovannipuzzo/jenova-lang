// Jénova, le code machine : chaque fonction atteinte depuis `main` devient du x86-64 en mémoire, une version par jeu de
// types. Rien n'est vérifié à l'exécution, sauf la place sur la pile et la mémoire libre : le reste est déjà prouvé.
use crate::lecture::*;

pub struct Fin { pub allocs: u64, pub frees: u64, pub sortie: Vec<u8> }
pub use reel::Code;

#[cfg(not(all(target_arch = "x86_64", any(windows, target_os = "linux"), not(portable))))]
mod reel { // autre processeur : la machine témoin fait le travail
    use super::*;
    pub struct Code<'a, 'g>(&'g Prog<'a>, usize);
    impl<'a, 'g> Code<'a, 'g> {
        pub fn neuf(g: &'g Prog<'a>, k: usize) -> Res<Self> { Ok(Code(g, k)) }
        #[cfg(test)] pub fn octets(&self) -> &[u8] { &[] }
        pub fn execute(&self, direct: bool) -> Res<Fin> {
            let mut t = crate::temoin::Temoin::neuf(self.0);
            let r = t.demarre(self.1);
            if direct { let _ = std::io::Write::write_all(&mut std::io::stdout(), &t.sortie); }
            r.map(|_| Fin { allocs: t.allocs, frees: t.frees, sortie: t.sortie })
        }
    }
}

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux"), not(portable)))]
mod reel {
use super::*;
use std::{alloc::{Layout, alloc, dealloc}, collections::HashMap, io::{IsTerminal, Write}, sync::{Mutex, atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::*}}};

// ───────────────────────────── Aides à l'exécution ─────────────────────────────
// `vec` et `text` : un mot vers {longueur, capacité, données}. Capacité 0 : bloc constant, jamais modifié ni libéré.
// `rc` et `arc` : un mot vers {compteur, données}. `mutex` : un mot de verrou puis le contenu. Structures, `cell` et
// `refcell` : sur place. Une valeur déplacée laisse 0 derrière elle : la libérer ne fait alors rien.
type Mots = *mut i64;
#[derive(Clone, Copy)]
enum Soin { Texte, Vec(u32), Boite(u32), Rc(u32), Arc(u32) } // le nombre : forme du contenu
#[derive(Default)]
struct Forme { mots: usize, soins: Vec<(usize, Soin)> } // taille d'une valeur, et ses mots qui possèdent quelque chose

#[repr(C)]
struct Ctx { rsp: usize, limite: usize, pos: u64, motif: u64, aides: [usize; 16], p: *const Partage, allocs: u64, frees: u64, tampon: Vec<u8>, enfant: bool } // un par fil ; r15 y mène
struct Partage { formes: Vec<Forme>, vide: usize, entre: usize, sortie: Mutex<Vec<u8>>, direct: bool, terminal: bool, actifs: AtomicUsize, arret: AtomicBool }

const PILE_MOTIF: u64 = 1; const MEMOIRE_MOTIF: u64 = 2;
const PILE_FIL: usize = 1 << 28;
const LONGUEUR_MAX: usize = crate::verif::LONGUEUR_MAX as usize;

impl Ctx {
    fn neuf(p: *const Partage, limite: usize, enfant: bool) -> Ctx { Ctx { rsp: 0, limite, pos: 0, motif: 0, aides: AIDES.0.map(|f| f as usize), p, allocs: 0, frees: 0, tampon: vec![], enfant } }
    fn partage(&self) -> &Partage { unsafe { &*self.p } } // SAFETY : `execute` garde le partage en vie tant que le programme tourne
    fn reserve(&mut self, octets: usize) -> Mots {
        let p = Layout::from_size_align(octets, 8).ok().map_or(std::ptr::null_mut(), |l| unsafe { alloc(l) }) as Mots; // SAFETY : jamais zéro octet
        if p.is_null() { self.motif = MEMOIRE_MOTIF } else { self.allocs += 1 }
        p
    }
    unsafe fn rend(&mut self, p: Mots, octets: usize) { unsafe { dealloc(p.cast(), Layout::from_size_align_unchecked(octets, 8)) } self.frees += 1 }
    fn bloc(&mut self, cap: usize, taille: usize) -> Mots { // `taille` octets par élément
        if cap > LONGUEUR_MAX { self.motif = MEMOIRE_MOTIF; return std::ptr::null_mut() }
        let p = self.reserve(16 + cap * taille);
        if !p.is_null() { unsafe { *p.add(1) = cap as i64 } }
        p
    }
    fn vide(&mut self) { // rend publique la sortie en attente
        if self.tampon.is_empty() { return }
        let p = unsafe { &*self.p };
        let mut s = p.sortie.lock().unwrap();
        if p.direct { let mut o = std::io::stdout().lock(); let _ = o.write_all(&self.tampon).and_then(|_| o.flush()); s.clear(); s.push(*self.tampon.last().unwrap()) } else { s.extend(&self.tampon) }
        self.tampon.clear();
    }
}

// SAFETY, pour toutes les aides : seul le code produit plus bas les appelle, avec son contexte et des blocs vivants.
type C<'x> = &'x mut Ctx;
unsafe extern "win64" fn bloc(c: C, n: usize, mots: usize) -> Mots { let p = c.bloc(n, 8 * mots); if !p.is_null() { unsafe { *p = n as i64 } } p }
unsafe extern "win64" fn repete(c: C, x: i64, n: usize) -> Mots {
    if n == 0 { return c.partage().vide as Mots }
    let p = c.bloc(n, 8);
    if !p.is_null() { unsafe { *p = n as i64; std::slice::from_raw_parts_mut(p.add(2), n).fill(x) } }
    p
}
unsafe fn agrandit(c: C, b: Mots, besoin: usize, taille: usize) -> Mots {
    unsafe {
        let (n, cap) = (*b as usize, *b.add(1) as usize);
        let p = c.bloc(besoin.max(2 * n).max(32usize.div_ceil(taille)).min(LONGUEUR_MAX.max(besoin)), taille);
        if p.is_null() { return p }
        *p = n as i64; std::ptr::copy_nonoverlapping(b.add(2).cast::<u8>(), p.add(2).cast::<u8>(), n * taille);
        if cap != 0 { c.rend(b, 16 + cap * taille) }
        p
    }
}
unsafe extern "win64" fn grandit(c: C, b: Mots, mots: usize) -> Mots { unsafe { agrandit(c, b, *b as usize + 1, 8 * mots) } }
unsafe extern "win64" fn boite(c: C, mots: usize) -> Mots { c.reserve(8 * mots) }
unsafe extern "win64" fn libere(c: C, v: Mots, forme: u32) { // sans récursion : une liste longue ne doit pas épuiser la pile
    let formes = unsafe { &(*c.p).formes };
    let (mut a_voir, mut morts) = (vec![(v, forme)], vec![]);
    while let Some((v, f)) = a_voir.pop() {
        for &(i, s) in &formes[f as usize].soins {
            unsafe {
                let b = *v.add(i) as Mots;
                if b.is_null() { continue }
                match s {
                    Soin::Texte => { let cap = *b.add(1) as usize; if cap != 0 { c.rend(b, 16 + cap) } }
                    Soin::Vec(f) => {
                        let (n, cap, e) = (*b as usize, *b.add(1) as usize, &formes[f as usize]);
                        if !e.soins.is_empty() { for k in 0..n { a_voir.push((b.add(2 + k * e.mots), f)) } }
                        if cap != 0 { morts.push((b, 16 + 8 * cap * e.mots)) }
                    }
                    Soin::Boite(f) => { let e = &formes[f as usize]; if !e.soins.is_empty() { a_voir.push((b, f)) } morts.push((b, 8 * e.mots)) }
                    Soin::Rc(f) | Soin::Arc(f) => {
                        let reste = if let Soin::Rc(_) = s { *b -= 1; *b } else { (*b.cast::<AtomicI64>()).fetch_sub(1, AcqRel) - 1 };
                        if reste == 0 { let e = &formes[f as usize]; if !e.soins.is_empty() { a_voir.push((b.add(1), f)) } morts.push((b, 8 * (1 + e.mots))) }
                    }
                }
            }
        }
    }
    for (b, n) in morts { unsafe { c.rend(b, n) } }
}
unsafe extern "win64" fn copie(c: C, vers: Mots, de: Mots, forme: u32) -> u64 { // `clone`, sans récursion non plus
    let formes = unsafe { &(*c.p).formes };
    let mut a_voir = vec![(vers, de, forme)];
    while let Some((vers, de, f)) = a_voir.pop() {
        unsafe {
            std::ptr::copy_nonoverlapping(de, vers, formes[f as usize].mots);
            for &(i, s) in &formes[f as usize].soins {
                let b = *de.add(i) as Mots;
                if b.is_null() { continue }
                let n = match s {
                    Soin::Texte if *b.add(1) == 0 => b,
                    Soin::Texte => { let n = *b as usize; let p = c.bloc(n.max(1), 1); if p.is_null() { return 0 } *p = n as i64; std::ptr::copy_nonoverlapping(b.add(2).cast::<u8>(), p.add(2).cast(), n); p }
                    Soin::Vec(_) if *b == 0 => (*c.p).vide as Mots,
                    Soin::Vec(f) => { let (n, m) = (*b as usize, formes[f as usize].mots); let p = c.bloc(n, 8 * m); if p.is_null() { return 0 } *p = n as i64; for k in 0..n { a_voir.push((p.add(2 + k * m), b.add(2 + k * m), f)) } p }
                    Soin::Boite(f) => { let p = c.reserve(8 * formes[f as usize].mots); if p.is_null() { return 0 } a_voir.push((p, b, f)); p }
                    Soin::Rc(_) => { *b += 1; b } Soin::Arc(_) => { (*b.cast::<AtomicI64>()).fetch_add(1, Relaxed); b }
                };
                *vers.add(i) = n as i64;
            }
        }
    }
    1
}
unsafe extern "win64" fn ajoute(c: C, b: Mots, t: *const u8, n: usize) -> Mots {
    unsafe {
        let (long, cap) = (*b as usize, *b.add(1) as usize);
        let b = if long + n > cap { if long + n == 0 { return b } agrandit(c, b, long + n, 1) } else { b };
        if !b.is_null() { std::ptr::copy_nonoverlapping(t, b.add(2).cast::<u8>().add(long), n); *b = (long + n) as i64 }
        b
    }
}
unsafe extern "win64" fn ajoute_int(c: C, b: Mots, x: i64) -> Mots { let t = x.to_string(); unsafe { ajoute(c, b, t.as_ptr(), t.len()) } }
unsafe extern "win64" fn ajoute_bool(c: C, b: Mots, x: i64) -> Mots { let t = if x != 0 { "true" } else { "false" }; unsafe { ajoute(c, b, t.as_ptr(), t.len()) } }
unsafe extern "win64" fn ecrit(c: C, t: *const u8, n: usize) { c.tampon.extend(unsafe { std::slice::from_raw_parts(t, n) }) }
unsafe extern "win64" fn ecrit_int(c: C, x: i64) { let _ = write!(c.tampon, "{x}"); }
unsafe extern "win64" fn ecrit_bool(c: C, x: i64) { let _ = write!(c.tampon, "{}", x != 0); }
unsafe extern "win64" fn fin_ecrit(c: C) { if c.enfant || c.tampon.len() > 1 << 16 || c.partage().terminal && c.tampon.last() == Some(&b'\n') { c.vide() } }
unsafe extern "win64" fn egaux(_: C, a: Mots, b: Mots) -> u64 { unsafe { (std::slice::from_raw_parts(a.add(2).cast::<u8>(), *a as usize) == std::slice::from_raw_parts(b.add(2).cast::<u8>(), *b as usize)) as u64 } }
unsafe extern "win64" fn verrouille(c: C, v: Mots) -> u64 { // on n'attend jamais en tenant un autre verrou : l'attente finit toujours
    let v = unsafe { &*v.cast::<AtomicI64>() };
    let mut n = 0;
    while v.load(Relaxed) != 0 || v.swap(1, Acquire) != 0 {
        if c.partage().arret.load(Relaxed) { return 0 }
        n += 1; if n < 100 { std::hint::spin_loop() } else { std::thread::yield_now() }
    }
    1
}
unsafe extern "win64" fn par(c: C, d: *const i64, n: usize) -> u64 { // d : pour chaque appel, adresse, nombre d'arguments, arguments
    c.vide();
    let (p, mut appels, mut i) = (c.p as usize, vec![], 0);
    for _ in 0..n { unsafe { let k = *d.add(i + 1) as usize; appels.push((*d.add(i) as usize, d.add(i + 2) as usize, k)); i += 2 + k } }
    let lance = move |(f, args, k): (usize, usize, usize), limite: usize| {
        let mut e = Ctx::neuf(p as *const Partage, limite, true);
        unsafe { entree(e.partage().entre)(&mut e, f, args as *const i64, k); }
        e.vide(); if e.motif != 0 { e.partage().arret.store(true, Relaxed) }
        (e.allocs, e.frees, e.motif, e.pos)
    };
    let (partage, limite) = (unsafe { &*c.p }, c.limite);
    let bilans: Vec<_> = std::thread::scope(|s| {
        let mut fils = vec![]; let mut ici = vec![appels[..].first().copied()];
        for &a in appels.iter().skip(1) { // trop de threads, ou plus de place : l'appel se fait ici, à son tour
            let fil = if partage.actifs.fetch_add(1, Relaxed) < 256 {
                std::thread::Builder::new().stack_size(PILE_FIL).spawn_scoped(s, move || { let x = 0u8; lance(a, &x as *const u8 as usize - PILE_FIL + (1 << 20)) }).ok()
            } else { None };
            match fil { Some(f) => fils.push(f), None => { partage.actifs.fetch_sub(1, Relaxed); ici.push(Some(a)) } }
        }
        let mut b: Vec<_> = ici.into_iter().flatten().map(|a| lance(a, limite)).collect();
        for f in fils { b.push(f.join().expect("un thread du programme ne panique pas")); partage.actifs.fetch_sub(1, Relaxed); }
        b
    });
    for &(a, f, m, q) in &bilans { c.allocs += a; c.frees += f; if m != 0 && c.motif == 0 { (c.motif, c.pos) = (m, q) } }
    (!bilans.iter().any(|b| b.2 != 0) && !partage.arret.load(Relaxed)) as u64
}
struct Brut([*const (); 16]);
unsafe impl Sync for Brut {} // des adresses de fonctions
static AIDES: Brut = Brut([bloc as _, repete as _, grandit as _, boite as _, libere as _, copie as _, ajoute as _, ajoute_int as _, ajoute_bool as _, ecrit as _, ecrit_int as _, ecrit_bool as _, fin_ecrit as _, egaux as _, verrouille as _, par as _]);
#[derive(Clone, Copy)]
enum Aide { Bloc, Repete, Grandit, Boite, Libere, Copie, Ajoute, AjouteInt, AjouteBool, Ecrit, EcritInt, EcritBool, FinEcrit, Egaux, Verrouille, Par }
type Entree = unsafe extern "win64" fn(*mut Ctx, usize, *const i64, usize) -> u64;
unsafe fn entree(a: usize) -> Entree { unsafe { std::mem::transmute(a) } }

// ───────────────────────────── Assembleur ─────────────────────────────
const RAX: u8 = 0; const RCX: u8 = 1; const RDX: u8 = 2; const RSP: u8 = 4; const RBP: u8 = 5; const R8: u8 = 8; const R9: u8 = 9; const R10: u8 = 10; const R11: u8 = 11; const R15: u8 = 15;
const GARDES: [u8; 6] = [3, 6, 7, 12, 13, 14]; // rbx, rsi, rdi, r12, r13, r14 : conservés par tout appel, pour les variables les plus utilisées
#[derive(Clone, Copy, PartialEq, Debug)]
enum M { R(u8), M(u8, i32), X(u8, u8, i32), O(u8, u8, i32) } // registre ; [base+k] ; [base+8*indice+k] ; octet [base+indice+k]
use M::{M as Mem, R};
fn plus(m: M, k: i32) -> M { match m { R(_) => { debug_assert!(k == 0); m } Mem(b, d) => Mem(b, d + k), M::X(b, x, d) => M::X(b, x, d + k), M::O(b, x, d) => M::O(b, x, d + k) } }

const ADD: u8 = 0; const AND: u8 = 4; const SUB: u8 = 5; const XOR: u8 = 6; const CMP: u8 = 7; // op r, m : 8*n + 3
const E: u8 = 4; const NE: u8 = 5; const B: u8 = 2; const L_: u8 = 12; const GE: u8 = 13; const LE: u8 = 14; const G: u8 = 15; // conditions ; ^ 1 donne le contraire

#[derive(Default)]
struct Asm { c: Vec<u8>, etiq: Vec<usize>, refs: Vec<(usize, u32, bool)>, appels: Vec<(usize, u32)> } // refs : sauts vers une étiquette (sous condition ?) ; appels : vers une fonction
impl Asm {
    fn op(&mut self, code: &[u8], r: u8, m: M) {
        let (b, x, d) = match m { R(b) => (b, 0, 0), Mem(b, d) => (b, 0, d), M::X(b, x, d) | M::O(b, x, d) => (b, x, d) };
        assert!(r < 16 && b < 16, "registre inconnu");
        self.c.push(0x48 | (r >> 3) << 2 | (x >> 3) << 1 | b >> 3); self.c.extend(code);
        let (r, b) = ((r & 7) << 3, b & 7);
        let md = if d == 0 && b != 5 { 0 } else if i8::try_from(d).is_ok() { 0x40 } else { 0x80 };
        match m {
            R(_) => return self.c.push(0xC0 | r | b), Mem(..) if b != 4 => self.c.push(md | r | b), Mem(..) => self.c.extend([md | r | 4, 0x24]),
            M::X(..) => self.c.extend([md | r | 4, 0xC0 | (x & 7) << 3 | b]), M::O(..) => self.c.extend([md | r | 4, (x & 7) << 3 | b]),
        }
        if md == 0x40 { self.c.push(d as u8) } else if md == 0x80 { self.c.extend(d.to_le_bytes()) }
    }
    fn charge(&mut self, r: u8, m: M) { match m { R(x) if x == r => {} M::O(..) => self.op(&[0x0F, 0xB6], r, m), _ => self.op(&[0x8B], r, m) } }
    fn range(&mut self, m: M, r: u8) { if m != R(r) { self.op(&[0x89], r, m) } }
    fn adresse(&mut self, r: u8, m: M) { match m { R(_) | M::O(..) => unreachable!("pas d'adresse : {m:?}"), Mem(b, 0) => self.charge(r, R(b)), _ => self.op(&[0x8D], r, m) } }
    fn calcul(&mut self, op: u8, r: u8, m: M) { if let M::O(..) = m { unreachable!() } self.op(&[8 * op + 3], r, m) }
    fn calcul_imm(&mut self, op: u8, m: M, k: i32) { if let Ok(k) = i8::try_from(k) { self.op(&[0x83], op, m); self.c.push(k as u8) } else { self.op(&[0x81], op, m); self.c.extend(k.to_le_bytes()) } }
    fn imm(&mut self, r: u8, k: i64) {
        let haut = r >> 3;
        if k == 0 { if haut == 1 { self.c.push(0x45) } self.c.extend([0x31, 0xC0 | (r & 7) << 3 | r & 7]) }
        else if let Ok(k) = u32::try_from(k) { if haut == 1 { self.c.push(0x41) } self.c.push(0xB8 | r & 7); self.c.extend(k.to_le_bytes()) }
        else if let Ok(k) = i32::try_from(k) { self.range_imm(R(r), k) }
        else { self.c.extend([0x48 | haut, 0xB8 | r & 7]); self.c.extend(k.to_le_bytes()) }
    }
    fn range_imm(&mut self, m: M, k: i32) { self.op(&[0xC7], 0, m); self.c.extend(k.to_le_bytes()) }
    fn fois(&mut self, r: u8, m: M, k: i32) { // r = m * k
        if k > 0 && k & (k - 1) == 0 { self.charge(r, m); if k > 1 { self.decale(4, r, k.trailing_zeros() as u8) } } else { self.op(&[0x69], r, m); self.c.extend(k.to_le_bytes()) }
    }
    fn decale(&mut self, sens: u8, r: u8, n: u8) { self.op(&[0xC1], sens, R(r)); self.c.push(n) } // 4 : gauche ; 5 : droite ; 7 : droite signé
    fn nul(&mut self, r: u8) { self.op(&[0x85], r, R(r)) } // test r, r
    fn etiquette(&mut self) -> u32 { self.etiq.push(usize::MAX); self.etiq.len() as u32 - 1 }
    fn pose(&mut self, l: u32) { self.etiq[l as usize] = self.c.len() }
    fn saute(&mut self, l: u32) { self.c.push(0xE9); self.refs.push((self.c.len(), l, false)); self.c.extend([0; 4]) }
    fn saute_si(&mut self, cc: u8, l: u32) { self.c.extend([0x0F, 0x80 | cc]); self.refs.push((self.c.len(), l, true)); self.c.extend([0; 4]) }
    fn compare_imm(&mut self, m: M, k: i32) { if let (R(r), 0) = (m, k) { self.nul(r) } else { self.calcul_imm(CMP, m, k) } }
    fn fonction(&mut self, v: u32) { self.appels.push((self.c.len(), v)); self.c.extend([0; 4]) }
    fn aide(&mut self, a: Aide) { self.charge(RCX, R(R15)); self.op(&[0xFF], 2, Mem(R15, 32 + 8 * a as i32)) } // rcx : le contexte
    fn relie(&mut self) { // tout saut assez proche passe de 5 ou 6 octets à 2 ; en raccourcir un en rapproche d'autres
        let refs = std::mem::take(&mut self.refs);
        let mut court = vec![false; refs.len()];
        let gain = |i: usize| if refs[i].2 { 4 } else { 3 };
        let recul = |court: &[bool]| { let mut s = vec![0]; for (i, &c) in court.iter().enumerate() { s.push(s[i] + if c { gain(i) } else { 0 }) } s }; // octets gagnés avant le saut i
        let ecart = |s: &[usize], etiq: &[usize], i: usize| { let (p, l, _) = refs[i]; let e = etiq[l as usize]; (e - s[refs.partition_point(|r| r.0 < e)]) as i64 - (p + 4 - s[i + 1]) as i64 };
        loop {
            let s = recul(&court); let mut encore = false;
            for i in 0..refs.len() { if !court[i] && i8::try_from(ecart(&s, &self.etiq, i)).is_ok() { court[i] = true; encore = true } }
            if !encore { break }
        }
        let (s, ancien) = (recul(&court), std::mem::take(&mut self.c));
        let mut fait = 0;
        for (i, &(p, _, si)) in refs.iter().enumerate() {
            let d = ecart(&s, &self.etiq, i);
            if court[i] { let q = p - if si { 2 } else { 1 }; self.c.extend(&ancien[fait..q]); self.c.extend([if si { ancien[p - 1] - 0x10 } else { 0xEB }, d as u8]) }
            else { self.c.extend(&ancien[fait..p]); self.c.extend((d as i32).to_le_bytes()) }
            fait = p + 4;
        }
        self.c.extend(&ancien[fait..]);
        let place = |q: usize| q - s[refs.partition_point(|r| r.0 < q)];
        for e in &mut self.etiq { if *e != usize::MAX { *e = place(*e) } }
        for a in &mut self.appels { a.0 = place(a.0) }
    }
}

// ───────────────────────────── Usages ─────────────────────────────
// Ce que le code d'une fonction fait de chaque variable ; ce que disent les contrats ne compte pas, ils sont déjà prouvés.
// Un usage dans une boucle pèse huit fois plus. `nu` : la variable même, ou l'écriture de ce qu'elle montre. `dedans` : à
// travers elle. `relu` : fois où ce qu'elle montre a pu être remplacé. `adresse` : elle doit rester une adresse.
#[derive(Default, Clone)]
struct Usage { nu: u64, dedans: u64, relu: u64, sans_effet: u64, adresse: bool, memoire: bool, pretee: bool, change: bool, posee: bool }
#[derive(Clone, Copy, PartialEq)]
enum Acces { Lire, Ecrire, Allonger, Preter, Echanger, Confier, Emprunter } // Echanger : lu, puis écrit avec ce que l'appel rend. Confier : `&mut` donné à un appel, donc rendu juste après ; Emprunter : `&mut` gardé
#[derive(Clone, Copy, PartialEq)]
enum Passe { Valeur, Echange, Adresse } // comment un paramètre arrive : le mot qu'il montre ; ce mot, dont l'appel rend le dernier état ; son adresse
struct Releve<'x, 'a> { a: &'x Arbre<'a>, passe: &'x [Vec<Passe>], u: Vec<Usage> }
impl Releve<'_, '_> {
    fn pur(&self, e: Id) -> bool { match self.a.n[e as usize] { N::Int(_) | N::Bool(_) | N::Place(..) | N::Len(_) | N::Ref(_, _, 0) => true, N::Non(x) => self.pur(x), N::Bin(_, x, y) => self.pur(x) && self.pur(y), _ => false } }
    fn place(&mut self, id: Id, q: Acces, w: u64) {
        let N::Place(x, l) = self.a.n[id as usize] else { unreachable!() };
        let c = self.a.chemin(l);
        for p in c { if let Pas::Case(e) | Pas::Octet(e) = *p { self.visite(e, w) } }
        let u = &mut self.u[x as usize];
        match c.first() {
            None => { u.nu += if q == Acces::Echanger { 2 * w } else { w }; u.adresse = true; u.pretee |= q == Acces::Preter; u.memoire |= matches!(q, Acces::Confier | Acces::Emprunter); u.change |= matches!(q, Acces::Ecrire | Acces::Echanger) }
            Some(Pas::Champ(_)) => { u.nu += w; u.memoire |= !matches!(q, Acces::Lire | Acces::Ecrire | Acces::Echanger) }
            Some(Pas::Deref(K::Ref | K::Mut)) if c.len() == 1 && q != Acces::Lire => {
                u.nu += if q == Acces::Allonger { 1 } else { w }; u.adresse |= !matches!(q, Acces::Ecrire | Acces::Echanger);
                match q { Acces::Ecrire | Acces::Confier => u.relu += w, Acces::Echanger => { u.dedans += w; u.relu += w } Acces::Allonger => u.dedans += w, Acces::Emprunter => u.change = true, _ => {} }
            }
            _ => u.dedans += w,
        }
    }
    fn visite(&mut self, id: Id, w: u64) {
        let a = self.a;
        match a.n[id as usize] {
            N::Bin(_, x, y) => { self.visite(x, w); self.visite(y, w) }
            N::Non(x) | N::New(_, x) => self.visite(x, w),
            N::Rep(x, y) => { self.visite(x, w); self.visite(y, w) }
            N::Liste(l) | N::Construit(l) | N::Write(l) | N::Bloc(l, ..) => for &x in a.liste(l) { self.visite(x, w) },
            N::Len(p) | N::Cite(p) | N::Clone(p) | N::Pop(p) => self.place(p, Acces::Lire, w),
            N::Place(x, l) => {
                if l.0 == l.1 && matches!(a.t[id as usize], Ty::Un(K::Mut, _)) { self.u[x as usize].change = true } // le `&mut` passe à une autre variable
                self.place(id, Acces::Lire, w)
            }
            N::Ref(excl, p, avant) => {
                if avant != 0 { let N::Place(x, _) = a.n[p as usize] else { unreachable!() }; self.u[x as usize].memoire = true; self.visite(avant, w) }
                self.place(p, if excl { Acces::Emprunter } else { Acces::Preter }, w)
            }
            N::Val(x, e) => { self.visite(e, w); let p = !self.pur(e); self.u[x as usize].posee |= p }
            N::Set(l, e) => {
                let N::Place(x, c) = a.n[l as usize] else { unreachable!() };
                let entiere = c.0 == c.1 && self.pur(e);
                let avant = self.u[x as usize].nu; self.visite(e, w); let lu = self.u[x as usize].nu - avant;
                self.place(l, Acces::Ecrire, w);
                if entiere { self.u[x as usize].sans_effet += w + lu } // `x = x + 1` ne fait pas de `x` une variable utile
            }
            N::Swap(x, y) => for p in [x, y] { self.place(p, Acces::Ecrire, w) },
            N::Push(l, e) => { self.visite(e, w); self.place(l, Acces::Allonger, w) }
            N::Append(l, v) => { for &x in a.liste(v) { self.visite(x, w) } self.place(l, Acces::Ecrire, w) }
            N::If(c, x, y) => for e in [c, x, y] { self.visite(e, w) },
            N::While(c, _, _, corps) => { let w = if w < 1 << 24 { 8 * w } else { w }; self.visite(c, w); self.visite(corps, w) }
            N::Call(k, l, _) => for (i, &e) in a.liste(l).iter().enumerate() { self.argument(e, self.passe[k as usize][i], w) },
            N::Par(l) => for &x in a.liste(l) { self.visite(x, w) },
            N::Lock(x, l, corps) => { for y in [x - 1, x] { self.u[y as usize].posee = true } self.place(l, Acces::Lire, w); self.visite(corps, w) }
            _ => {}
        }
    }
    fn argument(&mut self, e: Id, passe: Passe, w: u64) {
        let a = self.a;
        match (a.n[e as usize], passe) {
            (N::Ref(true, p, 0), Passe::Adresse) => self.place(p, Acces::Confier, w),
            (N::Ref(_, p, 0), Passe::Valeur) => self.place(p, Acces::Lire, w),
            (N::Ref(_, p, 0), Passe::Echange) => self.place(p, Acces::Echanger, w),
            (N::Ref(_, _, avant), Passe::Valeur | Passe::Echange) => {
                let N::Val(x, v) = a.n[avant as usize] else { unreachable!() };
                if matches!(a.t[v as usize], Ty::Int | Ty::Bool) { self.visite(v, w) } else { self.u[x as usize].posee = true; self.visite(v, w); self.u[x as usize].nu += w }
            }
            (N::Place(x, l), _) if l.0 == l.1 => {
                let u = &mut self.u[x as usize];
                if passe != Passe::Adresse { u.dedans += w }
                if passe != Passe::Valeur { u.nu += w; if let Ty::Un(K::Mut, _) = a.t[e as usize] { u.relu += w } }
                u.adresse |= passe == Passe::Adresse;
            }
            _ => self.visite(e, w),
        }
    }
}
fn stable(t: T) -> bool { matches!(t, Ty::Int | Ty::Bool | Ty::Text | Ty::Un(K::Vec | K::Box | K::Rc | K::Arc | K::Ref, _)) } // tient en un mot, que rien ne change derrière une référence
// Un paramètre `&X` ou `&mut X` dont le mot X est seulement lu se passe par valeur : l'adresse ne servirait à rien. Un
// `&mut int` seulement lu et écrit aussi, et l'appel rend son dernier état : personne d'autre ne peut le regarder entre-temps.
// On le suppose de tous, puis on retire ceux qu'un usage contredit, jusqu'à ne plus rien retirer.
fn passages(g: &Prog) -> Vec<Vec<Passe>> {
    let mut v: Vec<Vec<Passe>> = g.corps.iter().map(|a| a.tv[..a.params].iter().map(|t| if matches!(t, Ty::Un(K::Ref | K::Mut, x) if stable(x)) { Passe::Valeur } else { Passe::Adresse }).collect()).collect();
    let mut en_par = vec![false; g.corps.len()]; // un thread ne rend rien : ses `&mut` restent des adresses
    for a in &g.corps { for n in &a.n { if let N::Par(l) = *n { for &c in a.liste(l) { if let N::Call(k, ..) = a.n[c as usize] { en_par[k as usize] = true } } } } }
    loop {
        let mut encore = false;
        for (k, a) in g.corps.iter().enumerate() {
            if v[k].iter().all(|&p| p == Passe::Adresse) { continue }
            let mut r = Releve { a, passe: &v, u: vec![Usage::default(); a.noms.len()] };
            r.visite(a.racine, 1);
            let u = r.u;
            for (x, p) in v[k].iter_mut().enumerate() {
                let (avant, u) = (*p, &u[x]);
                if *p == Passe::Valeur && (u.nu > 0 || u.memoire || u.pretee || u.change) { *p = Passe::Echange }
                if *p == Passe::Echange && (u.adresse || en_par[k] || !matches!(a.tv[x], Ty::Un(K::Mut, Ty::Int | Ty::Bool))) { *p = Passe::Adresse }
                encore |= *p != avant;
            }
        }
        if !encore { return v }
    }
}

// ───────────────────────────── Traduction ─────────────────────────────
const ARRET: u32 = u32::MAX;
const PLEIN: u32 = 1 << 31; // une fonction, après sa sortie rapide
const PAR_REGISTRE: usize = 4; // les premiers paramètres arrivent dans r8 à r11, les autres sur la pile. Un `Echange` repart d'où il est arrivé
const CHOIX_MAX: usize = 4; // mesuré : quatre changements faits pour rien coûtent au plus 0,5 ns, un saut mal deviné environ 4
#[derive(Clone, Copy)]
struct Choix { si: bool, x: u8, y: O, k: i32 } // registre x = y + k quand la condition vaut `si`
#[derive(Clone, Copy)]
struct Rapide { n: usize, pousse: bool, tout: bool, court: bool } // sortie rapide : nombre d'instructions, si elle tente ensuite un `push`, si c'est la fonction entière, si elle vaut d'être recopiée chez l'appelant
struct Gen<'a, 'g> {
    g: &'g Prog<'a>, code: Vec<u8>, liens: Vec<(usize, u32)>, debuts: Vec<usize>, pleins: Vec<usize>, rapides: HashMap<u32, Option<Rapide>>, arret: usize, constantes: Vec<Box<[u64]>>, echec: Option<(Pos, String)>,
    formes: Vec<Forme>, num_forme: HashMap<T, u32>, a_decrire: Vec<T>, tailles: HashMap<T, u32>, champs: HashMap<T, std::rc::Rc<[u32]>>,
    versions: Vec<(u32, Vec<T>)>, num_version: HashMap<(u32, Vec<T>), u32>, combien: HashMap<u32, u32>,
    // la fonction en cours
    // `ou` : la variable. `vu` : registre qui double ce que montre un paramètre. `chez` : où ranger une variable en registre quand on la prête.
    s: Asm, a: &'g Arbre<'a>, args: Vec<T>, tv: Vec<T>, ou: Vec<M>, vu: Vec<Option<u8>>, chez: Vec<Option<M>>, muette: Vec<bool>, k: usize, appelle: Vec<bool>, bas: i32, fond: i32, sortants: usize,
    vivantes: Vec<u32>, garde: Option<M>, fin: u32, arrets: Vec<(u32, Pos)>, passe: Vec<Vec<Passe>>,
    avant_cadre: bool, chez_appelant: bool, rang: usize, // rang : registres r8 à r11 occupés par des arguments
    debut: u32, tete: &'g [Id], finaux: Vec<Id>, change: Vec<bool>, // un appel à soi-même en toute fin de fonction revient au début
}

impl<'a, 'g> Gen<'a, 'g> {
    // ── Types ──
    fn mots(&mut self, t: T) -> u32 {
        match t {
            Ty::Un(K::Cell | K::Refcell, x) => self.mots(x), Ty::Un(K::Mutex, x) => self.mots(x).saturating_add(1),
            Ty::Struct(..) => {
                if let Some(&n) = self.tailles.get(&t) { return n }
                let n = self.champs(t).last().copied().unwrap().max(1); self.tailles.insert(t, n); n
            }
            _ => 1,
        }
    }
    fn champs(&mut self, t: T) -> std::rc::Rc<[u32]> { // place de chaque champ, puis taille totale
        if let Some(c) = self.champs.get(&t) { return c.clone() }
        let Ty::Struct(d, _) = t else { unreachable!() };
        let (mut v, mut n) = (vec![0], 0u32);
        for i in 0..self.g.defs[*d as usize].champs.len() { n = n.saturating_add(self.mots(self.g.champ(t, i as u32))); v.push(n) }
        if n > 1 << 20 { self.echec.get_or_insert((0, "type trop gros : passer par un `vec`".into())); v.fill(0) }
        let c: std::rc::Rc<[u32]> = v.into(); self.champs.insert(t, c.clone()); c
    }
    fn numero(&mut self, t: T) -> u32 { if let Some(&f) = self.num_forme.get(&t) { return f } self.formes.push(Forme::default()); self.num_forme.insert(t, self.formes.len() as u32 - 1); self.formes.len() as u32 - 1 }
    fn forme(&mut self, t: T) -> u32 {
        let f = self.numero(t);
        if self.formes[f as usize].mots > 0 { return f } // une valeur prend toujours un mot au moins
        self.formes[f as usize].mots = self.mots(t) as usize;
        // Un type peut se contenir à travers un pointeur : le contenu attend donc que tout le reste soit décrit.
        if let Ty::Un(k @ (K::Vec | K::Box | K::Rc | K::Arc), x) = t {
            let n = self.numero(x);
            self.formes[f as usize].soins = vec![(0, match k { K::Vec => Soin::Vec(n), K::Box => Soin::Boite(n), K::Rc => Soin::Rc(n), _ => Soin::Arc(n) })];
            self.a_decrire.push(x); return f;
        }
        self.formes[f as usize].soins = match t {
            Ty::Text => vec![(0, Soin::Texte)],
            Ty::Un(k @ (K::Refcell | K::Mutex), x) => { let x = self.forme(x); self.formes[x as usize].soins.iter().map(|&(i, s)| (i + (*k == K::Mutex) as usize, s)).collect() }
            Ty::Struct(d, _) => {
                let (c, mut v) = (self.champs(t), vec![]);
                for i in 0..self.g.defs[*d as usize].champs.len() { let x = self.forme(self.g.champ(t, i as u32)); v.extend(self.formes[x as usize].soins.iter().map(|&(j, s)| (j + c[i] as usize, s))) }
                v
            }
            _ => vec![],
        };
        f
    }
    fn possede(&mut self, t: T) -> bool { let f = self.forme(t); !self.formes[f as usize].soins.is_empty() }
    fn ty(&self, e: Id) -> T { subst(self.a.t[e as usize], &self.args) }
    fn constante(&mut self, t: &str) -> i64 { // {longueur, 0, octets}
        let mut b = vec![0u64; 2 + t.len().div_ceil(8)];
        b[0] = t.len() as u64;
        for (i, c) in t.bytes().enumerate() { b[2 + i / 8] |= (c as u64) << (8 * (i % 8)) }
        self.constantes.push(b.into()); self.constantes.last().unwrap().as_ptr() as i64
    }
    fn version(&mut self, k: u32, args: Vec<T>, p: Pos) -> u32 {
        let v = (k, args);
        if let Some(&n) = self.num_version.get(&v) { return n }
        let c = self.combien.entry(k).or_default(); *c += 1;
        if *c > 1000 { self.echec.get_or_insert((p, format!("`{}` s'appelle sans fin avec des types toujours nouveaux", self.g.sigs[k as usize].nom))); return 0 }
        self.num_version.insert(v.clone(), self.versions.len() as u32); self.versions.push(v); self.versions.len() as u32 - 1
    }

    // ── Cadre d'une fonction ──
    // [rbp+48+8i] : argument i. Sous rbp : registres gardés, variables, valeurs intermédiaires. En bas : arguments sortants.
    fn coin(&mut self, mots: u32) -> i32 { self.bas -= 8 * mots as i32; self.fond = self.fond.min(self.bas); self.bas }
    fn fonction(&mut self, v: usize) {
        let (k, args) = self.versions[v].clone();
        let a = &self.g.corps[k as usize];
        (self.s, self.a, self.k, self.bas, self.fond, self.sortants) = (Asm::default(), a, k as usize, -48, -48, 0);
        self.tv = a.tv.iter().map(|t| subst(t, &args)).collect(); self.args = args;
        (self.vivantes, self.garde, self.arrets) = (vec![], None, vec![]);
        self.appelle = Vec::with_capacity(a.n.len()); // quelles expressions appellent une aide, qui abîme r8 à r11 ?
        let mut debut = vec![0; a.noms.len()];
        for (i, n) in a.n.iter().enumerate() {
            if let N::Val(x, _) | N::Lock(x, ..) = *n { debut[x as usize] = a.pos[i] }
            self.appelle.push(match *n { N::Bin(_, x, y) => *a.t[x as usize] == Ty::Text || self.appelle[x as usize] || self.appelle[y as usize], N::Non(x) => self.appelle[x as usize], _ => false });
        }
        let N::Bloc(l, ..) = a.n[a.racine as usize] else { unreachable!() };
        let (tout, suite) = (a.liste(l), a.liste(l));
        let rapide = self.sortie_rapide(suite).map_or(0, |r| r.n);
        let avant = std::mem::take(&mut self.s);
        (self.debut, self.fin) = (self.s.etiquette(), self.s.etiquette());
        self.finaux = vec![]; for (i, &s) in suite.iter().enumerate() { self.cherche_finaux(s, i + 1 == suite.len()) }
        let suite; (self.tete, suite) = tout.split_at(rapide);

        // Les registres vont à ce qui sert le plus : variables d'un mot, et mots montrés par un paramètre. Deux variables jamais vivantes ensemble peuvent partager.
        let mut u = Releve { a, passe: &self.passe, u: vec![Usage::default(); a.noms.len()] };
        for &s in suite { u.visite(s, 1) }
        let u = u.u;
        self.muette = (0..a.noms.len()).map(|x| x >= a.params && !u[x].posee && !u[x].memoire && !u[x].pretee && u[x].dedans == 0 && u[x].nu == u[x].sans_effet && !self.possede(self.tv[x])).collect();
        let mut ordre = vec![];
        for x in 0..a.noms.len() {
            let montre = match self.tv[x] { Ty::Un(K::Ref | K::Mut, y) if x < a.params && !self.par_valeur(x as u32) && stable(y) && !u[x].change && !u[x].memoire => u[x].dedans.saturating_sub(u[x].relu), _ => 0 };
            if montre >= 3 { ordre.push((montre, x, true)) }
            let direct = u[x].nu + if montre >= 3 { 0 } else { u[x].dedans };
            let ici = u[x].memoire || u[x].pretee && matches!(self.tv[x], Ty::Un(K::Cell, _)) || matches!(self.tv[x], Ty::Struct(..) | Ty::Un(K::Refcell | K::Mutex, _));
            if direct >= 3 && !ici { ordre.push((direct, x, false)) }
        }
        ordre.sort_by_key(|&(w, ..)| std::cmp::Reverse(w));
        let mut pris: [Vec<(Pos, Pos)>; 6] = Default::default();
        self.ou = vec![R(255); a.noms.len()]; self.vu = vec![None; a.noms.len()]; self.chez = vec![None; a.noms.len()];
        for (_, x, montre) in ordre {
            let (d, f) = (debut[x], if self.possede(self.tv[x]) || self.echange(x as u32) { Pos::MAX } else { a.dernier[x] });
            if let Some(r) = (0..6).find(|&r| pris[r].iter().all(|&(x, y)| f < x || y < d)) { pris[r].push((d, f)); if montre { self.vu[x] = Some(GARDES[r]) } else { self.ou[x] = R(GARDES[r]) } }
        }
        for x in 0..a.noms.len() {
            let argument = Mem(RBP, 48 + 8 * x as i32);
            if self.ou[x] != R(255) { if u[x].pretee { self.chez[x] = Some(if x < a.params { argument } else { Mem(RBP, self.coin(1)) }) } }
            else if x < a.params { self.ou[x] = argument }
            else if !self.muette[x] || u[x].posee { let n = self.mots(self.tv[x]); self.ou[x] = Mem(RBP, self.coin(n)) }
        }
        self.change = u.iter().map(|u| u.change || u.memoire).collect();
        let utiles: Vec<usize> = (0..6).filter(|&r| !pris[r].is_empty()).collect();
        self.s.pose(self.debut);
        let derniere = suite.last().and_then(|&s| self.pour_finir(s));
        for &s in &suite[..suite.len() - derniere.is_some() as usize] { self.instr(s) }
        if let (Some(x), Some(&s)) = (derniere, suite.last()) { // ce que rend la fonction se calcule en dernier : sans passer par la pile
            let m = std::mem::replace(&mut self.ou[x as usize], R(R8 + x as u8));
            self.instr(s); self.sort_du_cadre(&utiles); self.ou[x as usize] = m;
        } else { self.quitte(0) }
        self.s.pose(self.fin);
        if derniere.is_none() || self.s.refs.iter().any(|r| r.1 == self.fin) { self.sort_du_cadre(&utiles) }
        let pile = self.s.etiquette(); self.s.pose(pile);
        self.s.range_imm(Mem(R15, 24), PILE_MOTIF as i32); self.s.imm(RAX, a.pos[a.racine as usize] as i64);
        self.s.range(Mem(R15, 16), RAX); self.s.c.push(0xE9); self.s.fonction(ARRET);
        for (l, p) in std::mem::take(&mut self.arrets) { self.s.pose(l); if p != 0 { self.s.imm(RAX, p as i64); self.s.range(Mem(R15, 16), RAX) } self.s.c.push(0xE9); self.s.fonction(ARRET) }
        self.s.relie();
        // le début ne s'écrit qu'une fois la taille du cadre connue
        let cadre = (-self.fond + 32 + 8 * self.sortants as i32 + 15) & !15;
        let mut d = avant; d.relie();
        let mut e = Asm::default();
        e.c.push(0x55); e.charge(RBP, R(RSP)); e.calcul_imm(SUB, R(RSP), cadre);
        e.calcul(CMP, RSP, Mem(R15, 8)); e.c.extend([0x0F, 0x80 | B]); let trou = e.c.len(); e.c.extend([0; 4]);
        if cadre > 3500 { // Windows n'agrandit la pile que page par page : toucher chacune, dans l'ordre
            e.imm(RAX, (cadre / 4096) as i64 + 1); e.charge(RCX, R(RBP));
            let l = e.etiquette(); e.pose(l);
            e.calcul_imm(SUB, R(RCX), 4096); let f = e.etiquette(); e.calcul(CMP, RCX, R(RSP)); e.saute_si(B, f); e.op(&[0x85], RAX, Mem(RCX, 0)); e.calcul_imm(SUB, R(RAX), 1); e.saute_si(NE, l); e.pose(f);
        }
        for &r in &utiles { e.range(Mem(RBP, -8 - 8 * r as i32), GARDES[r]) }
        for x in 0..a.params {
            let argument = Mem(RBP, 48 + 8 * x as i32);
            let arrive = if x < PAR_REGISTRE { R(R8 + x as u8) } else { argument };
            if let R(r) = self.ou[x] { e.charge(r, arrive) } else if let R(r) = arrive { e.range(argument, r) }
            if let Some(q) = self.vu[x] { let m = if let R(r) = arrive { Mem(r, 0) } else { e.charge(q, argument); Mem(q, 0) }; e.charge(q, m) }
        }
        e.relie(); // `trou` est avant tout saut raccourci
        let ecart = (e.c.len() + self.s.etiq[pile as usize] - trou - 4) as i32; e.c[trou..trou + 4].copy_from_slice(&ecart.to_le_bytes());
        while self.code.len() % 16 != 0 { self.code.push(0xCC) }
        self.debuts.push(self.code.len()); self.code.extend(&d.c); self.pleins.push(self.code.len()); self.code.extend(&e.c);
        let base = self.code.len();
        self.liens.extend(self.s.appels.iter().map(|&(p, v)| (p + base, v))); self.code.extend(&self.s.c);
    }
    fn sort_du_cadre(&mut self, utiles: &[usize]) {
        for x in 0..self.a.params {
            if !self.echange(x as u32) { continue }
            if x < PAR_REGISTRE { self.s.charge(R8 + x as u8, self.ou[x]) } else if let R(r) = self.ou[x] { self.s.range(Mem(RBP, 48 + 8 * x as i32), r) }
        }
        for &r in utiles { self.s.charge(GARDES[r], Mem(RBP, -8 - 8 * r as i32)) }
        self.s.charge(RSP, R(RBP)); self.s.c.extend([0x5D, 0xC3]); // pop rbp ; ret
    }
    // La dernière instruction ne fait-elle que donner sa valeur finale à un `Echange` rangé sur la pile, sans rien laisser à rendre ? Lequel ?
    fn pour_finir(&mut self, s: Id) -> Option<u32> {
        let a = self.a;
        let N::Set(l, e) = a.n[s as usize] else { return None };
        let N::Place(x, _) = a.n[l as usize] else { unreachable!() };
        let N::Bloc(l, ..) = a.n[a.racine as usize] else { unreachable!() };
        if !self.echange(x) || x as usize >= PAR_REGISTRE || matches!(self.ou[x as usize], R(_)) { return None }
        if a.liste(l).iter().any(|&s| if let N::Val(y, _) = a.n[s as usize] { self.possede(self.tv[y as usize]) } else { false }) { return None }
        let mut u = Releve { a, passe: &self.passe, u: vec![Usage::default(); a.noms.len()] };
        u.visite(e, 1); (u.u[x as usize].dedans == 0).then_some(x)
    }
    // Les premières instructions, si elles finissent par un `ret` et se passent de pile et de registres gardés, s'exécutent
    // avant toute préparation : une fonction récursive s'arrête le plus souvent là. Une petite fonction tient même entière
    // dans ce début. Et si le reste n'est qu'un `push`, il s'y fait aussi, sauf quand le `vec` est plein. Leur code est dans `s`.
    fn sortie_rapide(&mut self, suite: &[Id]) -> Option<Rapide> {
        let n = suite.iter().take_while(|&&s| self.simple(s)).count();
        let tout = n == suite.len();
        let pousse = n + 1 == suite.len() && matches!(self.a.n[suite[n] as usize], N::Push(l, e) if self.place_simple(l) && self.simple(e));
        let retour = if tout { Some(n) } else { suite[..n].iter().rposition(|&s| self.sort(s)).map(|n| n + 1) };
        for (n, pousse) in [pousse.then_some((n, true)), retour.map(|n| (n, false))].into_iter().flatten() {
            let r = Rapide { n, pousse, tout, court: true };
            self.sans_cadre(suite, r, 40); if tout { self.s.c.push(0xC3) }
            if self.fond == -48 { return Some(Rapide { court: self.s.c.len() <= 80, ..r }) }
            (self.s, self.bas, self.fond) = (Asm::default(), -48, -48); // il fallait de la place : tant pis
        }
        None
    }
    fn sans_cadre(&mut self, suite: &[Id], r: Rapide, base: i32) { // les paramètres sont encore là où l'appelant les a mis
        let n = self.a.noms.len();
        self.ou = vec![R(255); n]; self.vu = vec![None; n]; self.chez = vec![None; n]; self.muette = vec![false; n];
        for x in 0..self.a.params { self.ou[x] = if x < PAR_REGISTRE { R(R8 + x as u8) } else { Mem(RSP, base + 8 * x as i32) } }
        (self.avant_cadre, self.rang) = (true, self.a.params.min(PAR_REGISTRE));
        for &s in &suite[..r.n] { self.instr(s) }
        if r.pousse && let N::Push(l, e) = self.a.n[suite[r.n] as usize] {
            let plein = self.s.etiquette();
            let o = if let Some(o) = self.direct(e) { o } else { self.mot(e, 0); let c = self.garde(0); self.s.range(c, RAX); O::M(c) };
            let m = self.lieu_vrai(l, 1); self.s.charge(RAX, m);
            self.s.charge(RCX, Mem(RAX, 0)); self.s.calcul(CMP, RCX, Mem(RAX, 8)); self.s.saute_si(GE, plein);
            self.charge(RDX, o); self.s.calcul_imm(ADD, Mem(RAX, 0), 1); self.s.range(M::X(RAX, RCX, 16), RDX);
            self.retour(); self.s.pose(plein);
        }
        (self.avant_cadre, self.rang) = (false, 0);
    }
    fn retour(&mut self) { if self.chez_appelant { self.s.saute(self.fin) } else { self.s.c.push(0xC3) } } // sans cadre à défaire
    // Appelle la fonction v, dont les arguments sont en place. Sa sortie rapide, si elle est courte, se fait ici même.
    fn appel(&mut self, v: u32) {
        let (k, args) = self.versions[v as usize].clone();
        let a = &self.g.corps[k as usize];
        let N::Bloc(l, ..) = a.n[a.racine as usize] else { unreachable!() };
        let suite = a.liste(l);
        let apres = self.s.etiquette();
        // le temps de traduire ce morceau d'une autre fonction, celle d'ici attend
        let tv = a.tv.iter().map(|t| subst(t, &args)).collect();
        let ici = (std::mem::replace(&mut self.a, a), std::mem::replace(&mut self.k, k as usize), std::mem::replace(&mut self.args, args), std::mem::replace(&mut self.tv, tv), std::mem::take(&mut self.vivantes), self.garde.take(),
            std::mem::take(&mut self.ou), std::mem::take(&mut self.vu), std::mem::take(&mut self.chez), std::mem::take(&mut self.muette), std::mem::replace(&mut self.fin, apres), self.bas, self.fond);
        let rapide = if let Some(&r) = self.rapides.get(&v) { r } else {
            let s = std::mem::take(&mut self.s); (self.bas, self.fond) = (-48, -48);
            let r = self.sortie_rapide(suite); self.s = s; self.rapides.insert(v, r); r
        }.filter(|r| r.court);
        if let Some(r) = rapide { self.chez_appelant = true; self.sans_cadre(suite, r, 32); self.chez_appelant = false }
        (self.a, self.k, self.args, self.tv, self.vivantes, self.garde, self.ou, self.vu, self.chez, self.muette, self.fin, self.bas, self.fond) = ici;
        if !rapide.is_some_and(|r| r.tout) { self.s.c.push(0xE8); self.s.fonction(if rapide.is_some() { v | PLEIN } else { v }) }
        self.s.pose(apres);
    }
    fn cherche_finaux(&mut self, s: Id, fin: bool) { // les appels à soi-même que rien ne suit
        let a = self.a;
        match a.n[s as usize] {
            N::Bloc(l, ..) => { let l = a.liste(l); for (i, &s) in l.iter().enumerate() { self.cherche_finaux(s, i + 1 == l.len() && fin || i + 2 == l.len() && matches!(a.n[l[i + 1] as usize], N::Ret)) } }
            N::If(_, x, y) => { self.cherche_finaux(x, fin); self.cherche_finaux(y, fin) }
            N::While(_, _, _, c) => self.cherche_finaux(c, false),
            N::Call(k, ..) if fin && k as usize == self.k => self.finaux.push(s),
            _ => {}
        }
    }
    fn sort(&self, s: Id) -> bool { match self.a.n[s as usize] { N::Ret => true, N::If(_, x, y) => self.sort(x) || y != 0 && self.sort(y), N::Bloc(l, ..) => self.a.liste(l).iter().any(|&s| self.sort(s)), _ => false } }
    fn place_simple(&self, p: Id) -> bool { let N::Place(_, l) = self.a.n[p as usize] else { unreachable!() }; self.a.chemin(l).iter().all(|p| if let Pas::Case(e) | Pas::Octet(e) = *p { self.simple(e) } else { true }) }
    fn simple(&self, s: Id) -> bool {
        let a = self.a;
        let place = |p| self.place_simple(p);
        match a.n[s as usize] {
            N::Vide | N::Ret | N::Int(_) | N::Bool(_) => true,
            N::Non(x) => self.simple(x), N::Bin(_, x, y) => self.simple(x) && self.simple(y), // un texte, lui, n'est jamais simple : le comparer appelle une aide
            N::Len(p) => place(p), N::Place(..) => matches!(self.ty(s), Ty::Int | Ty::Bool) && place(s),
            N::Set(l, e) => matches!(self.ty(l), Ty::Int | Ty::Bool) && place(l) && self.simple(e),
            N::If(c, x, y) => self.simple(c) && self.simple(x) && self.simple(y),
            N::Bloc(l, ..) => a.liste(l).iter().all(|&s| self.simple(s)),
            _ => false,
        }
    }

    // ── Places ──
    fn pointe(&mut self, m: M, k: i32) -> M { if let R(r) = m { Mem(r, k) } else { self.s.charge(RAX, m); Mem(RAX, k) } } // suit le pointeur rangé en m
    // Traduit un chemin. Peut abîmer rax, rcx, rdx et les intermédiaires de rang d et plus ; la place rendue peut citer rax et rcx.
    fn lieu(&mut self, id: Id, d: usize) -> M { self.suit(id, d, false) } // pour lire
    fn lieu_vrai(&mut self, id: Id, d: usize) -> M { self.suit(id, d, true) } // pour écrire ou prendre l'adresse
    // Le premier pas à travers un paramètre est déjà fait s'il est passé par valeur, ou si un registre double ce qu'il montre.
    fn depart(&self, x: u32, c: &'g [Pas], vrai: bool) -> (M, T, &'g [Pas]) {
        let (i, t) = (x as usize, self.tv[x as usize]);
        if let (Some((_, reste)), Ty::Un(K::Ref | K::Mut, u)) = (c.split_first(), t) {
            if self.par_valeur(x) { assert!(!vrai || !reste.is_empty() || self.echange(x), "écriture d'un paramètre passé par valeur"); return (self.ou[i], *u, reste) }
            if let (Some(r), true) = (self.vu[i], !vrai || !reste.is_empty()) { return (R(r), *u, reste) }
        }
        (self.ou[i], t, c)
    }
    fn par_valeur(&self, x: u32) -> bool { self.passe[self.k].get(x as usize).is_some_and(|&p| p != Passe::Adresse) }
    fn echange(&self, x: u32) -> bool { self.passe[self.k].get(x as usize) == Some(&Passe::Echange) }
    fn relit(&mut self, id: Id) { // après une écriture : si elle a remplacé ce que montre un paramètre, son double suit
        let N::Place(x, l) = self.a.n[id as usize] else { unreachable!() };
        if l.1 - l.0 == 1 { self.relit_param(x) }
    }
    fn relit_param(&mut self, x: u32) { if let Some(r) = self.vu[x as usize] { let m = self.pointe(self.ou[x as usize], 0); self.s.charge(r, m) } }
    fn suit(&mut self, id: Id, d: usize, vrai: bool) -> M {
        let a = self.a;
        let N::Place(x, l) = a.n[id as usize] else { unreachable!() };
        let (mut m, mut t, reste) = self.depart(x, a.chemin(l), vrai);
        for &p in reste {
            let u = self.g.apres(t, p);
            m = match p {
                Pas::Deref(K::Cell) => m, Pas::Deref(K::Rc | K::Arc) => self.pointe(m, 8), Pas::Deref(_) => self.pointe(m, 0),
                Pas::Champ(i) => { let c = self.champs(t); plus(m, 8 * c[i as usize] as i32) }
                Pas::Case(e) | Pas::Octet(e) => {
                    let octet = matches!(p, Pas::Octet(_));
                    let n = if octet { 1 } else { self.mots(u) as i32 };
                    match self.direct(e) {
                        Some(O::I(k)) if !octet && (k as i64 * n as i64) < 1 << 27 && k >= 0 => self.pointe(m, 16 + 8 * k * n),
                        Some(o) => {
                            let Mem(b, k) = self.pointe(m, 16) else { unreachable!() };
                            let i = match (o, n) { (O::M(R(r)), 1) => r, (O::M(m @ (R(_) | Mem(..))), _) => { self.s.fois(RCX, m, n); RCX } _ => { self.charge(RCX, o); self.s.fois(RCX, R(RCX), n); RCX } };
                            if octet { M::O(b, i, k) } else { M::X(b, i, k) }
                        }
                        None => {
                            let (mobile, bas) = (matches!(m, Mem(RAX, _) | M::X(..)), self.bas);
                            let c = if mobile { self.s.charge(RAX, m); let c = self.garde(d); self.s.range(c, RAX); Some(c) } else { None };
                            self.mot(e, d + mobile as usize);
                            self.s.fois(RCX, R(RAX), n);
                            let b = if let Some(c) = c { self.s.charge(RAX, c); RAX } else { let Mem(b, _) = self.pointe(m, 0) else { unreachable!() }; b };
                            self.bas = bas;
                            if octet { M::O(b, RCX, 16) } else { M::X(b, RCX, 16) }
                        }
                    }
                }
            };
            t = u;
        }
        m
    }
    fn garde(&mut self, d: usize) -> M { // où tenir la valeur intermédiaire de rang d : r8 à r11, puis la pile
        let d = d + self.rang; if d < 4 { R(R8 + d as u8) } else { Mem(RBP, self.coin(1)) }
    }
    fn direct(&mut self, e: Id) -> Option<O> { // ce qui se lit sans une seule instruction
        let a = self.a;
        let (e, long) = match a.n[e as usize] { N::Int(k) => return i32::try_from(k).ok().map(O::I), N::Bool(b) => return Some(O::I(b as i32)), N::Len(p) => (p, true), N::Place(..) => (e, false), _ => return None };
        let N::Place(x, l) = a.n[e as usize] else { unreachable!() };
        let (mut m, mut t, reste) = self.depart(x, a.chemin(l), false);
        for &p in reste {
            m = match (p, m) {
                (Pas::Deref(K::Cell), _) => m, (Pas::Deref(K::Rc | K::Arc), R(r)) => Mem(r, 8), (Pas::Deref(_), R(r)) => Mem(r, 0),
                (Pas::Champ(i), Mem(..)) => { let c = self.champs(t); plus(m, 8 * c[i as usize] as i32) } _ => return None,
            };
            t = self.g.apres(t, p);
        }
        if long { if let R(r) = m { Some(O::M(Mem(r, 0))) } else { None } } else { Some(O::M(m)) }
    }
    fn charge(&mut self, r: u8, o: O) { match o { O::I(k) => self.s.imm(r, k as i64), O::M(m) => self.s.charge(r, m) } }
    // Une place qui doit survivre à un appel : son adresse est rangée sur la pile si elle passe par rax ou rcx.
    fn cible(&mut self, id: Id) -> (M, bool) {
        if let N::Place(x, l) = self.a.n[id as usize] && let ([Pas::Deref(K::Ref | K::Mut)], m @ Mem(..), false) = (self.a.chemin(l), self.ou[x as usize], self.par_valeur(x)) { return (m, true) } // son adresse y est déjà
        match self.lieu_vrai(id, 0) { m @ (R(_) | Mem(RBP | 3 | 6 | 7 | 12..=14, _)) => (m, false), m => { self.s.adresse(RAX, m); let c = Mem(RBP, self.coin(1)); self.s.range(c, RAX); (c, true) } }
    }
    fn via(&mut self, c: (M, bool)) -> M { if c.1 { self.s.charge(RAX, c.0); Mem(RAX, 0) } else { c.0 } }
    fn transfere(&mut self, de: M, vers: M, n: u32) { // abîme rdx, et au-delà de 8 mots rcx, r10, r11
        if n <= 8 { for i in 0..n as i32 { self.s.charge(RDX, plus(de, 8 * i)); self.s.range(plus(vers, 8 * i), RDX) } return }
        self.s.adresse(R10, de); self.s.adresse(R11, vers); self.s.imm(RCX, n as i64);
        let l = self.s.etiquette(); self.s.pose(l);
        self.s.charge(RDX, M::X(R10, RCX, -8)); self.s.range(M::X(R11, RCX, -8), RDX); self.s.calcul_imm(SUB, R(RCX), 1); self.s.saute_si(NE, l);
    }
    fn detruit(&mut self, m: M, t: T) {
        if !self.possede(t) { return }
        let (f, l, b) = (self.forme(t), self.s.etiquette(), self.bas);
        if self.mots(t) == 1 { self.s.compare_imm(m, 0); self.s.saute_si(E, l) }
        if let R(r) = m { let c = Mem(RBP, self.coin(1)); self.s.range(c, r); self.s.adresse(RDX, c) } else { self.s.adresse(RDX, m) }
        self.s.imm(R8, f as i64); self.s.aide(Aide::Libere); self.s.pose(l); self.bas = b;
    }
    fn reussi(&mut self, p: Pos) { let l = self.s.etiquette(); self.arrets.push((l, p)); self.s.nul(RAX); self.s.saute_si(E, l) } // une aide qui rend 0 arrête le programme

    // ── Expressions ──
    // Valeur d'un mot, dans rax. Pour un `int` ou un `bool`, les intermédiaires de rang inférieur à d sont conservés.
    fn mot(&mut self, e: Id, d: usize) {
        if let Some(o) = self.direct(e) {
            self.charge(RAX, o);
            if let (N::Place(..), O::M(m)) = (self.a.n[e as usize], o) { let t = self.ty(e); if self.possede(t) { if let R(r) = m { self.s.imm(r, 0) } else { self.s.range_imm(m, 0) } } }
            return;
        }
        let (p, b) = (self.a.pos[e as usize], self.bas);
        match self.a.n[e as usize] {
            N::Int(k) => self.s.imm(RAX, k),
            N::Texte(i) => { let c = self.constante(&self.a.textes[i as usize]); self.s.imm(RAX, c) }
            N::Non(a) => { self.mot(a, d); self.s.calcul_imm(XOR, R(RAX), 1) }
            N::Bin(Op::Et | Op::Ou, ..) => {
                let (faux, fin) = (self.s.etiquette(), self.s.etiquette());
                self.saut(e, false, faux, d); self.s.imm(RAX, 1); self.s.saute(fin); self.s.pose(faux); self.s.imm(RAX, 0); self.s.pose(fin);
            }
            N::Bin(op @ (Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge), x, y) => { let cc = self.compare(op, x, y, d); self.s.c.extend([0x0F, 0x90 | cc, 0xC0]); self.s.op(&[0x0F, 0xB6], RAX, R(RAX)) }
            N::Bin(op, x, y) => self.calcule(op, x, y, d),
            N::Place(..) | N::Cite(_) => { let e = if let N::Cite(p) = self.a.n[e as usize] { p } else { e }; let m = self.lieu(e, d); self.s.charge(RAX, m) } // les déplacements passent par `direct`
            N::Len(a) => { let m = self.lieu(a, d); let m = self.pointe(m, 0); self.s.charge(RAX, m) }
            N::Ref(_, a, avant) => {
                self.instr(avant); let m = self.lieu_vrai(a, 0);
                let m = if let (R(r), N::Place(x, _)) = (m, self.a.n[a as usize]) { let c = self.chez[x as usize].expect("une variable prêtée a une place"); self.s.range(c, r); c } else { m };
                self.s.adresse(RAX, m)
            }
            N::New(k @ (K::Box | K::Rc | K::Arc), a) => {
                let (n, compte) = (self.mots(self.ty(a)), (k != K::Box) as u32);
                let c = self.coin(n); self.valeur(a, c);
                self.s.imm(RDX, (n + compte) as i64); self.s.aide(Aide::Boite); self.reussi(p);
                if compte == 1 { self.s.range_imm(Mem(RAX, 0), 1) }
                self.transfere(Mem(RBP, c), Mem(RAX, 8 * compte as i32), n);
            }
            N::New(_, a) => self.mot(a, 0), // `cell` et `refcell` d'un mot : sur place
            N::Rep(x, n) => { let c = Mem(RBP, self.coin(1)); self.mot(x, 0); self.s.range(c, RAX); self.mot(n, 0); self.s.charge(R8, R(RAX)); self.s.charge(RDX, c); self.s.aide(Aide::Repete); self.reussi(p) }
            N::Liste((x, y)) if x == y => { let v = self.constantes[0].as_ptr() as i64; self.s.imm(RAX, v) }
            N::Liste(l) => {
                let v = self.a.liste(l);
                let (n, c) = (self.mots(self.ty(v[0])), Mem(RBP, self.coin(1)));
                self.s.imm(RDX, v.len() as i64); self.s.imm(R8, n as i64); self.s.aide(Aide::Bloc); self.reussi(p); self.s.range(c, RAX);
                let r = self.coin(n);
                for (i, &x) in v.iter().enumerate() { self.valeur(x, r); self.s.charge(RAX, c); self.transfere(Mem(RBP, r), Mem(RAX, 16 + 8 * n as i32 * i as i32), n) }
                self.s.charge(RAX, c);
            }
            N::Clone(a) => {
                let (t, m) = (self.ty(e), self.lieu(a, 0));
                match t {
                    Ty::Un(k @ (K::Rc | K::Arc), _) => { self.s.charge(RAX, m); if *k == K::Arc { self.s.c.push(0xF0) } self.s.calcul_imm(ADD, Mem(RAX, 0), 1) }
                    _ if !self.possede(t) => self.s.charge(RAX, m),
                    _ => { let c = self.coin(1); self.duplique(m, c, t, p); self.s.charge(RAX, Mem(RBP, c)) }
                }
            }
            N::Pop(a) => { let m = self.dernier(a, 1); self.s.charge(RAX, m) }
            N::Construit(_) => { let c = self.coin(1); self.valeur(e, c); self.s.charge(RAX, Mem(RBP, c)) }
            n => unreachable!("{n:?}"),
        }
        self.bas = b;
    }
    fn duplique(&mut self, m: M, c: i32, t: T, p: Pos) {
        if let R(r) = m { let s = Mem(RBP, self.coin(1)); self.s.range(s, r); self.s.adresse(R8, s) } else { self.s.adresse(R8, m) }
        let f = self.forme(t); self.s.adresse(RDX, Mem(RBP, c)); self.s.imm(R9, f as i64); self.s.aide(Aide::Copie); self.reussi(p);
    }
    fn dernier(&mut self, a: Id, n: i32) -> M { // `pop` : retire le dernier élément et rend sa place
        let m = self.lieu(a, 0); let b = if let R(r) = m { r } else { self.s.charge(RAX, m); RAX };
        self.s.charge(RCX, Mem(b, 0)); self.s.calcul_imm(SUB, R(RCX), 1); self.s.range(Mem(b, 0), RCX); self.s.fois(RCX, R(RCX), n); M::X(b, RCX, 16)
    }
    fn valeur(&mut self, e: Id, c: i32) { // valeur de n'importe quelle taille, dans le cadre en [rbp+c]
        let (t, p, b) = (self.ty(e), self.a.pos[e as usize], self.bas);
        let n = self.mots(t);
        match self.a.n[e as usize] {
            N::Construit(l) => { let o = self.champs(t); for (i, &x) in self.a.liste(l).iter().enumerate() { self.valeur(x, c + 8 * o[i] as i32) } }
            N::New(K::Mutex, a) => { self.s.range_imm(Mem(RBP, c), 0); self.valeur(a, c + 8) }
            N::New(K::Refcell, a) => self.valeur(a, c),
            _ if n == 1 => {
                if !self.possede(t) && let Some(o) = self.direct(e) { match o { O::I(k) => return self.s.range_imm(Mem(RBP, c), k), O::M(R(r)) => return self.s.range(Mem(RBP, c), r), _ => {} } }
                self.mot(e, 0); self.s.range(Mem(RBP, c), RAX)
            }
            N::Place(x, _) => { // déplacement
                let (m, f) = (self.ou[x as usize], self.forme(t)); self.transfere(m, Mem(RBP, c), n);
                for i in 0..self.formes[f as usize].soins.len() { let k = self.formes[f as usize].soins[i].0; self.s.range_imm(plus(m, 8 * k as i32), 0) }
            }
            N::Clone(a) => { let m = self.lieu(a, 0); self.duplique(m, c, t, p) }
            N::Pop(a) => { let m = self.dernier(a, n as i32); self.transfere(m, Mem(RBP, c), n) }
            n => unreachable!("{n:?}"),
        }
        self.bas = b;
    }
    // Évalue x et y : x reste dans rax, y est rendu là où il se trouve.
    fn deux(&mut self, x: Id, y: Id, d: usize) -> O {
        if let Some(o) = self.direct(y) { self.mot(x, d); return o }
        if let Some(o) = self.direct(x) { self.mot(y, d); self.s.charge(RCX, R(RAX)); self.charge(RAX, o); return O::M(R(RCX)) }
        let b = self.bas;
        let c = if !self.avant_cadre && self.appelle[y as usize] { Mem(RBP, self.coin(1)) } else { self.garde(d) };
        self.mot(x, d); self.s.range(c, RAX); self.mot(y, d + 1); self.s.charge(RCX, R(RAX)); self.s.charge(RAX, c); self.bas = b; O::M(R(RCX))
    }
    fn compare(&mut self, op: Op, x: Id, y: Id, d: usize) -> u8 {
        if *self.a.t[x as usize] == Ty::Text {
            let (b, c) = (self.bas, Mem(RBP, self.coin(1)));
            self.mot(x, 0); self.s.range(c, RAX); self.mot(y, 0); self.s.charge(R8, R(RAX)); self.s.charge(RDX, c); self.s.aide(Aide::Egaux); self.s.nul(RAX); self.bas = b;
            return if op == Op::Eq { NE } else { E };
        }
        let mut envers = false; // y comparé à x
        match (self.direct(x), self.direct(y)) {
            (Some(O::M(m)), Some(O::I(k))) => self.s.compare_imm(m, k),
            (Some(O::M(R(r))), Some(O::M(m))) => self.s.calcul(CMP, r, m),
            (Some(O::M(m)), Some(O::M(R(r)))) => { self.s.calcul(CMP, r, m); envers = true }
            (Some(o), None) => { self.mot(y, d); match o { O::I(k) => self.s.compare_imm(R(RAX), k), O::M(m) => self.s.calcul(CMP, RAX, m) } envers = true }
            (None, Some(o @ (O::I(_) | O::M(R(_))))) if let N::Place(..) = self.a.n[x as usize] => {
                let mut m = self.lieu(x, d); if let M::O(..) = m { self.s.charge(RAX, m); m = R(RAX) }
                match o { O::I(k) => self.s.compare_imm(m, k), O::M(R(r)) => { self.s.calcul(CMP, r, m); envers = true } _ => unreachable!() }
            }
            _ => match self.deux(x, y, d) { O::I(k) => self.s.compare_imm(R(RAX), k), O::M(m) => self.s.calcul(CMP, RAX, m) },
        }
        match (op, envers) { (Op::Eq, _) => E, (Op::Ne, _) => NE, (Op::Lt, false) | (Op::Gt, true) => L_, (Op::Le, false) | (Op::Ge, true) => LE, (Op::Gt, false) | (Op::Lt, true) => G, _ => GE }
    }
    fn calcule(&mut self, op: Op, x: Id, y: Id, d: usize) {
        let (x, y) = if matches!(op, Op::Plus | Op::Fois) && self.direct(y).is_none() && self.direct(x).is_some() { (y, x) } else { (x, y) };
        if let (Op::Div | Op::Mod, N::Int(k)) = (op, self.a.n[y as usize]) && !(-1..=1).contains(&k) { self.mot(x, d); return self.divise(op, k) }
        if let (Op::Fois, Some(O::M(m)), Some(O::I(k))) = (op, self.direct(x), self.direct(y)) { return self.s.fois(RAX, m, k) }
        let o = self.deux(x, y, d);
        match (op, o) {
            (Op::Plus, O::I(k)) => self.s.calcul_imm(ADD, R(RAX), k), (Op::Moins, O::I(k)) => self.s.calcul_imm(SUB, R(RAX), k), (Op::Fois, O::I(k)) => self.s.fois(RAX, R(RAX), k),
            (Op::Plus, O::M(m)) => self.s.calcul(ADD, RAX, m), (Op::Moins, O::M(m)) => self.s.calcul(SUB, RAX, m), (Op::Fois, O::M(m)) => self.s.op(&[0x0F, 0xAF], RAX, m),
            _ => { self.charge(RCX, o); self.s.c.extend([0x48, 0x99]); self.s.op(&[0xF7], 7, R(RCX)); if op == Op::Mod { self.s.charge(RAX, R(RDX)) } } // cqo ; idiv rcx
        }
    }
    fn divise(&mut self, op: Op, k: i64) { // rax / k ou rax % k, arrondi vers zéro, sans l'instruction de division : de 10 à 18 cycles gagnés
        let deux = k > 0 && k & (k - 1) == 0;
        if op == Op::Mod || !deux { self.s.charge(RCX, R(RAX)) }
        if deux { // 2^n
            let n = k.trailing_zeros() as u8;
            self.s.charge(RDX, R(RAX)); if n > 1 { self.s.decale(7, RDX, 63) } self.s.decale(5, RDX, 64 - n); self.s.calcul(ADD, RAX, R(RDX));
            if op == Op::Div { return self.s.decale(7, RAX, n) }
            self.s.decale(5, RAX, n); self.s.decale(4, RAX, n);
        } else { // la moitié haute de rax * m, décalée de n
            let (m, n) = magie(k);
            let corrige = (m < 0) != (k < 0); // m ne tient pas sur 64 bits signés : il manque un rax, gardé dans rcx
            self.s.imm(RDX, m); self.s.op(&[0xF7], 5, R(RDX));
            if corrige { self.s.calcul(if k > 0 { ADD } else { SUB }, RDX, R(RCX)) }
            self.s.charge(RAX, R(RDX)); self.s.decale(5, RAX, 63); // le signe, que le décalage ne change pas : les deux se font en même temps
            if n > 0 { self.s.decale(7, RDX, n) }
            self.s.calcul(ADD, RAX, R(RDX));
            if op == Op::Div { return }
            if let Ok(k) = i32::try_from(k) { self.s.fois(RAX, R(RAX), k) } else { self.s.imm(RDX, k); self.s.op(&[0x0F, 0xAF], RAX, R(RDX)) }
        }
        self.s.calcul(SUB, RCX, R(RAX)); self.s.charge(RAX, R(RCX)); // le reste
    }
    fn mot_dans(&mut self, e: Id, r: u8) { // valeur d'un mot, dans un registre gardé
        let t = self.ty(e);
        if !self.possede(t) && let Some(o) = self.direct(e) { return self.charge(r, o) }
        if let N::Bin(op @ (Op::Plus | Op::Moins), x, y) = self.a.n[e as usize] && let (Some(x), Some(y)) = (self.direct(x), self.direct(y)) {
            let (x, y) = if op == Op::Plus && (y == O::M(R(r)) || matches!(x, O::I(_))) { (y, x) } else { (x, y) };
            if x == O::M(R(r)) || y != O::M(R(r)) {
                self.charge(r, x);
                let op = if op == Op::Plus { ADD } else { SUB };
                return match y { O::I(k) => self.s.calcul_imm(op, R(r), k), O::M(m) => self.s.calcul(op, r, m) };
            }
        }
        match self.a.n[e as usize] {
            N::Place(..) if !self.possede(t) => { let m = self.lieu(e, 0); self.s.charge(r, m) } // sinon c'est un déplacement, qui vide la source
            N::Len(p) => { let m = self.lieu(p, 0); let m = self.pointe(m, 0); self.s.charge(r, m) }
            _ => { self.mot(e, 0); self.s.charge(r, R(RAX)) }
        }
    }
    fn saut(&mut self, e: Id, quand: bool, l: u32, d: usize) { // va en l si e vaut `quand`
        match self.a.n[e as usize] {
            N::Bool(b) => if b == quand { self.s.saute(l) },
            N::Non(a) => self.saut(a, !quand, l, d),
            N::Bin(op @ (Op::Et | Op::Ou), x, y) => {
                if (op == Op::Ou) == quand { self.saut(x, quand, l, d); self.saut(y, quand, l, d) }
                else { let fin = self.s.etiquette(); self.saut(x, !quand, fin, d); self.saut(y, quand, l, d); self.s.pose(fin) }
            }
            N::Bin(op, x, y) => { let cc = self.compare(op, x, y, d); self.s.saute_si(cc ^ !quand as u8, l) }
            _ => { self.mot(e, d); self.s.nul(RAX); self.s.saute_si(E ^ quand as u8, l) }
        }
    }

    // ── Instructions ──
    fn quitte(&mut self, reste: usize) { for i in (reste..self.vivantes.len()).rev() { let x = self.vivantes[i] as usize; self.detruit(self.ou[x], self.tv[x]) } }
    fn deverrouille(&mut self) { if let Some(g) = self.garde { self.s.charge(RAX, g); self.s.range_imm(Mem(RAX, 0), 0) } }
    fn morceau(&mut self, e: Id) -> Aide { // un morceau de `write` ou `append` : texte en r8 et r9, ou nombre en r8
        self.mot(e, 0);
        if *self.a.t[e as usize] == Ty::Text { self.s.adresse(R8, Mem(RAX, 16)); self.s.charge(R9, Mem(RAX, 0)); return Aide::Ajoute }
        self.s.charge(R8, R(RAX)); if *self.a.t[e as usize] == Ty::Int { Aide::AjouteInt } else { Aide::AjouteBool }
    }
    fn instr(&mut self, id: Id) {
        let (a, p, b) = (self.a, self.a.pos[id as usize], self.bas);
        match a.n[id as usize] {
            N::Vide => {}
            N::Val(x, _) if self.muette[x as usize] => {} // seuls les contrats la lisent
            N::Val(x, e) => { match self.ou[x as usize] { Mem(_, c) => self.valeur(e, c), R(r) => self.mot_dans(e, r), _ => unreachable!() } self.vivantes.push(x) }
            N::Set(l, e) => self.affecte(l, e),
            N::Swap(x, y) => { // aucun indice n'appelle d'aide : r8 et r9 tiennent bon
                let n = self.mots(self.ty(x));
                let mut mx = self.lieu_vrai(x, 0);
                if n > 1 || match mx { M::X(b, i, _) => b <= RDX || i <= RDX, Mem(b, _) => b <= RDX, _ => false } { self.s.adresse(R8, mx); mx = Mem(R8, 0) }
                let mut my = self.lieu_vrai(y, 1);
                if n == 1 {
                    self.s.charge(RDX, mx); self.s.charge(R9, my);
                    if let R(_) = my { self.s.range(mx, R9); self.s.range(my, RDX) } else { self.s.range(my, RDX); self.s.range(mx, R9) } // un registre peut servir d'indice à l'autre place : il change en dernier
                } else {
                    self.s.adresse(R9, my); my = Mem(R9, 0);
                    let l = self.s.etiquette();
                    let (fois, i) = if n <= 8 { (n as i32, None) } else { self.s.imm(RCX, n as i64); self.s.pose(l); (1, Some(RCX)) };
                    for k in 0..fois {
                        let (mx, my) = if let Some(i) = i { (M::X(R8, i, -8), M::X(R9, i, -8)) } else { (plus(mx, 8 * k), plus(my, 8 * k)) };
                        self.s.charge(RDX, mx); self.s.charge(RAX, my); self.s.range(mx, RAX); self.s.range(my, RDX);
                    }
                    if i.is_some() { self.s.calcul_imm(SUB, R(RCX), 1); self.s.saute_si(NE, l) }
                }
                self.relit(x); self.relit(y);
            }
            N::Push(l, e) => {
                let n = self.mots(self.ty(e));
                let sur_place = if n > 1 || self.possede(self.ty(e)) { None } else { self.direct(e) }; // sinon la valeur attend sur la pile, à l'abri de l'aide
                let c = if sur_place.is_some() { 0 } else { let c = self.coin(n); self.valeur(e, c); c };
                let v = self.cible(l); let m = self.via(v); self.s.charge(RAX, m);
                let ok = self.s.etiquette();
                self.s.charge(RCX, Mem(RAX, 0)); self.s.calcul(CMP, RCX, Mem(RAX, 8)); self.s.saute_si(L_, ok);
                self.s.charge(RDX, R(RAX)); self.s.imm(R8, n as i64); self.s.aide(Aide::Grandit); self.reussi(p);
                self.s.charge(RDX, R(RAX)); let m = self.via(v); self.s.range(m, RDX); self.relit(l); self.s.charge(RAX, R(RDX)); self.s.charge(RCX, Mem(RAX, 0));
                self.s.pose(ok);
                if let Some(o) = sur_place { self.charge(RDX, o) }
                self.s.calcul_imm(ADD, Mem(RAX, 0), 1); self.s.fois(RCX, R(RCX), n as i32);
                if sur_place.is_some() { self.s.range(M::X(RAX, RCX, 16), RDX) } else { self.transfere(Mem(RBP, c), M::X(RAX, RCX, 16), n) }
            }
            N::Append(l, v) => {
                let c = self.cible(l);
                for &e in a.liste(v) { let f = self.morceau(e); let m = self.via(c); self.s.charge(RDX, m); self.s.aide(f); self.reussi(p); self.s.charge(RDX, R(RAX)); let m = self.via(c); self.s.range(m, RDX) }
                self.relit(l);
            }
            N::Write(v) => {
                for &e in a.liste(v) { let f = match self.morceau(e) { Aide::AjouteInt => Aide::EcritInt, Aide::AjouteBool => Aide::EcritBool, _ => Aide::Ecrit }; self.s.charge(RDX, R(R8)); if let Aide::Ecrit = f { self.s.charge(R8, R(R9)) } self.s.aide(f) }
                self.s.aide(Aide::FinEcrit);
            }
            N::Ret if self.avant_cadre => self.retour(),
            N::Ret => { self.quitte(0); self.deverrouille(); self.s.saute(self.fin) }
            N::Call(k, l, d) => {
                let l = a.liste(l); self.sortants = self.sortants.max(l.len());
                if self.finaux.contains(&id) && self.recommence(k, l, d, p) { self.bas = b; return }
                let (v, rendus) = (self.appelee(k, d, p), self.arguments(k, l));
                self.appel(v); self.reprend(k, l, &rendus);
            }
            N::Par(l) => {
                let l = a.liste(l);
                let n: usize = l.iter().map(|&c| { let N::Call(_, l, _) = a.n[c as usize] else { unreachable!() }; 2 + a.liste(l).len() }).sum();
                let (c, mut i) = (self.coin(n as u32), 0);
                for &x in l {
                    let N::Call(k, args, d) = a.n[x as usize] else { unreachable!() };
                    let (v, args) = (self.appelee(k, d, p), a.liste(args));
                    self.s.c.extend([0x48, 0x8D, 0x05]); self.s.fonction(v); // lea rax, [la fonction]
                    self.s.range(Mem(RBP, c + 8 * i), RAX); self.s.range_imm(Mem(RBP, c + 8 * i + 8), args.len() as i32);
                    for (j, &e) in args.iter().enumerate() { let r = self.argument(e, k, j, Mem(RBP, c + 8 * i + 16)); assert!(r.is_none(), "un thread ne rend rien"); i += 1 }
                    i += 2;
                }
                self.s.adresse(RDX, Mem(RBP, c)); self.s.imm(R8, l.len() as i64); self.s.aide(Aide::Par); self.reussi(0);
                for &x in l { let N::Call(k, args, _) = a.n[x as usize] else { unreachable!() }; self.reprend(k, a.liste(args), &[]) }
            }
            N::Lock(x, l, corps) => {
                let (g, m) = (self.ou[x as usize - 1], self.lieu_vrai(l, 0)); self.s.adresse(RAX, m);
                let mutex = matches!(self.ty(l), Ty::Un(K::Mutex, _));
                if mutex {
                    let ok = self.s.etiquette();
                    self.s.range(g, RAX); self.s.imm(RCX, 1); self.s.op(&[0x87], RCX, Mem(RAX, 0)); self.s.nul(RCX); self.s.saute_si(E, ok);
                    self.s.charge(RDX, R(RAX)); self.s.aide(Aide::Verrouille); self.reussi(0); self.s.pose(ok); self.s.charge(RAX, g); self.s.calcul_imm(ADD, R(RAX), 8);
                }
                self.s.range(self.ou[x as usize], RAX);
                self.garde = mutex.then_some(g); self.instr(corps); self.deverrouille(); self.garde = None;
            }
            N::Bloc(l, ..) => { let n = self.vivantes.len(); for &s in a.liste(l) { self.instr(s) } self.quitte(n); self.vivantes.truncate(n) }
            N::If(c, x, y) if let Some(l) = self.choix(c, x, y) => self.choisit(c, &l),
            N::If(c, x, y) => {
                let (sinon, fin) = (self.s.etiquette(), self.s.etiquette());
                if let N::Bloc(l, ..) = a.n[x as usize] && let [s] = *a.liste(l) && let N::Ret = a.n[s as usize] && (!self.avant_cadre || self.chez_appelant) && self.garde.is_none() && !self.vivantes.clone().iter().any(|&x| self.possede(self.tv[x as usize])) {
                    self.saut(c, true, self.fin, 0); return self.instr(y); // rien à rendre avant de sortir
                }
                self.saut(c, false, sinon, 0); self.instr(x);
                if y != 0 { self.s.saute(fin) } self.s.pose(sinon); self.instr(y); self.s.pose(fin);
            }
            N::While(c, _, _, corps) => { // le test est en bas : un seul saut par tour. Et une première fois en haut, pour ne pas sauter à l'entrée
                let (tour, fin) = (self.s.etiquette(), self.s.etiquette());
                self.saut(c, false, fin, 0); self.s.pose(tour); self.instr(corps); self.saut(c, true, tour, 0); self.s.pose(fin);
            }
            n => unreachable!("{n:?}"),
        }
        self.bas = b;
    }
    // `if c { x = y + k }`, quand x est en registre et y à portée de main : calculer y + k dans tous les cas, puis ne le copier
    // dans x que si c est vrai. Le processeur n'a rien à deviner, donc rien à refaire quand c est imprévisible. De même pour
    // plusieurs changements, et pour ceux du `else` : la comparaison ne se fait qu'une fois, et un changement sans effet n'en
    // trouble pas un autre. Seuls conviennent les calculs sans danger même si c est faux : une case ou une division attendent,
    // elles, que c soit vrai.
    fn choix(&mut self, c: Id, oui: Id, non: Id) -> Option<Vec<Choix>> {
        let a = self.a;
        let N::Bin(Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge, g, _) = a.n[c as usize] else { return None };
        if *a.t[g as usize] == Ty::Text { return None }
        let mut r = vec![];
        for (si, corps) in [(true, oui), (false, non)] {
            let l = match a.n[corps as usize] { N::Bloc(l, ..) => a.liste(l), N::Vide => &[], _ => return None };
            for &s in l {
                let N::Set(l, e) = a.n[s as usize] else { return None };
                let N::Place(x, chemin) = a.n[l as usize] else { unreachable!() };
                if chemin.0 == chemin.1 && self.muette[x as usize] { continue }
                if !self.echange(x) && (chemin.0 != chemin.1 || !matches!(self.tv[x as usize], Ty::Int | Ty::Bool)) { return None }
                let R(x) = self.ou[x as usize] else { return None };
                let (y, k) = match a.n[e as usize] {
                    N::Bin(Op::Plus, y, k) if let Some(O::I(k)) = self.direct(k) => (y, k),
                    N::Bin(Op::Plus, k, y) if let Some(O::I(k)) = self.direct(k) => (y, k),
                    N::Bin(Op::Moins, y, k) if let Some(O::I(k)) = self.direct(k) => (y, k.checked_neg()?),
                    _ => (e, 0),
                };
                r.push(match self.direct(y)? { y @ O::M(R(_)) => Choix { si, x, y, k }, y if k == 0 && matches!(y, O::I(_) | O::M(Mem(RBP, _))) => Choix { si, x, y, k }, _ => return None });
            }
        }
        (1..=CHOIX_MAX).contains(&r.len()).then_some(r)
    }
    fn choisit(&mut self, c: Id, l: &[Choix]) {
        let N::Bin(op, g, d) = self.a.n[c as usize] else { unreachable!() };
        let cc = self.compare(op, g, d, 0);
        for &Choix { si, x, y, k } in l {
            let m = match y { // ni `mov` ni `lea` ne touchent au résultat de la comparaison
                O::I(k) => { self.s.range_imm(R(RAX), k); R(RAX) }
                O::M(R(y)) if k != 0 => { self.s.adresse(RAX, Mem(y, k)); R(RAX) }
                O::M(m) => m,
            };
            self.s.op(&[0x0F, 0x40 | cc ^ !si as u8], x, m); // cmov ; le dernier bit inverse la condition
        }
    }
    fn appelee(&mut self, k: u32, d: u32, p: Pos) -> u32 { let t = self.a.versions[d as usize].iter().map(|t| subst(t, &self.args)).collect(); self.version(k, t, p) }
    // Un dernier appel à soi-même : donner aux paramètres leurs nouvelles valeurs et reprendre au début, sans empiler. Impossible
    // s'il reste quelque chose à rendre, ou si un argument peut mener à une variable d'ici, que le tour suivant réutilise.
    fn recommence(&mut self, k: u32, l: &[Id], d: u32, p: Pos) -> bool {
        let a = self.a;
        if self.garde.is_some() || self.vivantes.clone().iter().any(|&x| self.possede(self.tv[x as usize])) { return false }
        let v = self.appelee(k, d, p); if self.versions[v as usize].1 != self.args { return false }
        let n = a.params;
        let change = |s: &Self, x: u32| x as usize >= n || s.change[x as usize];
        let vient_d_ailleurs = |s: &Self, i: usize, e: Id| match a.n[e as usize] {
            _ if s.passe[k as usize][i] == Passe::Echange => s.montre_par(e) == Some(i as u32), // il doit rendre le nôtre
            N::Place(x, l) if l.0 == l.1 && !change(s, x) => true,
            N::Ref(_, p, avant) if s.passe[k as usize][i] == Passe::Valeur => { let Ty::Un(_, t) = s.ty(e) else { unreachable!() }; !s.g.a_ref(t) && (avant == 0 || matches!(t, Ty::Int | Ty::Bool)) && matches!(a.n[p as usize], N::Place(..)) }
            N::Ref(_, p, 0) => { let N::Place(x, l) = a.n[p as usize] else { unreachable!() }; matches!(a.chemin(l).first(), Some(Pas::Deref(K::Ref | K::Mut))) && !change(s, x) }
            _ => false,
        };
        if !l.iter().enumerate().all(|(i, &e)| vient_d_ailleurs(self, i, e)) { return false }
        let nouveaux: Vec<usize> = (0..n).filter(|&i| self.passe[k as usize][i] != Passe::Echange && !matches!(a.n[l[i] as usize], N::Place(x, c) if c.0 == c.1 && x as usize == i)).collect();
        if let [i] = nouveaux[..] { self.argument(l[i], k, i, self.ou[i]); } else { // tous se calculent avant qu'un seul change
            for &i in &nouveaux { self.argument(l[i], k, i, Mem(RSP, 32 + 8 * i as i32)); }
            for &i in &nouveaux { let m = Mem(RSP, 32 + 8 * i as i32); if let R(r) = self.ou[i] { self.s.charge(r, m) } else { self.s.charge(RAX, m); self.s.range(self.ou[i], RAX) } }
        }
        for i in 0..n { self.relit_param(i as u32) }
        for &s in self.tete { self.instr(s) }
        self.s.saute(self.debut); true
    }
    // Met les arguments en place ; rend, pour chaque `Echange`, où ranger ce que l'appel en aura fait : une place, ou celle de son adresse.
    fn arguments(&mut self, k: u32, l: &[Id]) -> Vec<Option<(M, bool)>> {
        let a = self.a;
        // Une aide abîmerait les registres déjà remplis : s'il en faut une, tous attendent d'abord sur la pile.
        let aide = !l.iter().all(|&e| match a.n[e as usize] {
            N::Place(..) | N::Ref(_, _, 0) => true,
            N::Ref(_, _, avant) => { let N::Val(_, v) = a.n[avant as usize] else { unreachable!() }; matches!(a.t[v as usize], Ty::Int | Ty::Bool) && !self.appelle[v as usize] }
            _ => false,
        });
        let mut rendus = vec![];
        for (i, &e) in l.iter().enumerate() {
            let pile = Mem(RSP, 32 + 8 * i as i32);
            if !aide { self.rang = i.min(PAR_REGISTRE) }
            rendus.push(self.argument(e, k, i, if aide || i >= PAR_REGISTRE { pile } else { R(R8 + i as u8) }));
        }
        self.rang = 0;
        if aide { for i in 0..l.len().min(PAR_REGISTRE) { self.s.charge(R8 + i as u8, Mem(RSP, 32 + 8 * i as i32)) } }
        rendus
    }
    fn montre_par(&self, e: Id) -> Option<u32> { // `x` ou `&mut x^` : la variable x, qui montre ce que l'appel modifie
        match self.a.n[e as usize] {
            N::Place(x, l) if l.0 == l.1 => Some(x),
            N::Ref(_, p, 0) => { let N::Place(x, l) = self.a.n[p as usize] else { unreachable!() }; matches!(self.a.chemin(l), [Pas::Deref(K::Ref | K::Mut)]).then_some(x) }
            _ => None,
        }
    }
    fn argument(&mut self, e: Id, k: u32, i: usize, ou: M) -> Option<(M, bool)> {
        let a = self.a;
        let (o, rendu) = match (self.passe[k as usize][i], a.n[e as usize]) {
            (Passe::Adresse, _) => { self.mot(e, 0); (O::M(R(RAX)), None) }
            (Passe::Valeur, _) | (_, N::Ref(_, _, 1..)) => (self.montre(e, ou)?, None), // ce que devient une valeur temporaire ne regarde personne
            _ => {
                let x = self.montre_par(e);
                let c = match (x, a.n[e as usize]) {
                    (Some(x), _) if self.echange(x) => (self.ou[x as usize], false),
                    (Some(x), _) => if let R(r) = self.ou[x as usize] { (Mem(r, 0), false) } else { (self.ou[x as usize], true) }, // l'adresse ne bouge pas pendant l'appel
                    (_, N::Ref(_, p, _)) => self.cible(p),
                    _ => { self.mot(e, 0); let c = Mem(RBP, self.coin(1)); self.s.range(c, RAX); (c, true) }
                };
                (O::M(if let Some(q) = x.and_then(|x| self.vu[x as usize]) { R(q) } else { self.via(c) }), Some(c))
            }
        };
        match o { O::I(k) => self.s.range_imm(ou, k), O::M(R(r)) => self.s.range(ou, r), O::M(m) if let R(r) = ou => self.s.charge(r, m), O::M(m) => { self.s.charge(RAX, m); self.s.range(ou, RAX) } }
        rendu
    }
    fn montre(&mut self, e: Id, ou: M) -> Option<O> { // le mot que montre un argument ; rien s'il est déjà en `ou`
        let a = self.a;
        Some(match a.n[e as usize] {
            N::Ref(_, p, 0) => self.lit(p),
            N::Ref(_, p, avant) => {
                let N::Val(_, v) = a.n[avant as usize] else { unreachable!() };
                if matches!(a.t[v as usize], Ty::Int | Ty::Bool) { if let R(r) = ou { self.mot_dans(v, r); return None } self.mot(v, 0); O::M(R(RAX)) } else { self.instr(avant); self.lit(p) } // un nombre n'a pas besoin de place
            }
            N::Place(x, l) if l.0 == l.1 && self.par_valeur(x) => O::M(self.ou[x as usize]),
            N::Place(x, l) if l.0 == l.1 && self.vu[x as usize].is_some() => O::M(R(self.vu[x as usize].unwrap())),
            _ => { self.mot(e, 0); O::M(Mem(RAX, 0)) }
        })
    }
    fn lit(&mut self, p: Id) -> O { if let Some(o) = self.direct(p) { o } else { O::M(self.lieu(p, 0)) } } // sans déplacer
    fn reprend(&mut self, k: u32, l: &[Id], rendus: &[Option<(M, bool)>]) { // après un appel : range ce qu'il rend, et relit ce que ses `&mut` ont pu remplacer
        for (i, &e) in l.iter().enumerate() {
            if let Some(&Some(c)) = rendus.get(i) {
                let r = if i < PAR_REGISTRE { R8 + i as u8 } else { self.s.charge(RDX, Mem(RSP, 32 + 8 * i as i32)); RDX };
                let m = self.via(c); self.s.range(m, r);
                if let Some(q) = self.montre_par(e).and_then(|x| self.vu[x as usize]) { self.s.charge(q, R(r)) }
            }
            if self.passe[k as usize][i] != Passe::Adresse { continue }
            match self.a.n[e as usize] { N::Ref(true, p, 0) => self.relit(p), N::Place(x, l) if l.0 == l.1 && matches!(self.a.t[e as usize], Ty::Un(K::Mut, _)) => self.relit_param(x), _ => {} }
        }
    }
    fn affecte(&mut self, l: Id, e: Id) {
        let t = self.ty(l);
        let n = self.mots(t);
        let N::Place(x, c) = self.a.n[l as usize] else { unreachable!() };
        if c.0 == c.1 && self.muette[x as usize] { return }
        if self.possede(t) || n > 1 {
            let c = self.coin(n); self.valeur(e, c);
            let v = self.cible(l); let m = self.via(v); self.detruit(m, t); let m = self.via(v); self.transfere(Mem(RBP, c), m, n); return self.relit(l);
        }
        if let (R(r), true) = (self.ou[x as usize], c.0 == c.1 || self.echange(x)) { return self.mot_dans(e, r) }
        if let (Some(r), 1) = (self.vu[x as usize], c.1 - c.0) { self.mot_dans(e, r); let m = self.pointe(self.ou[x as usize], 0); return self.s.range(m, r) } // le double, puis l'original
        if let Some(O::M(m)) = self.direct(l) {
            if let Some(O::I(k)) = self.direct(e) { return self.s.range_imm(m, k) }
            self.mot(e, 0); return self.s.range(m, RAX);
        }
        if let Some(O::I(k)) = self.direct(e) { let m = self.lieu_vrai(l, 0); return self.s.range_imm(m, k) }
        if let Some(O::M(R(r))) = self.direct(e) { let m = self.lieu_vrai(l, 0); return self.s.range(m, r) }
        self.mot(e, 0); let c = self.garde(0); self.s.range(c, RAX); let m = self.lieu_vrai(l, 1); if let R(r) = c { self.s.range(m, r) } // sinon la sortie rapide manque de registres : elle sera refaite dans un cadre
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum O { I(i32), M(M) } // opérande : constante ou place
// Diviser par d revient à multiplier par m puis décaler de 64 + n (Hacker's Delight, § 10-1). Pour |d| >= 2.
fn magie(d: i64) -> (i64, u8) {
    let ad = d.unsigned_abs(); let demi = 1u64 << 63; let t = demi + (d < 0) as u64; let anc = t - 1 - t % ad;
    let (mut p, mut q1, mut r1, mut q2, mut r2) = (63, demi / anc, demi % anc, demi / ad, demi % ad);
    loop {
        p += 1;
        (q1, r1) = (q1.wrapping_mul(2), r1.wrapping_mul(2)); if r1 >= anc { q1 = q1.wrapping_add(1); r1 -= anc }
        (q2, r2) = (q2.wrapping_mul(2), r2.wrapping_mul(2)); if r2 >= ad { q2 = q2.wrapping_add(1); r2 -= ad }
        let reste = ad - r2;
        if !(q1 < reste || q1 == reste && r1 == 0) { break }
    }
    let m = q2.wrapping_add(1) as i64; (if d < 0 { m.wrapping_neg() } else { m }, p as u8 - 64)
}

// ───────────────────────────── Le programme prêt à tourner ─────────────────────────────
pub struct Code { base: usize, taille: usize, debut: usize, formes: std::cell::Cell<Vec<Forme>>, constantes: Vec<Box<[u64]>> }
impl Code {
    pub fn neuf(g: &Prog, k: usize) -> Res<Code> {
        let mut m = Gen { g, code: vec![], liens: vec![], debuts: vec![], pleins: vec![], rapides: HashMap::new(), arret: 0, constantes: vec![Box::new([0, 0])], echec: None, formes: vec![], num_forme: HashMap::new(), a_decrire: vec![], tailles: HashMap::new(), champs: HashMap::new(),
            versions: vec![], num_version: HashMap::new(), combien: HashMap::new(), s: Asm::default(), a: &g.corps[k], args: vec![], tv: vec![], ou: vec![], vu: vec![], chez: vec![], muette: vec![], k: 0, appelle: vec![], bas: 0, fond: 0, sortants: 0,
            vivantes: vec![], garde: None, fin: 0, arrets: vec![], passe: passages(g), avant_cadre: false, chez_appelant: false, rang: 0, debut: 0, tete: &[], finaux: vec![], change: vec![] };
        // entre(contexte, fonction, arguments, nombre) : sauve les registres, recopie les arguments, appelle ; rend 0, ou 1 si le programme s'est arrêté
        let mut s = Asm::default();
        s.c.extend([0x55, 0x53, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57]); // push rbp, rbx, rsi, rdi, r12 à r15
        s.charge(R15, R(RCX)); s.range(Mem(R15, 0), RSP);
        s.op(&[0x8D], RAX, M::X(R8, R9, 0)); s.calcul(SUB, RAX, R(R8)); s.calcul_imm(ADD, R(RAX), 47); s.calcul_imm(AND, R(RAX), -16); s.calcul_imm(ADD, R(RAX), 8); s.calcul(SUB, RSP, R(RAX));
        let (tour, fin, sortie, arret) = (s.etiquette(), s.etiquette(), s.etiquette(), s.etiquette());
        s.pose(tour); s.calcul_imm(SUB, R(R9), 1); s.saute_si(B, fin); s.charge(RAX, M::X(R8, R9, 0)); s.range(M::X(RSP, R9, 32), RAX); s.saute(tour);
        s.pose(fin); for i in 0..PAR_REGISTRE { s.charge(R8 + i as u8, Mem(RSP, 32 + 8 * i as i32)) } s.op(&[0xFF], 2, R(RDX)); s.imm(RAX, 0); s.saute(sortie);
        s.pose(arret); s.imm(RAX, 1);
        s.pose(sortie); s.charge(RSP, Mem(R15, 0)); s.c.extend([0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x5F, 0x5E, 0x5B, 0x5D, 0xC3]);
        s.relie(); m.arret = s.etiq[arret as usize]; m.code = s.c;
        m.version(k as u32, vec![], 0);
        let mut v = 0;
        while v < m.versions.len() { m.fonction(v); if let Some(e) = m.echec.take() { return Err(e) } v += 1 }
        while let Some(t) = m.a_decrire.pop() { m.forme(t); }
        if let Some(e) = m.echec.take() { return Err(e) }
        for &(p, v) in &m.liens { let but = if v == ARRET { m.arret } else if v & PLEIN != 0 { m.pleins[(v ^ PLEIN) as usize] } else { m.debuts[v as usize] }; let d = (but as i64 - p as i64 - 4) as i32; m.code[p..p + 4].copy_from_slice(&d.to_le_bytes()) }
        let Some(base) = executable(&m.code) else { return err(0, "arrêt : mémoire insuffisante") };
        Ok(Code { base, taille: m.code.len(), debut: m.debuts[0], formes: m.formes.into(), constantes: m.constantes })
    }
    #[cfg(test)] pub fn octets(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.base as *const u8, self.taille) } } // SAFETY : la zone reste lisible tant que `self` vit
    pub fn execute(&self, direct: bool) -> Res<Fin> { // une seule fois par programme
        let p = Partage { formes: self.formes.take(), vide: self.constantes[0].as_ptr() as usize, entre: self.base, sortie: Mutex::new(vec![]), direct, terminal: direct && std::io::stdout().is_terminal(), actifs: AtomicUsize::new(0), arret: AtomicBool::new(false) };
        let x = 0u8; // la pile de ce fil fait crate::PILE octets, à peine entamée
        let mut c = Ctx::neuf(&p, &x as *const u8 as usize - crate::PILE + (16 << 20), false);
        // SAFETY : le code vient d'être produit pour ce contexte ; le partage vit jusqu'au retour, et `par` attend ses threads.
        let arrete = unsafe { entree(self.base)(&mut c, self.base + self.debut, std::ptr::null(), 0) } != 0;
        c.vide();
        if arrete { return err(c.pos as Pos, if c.motif == PILE_MOTIF { "arrêt : pile épuisée" } else { "arrêt : mémoire insuffisante" }) }
        Ok(Fin { allocs: c.allocs, frees: c.frees, sortie: p.sortie.into_inner().unwrap() })
    }
}
impl Drop for Code { fn drop(&mut self) { rend(self.base, self.taille) } }

// Mémoire d'abord modifiable, puis exécutable : jamais les deux à la fois.
#[cfg(windows)]
unsafe extern "system" { fn VirtualAlloc(a: usize, n: usize, t: u32, p: u32) -> usize; fn VirtualProtect(a: usize, n: usize, p: u32, avant: *mut u32) -> i32; fn VirtualFree(a: usize, n: usize, t: u32) -> i32; }
#[cfg(windows)]
fn executable(c: &[u8]) -> Option<usize> { // SAFETY : la zone vient d'être obtenue et contient c.len() octets
    unsafe {
        let a = VirtualAlloc(0, c.len(), 0x3000, 4);
        if a == 0 { return None }
        std::ptr::copy_nonoverlapping(c.as_ptr(), a as *mut u8, c.len());
        let mut avant = 0; (VirtualProtect(a, c.len(), 0x20, &mut avant) != 0).then_some(a)
    }
}
#[cfg(windows)]
fn rend(a: usize, _: usize) { unsafe { VirtualFree(a, 0, 0x8000); } }
#[cfg(target_os = "linux")]
unsafe extern "C" { fn mmap(a: usize, n: usize, p: i32, f: i32, d: i32, o: i64) -> isize; fn mprotect(a: usize, n: usize, p: i32) -> i32; fn munmap(a: usize, n: usize) -> i32; }
#[cfg(target_os = "linux")]
fn executable(c: &[u8]) -> Option<usize> { // SAFETY : la zone vient d'être obtenue et contient c.len() octets
    unsafe {
        let a = mmap(0, c.len(), 3, 0x22, -1, 0);
        if a == -1 { return None }
        std::ptr::copy_nonoverlapping(c.as_ptr(), a as *mut u8, c.len());
        (mprotect(a as usize, c.len(), 5) == 0).then_some(a as usize)
    }
}
#[cfg(target_os = "linux")]
fn rend(a: usize, n: usize) { unsafe { munmap(a, n); } }
}
