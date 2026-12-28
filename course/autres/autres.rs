fn fib(n: &i64, r: &mut i64) { *r = *n; if *n < 2 { return } let (mut a, mut b) = (0, 0); fib(&(*n - 1), &mut a); fib(&(*n - 2), &mut b); *r = (a + b) % 1000000007 }
fn produit(a: &Vec<i64>, b: &Vec<i64>, c: &mut Vec<i64>, n: &i64) {
    let mut i = 0;
    while i < *n { let mut j = 0; while j < *n { let (mut s, mut k) = (0, 0); while k < *n { let x = a[(i * *n + k) as usize]; let y = b[(k * *n + j) as usize]; s = (s + x * y) % 1000003; k += 1 } c[(i * *n + j) as usize] = s; j += 1 } i += 1 }
}
fn empile(v: &mut Vec<i64>, x: &i64) { v.push(*x) }
fn somme(v: &mut Vec<i64>, r: &mut i64) { while v.len() > 0 { let x = v.pop().unwrap(); if x > 0 { *r = (*r + x % 1000003) % 1000003 } } }
fn main() {
    match std::env::args().nth(1).unwrap().as_str() {
        "boucle" => { let (mut i, mut s) = (0i64, 0i64); while i < 100000000 { s = (s + i * 7) % 1000003; i += 1 } println!("{s}") }
        "crible" => { let mut v = vec![1i64; 50000000]; let l = v.len() as i64; let mut i = 2i64; while i * i < l { if v[i as usize] == 1 { let mut j = i * i; while j < l { v[j as usize] = 0; j += i } } i += 1 } let (mut n, mut k) = (0, 2); while k < v.len() { if v[k] == 1 { n += 1 } k += 1 } println!("{n}") }
        "fib" => { let mut r = 0; fib(&38, &mut r); println!("{r}") }
        "mat" => { let n = 500i64; let z = || vec![0i64; (n * n) as usize]; let (mut a, mut b, mut c) = (z(), z(), z()); for k in 0..a.len() { a[k] = k as i64 % 1009; b[k] = k as i64 % 2003 } produit(&a, &b, &mut c, &n); let mut h = 0i64; for k in 0..c.len() { h = (h * 31 + c[k] % 1000003) % 1000003 } println!("{h}") }
        "pile" => { let (mut v, mut r) = (vec![], 0); for _ in 0..200 { let mut i = 0; while i < 100000 { empile(&mut v, &i); i += 1 } somme(&mut v, &mut r) } println!("{r}") }
        _ => {}
    }
}
