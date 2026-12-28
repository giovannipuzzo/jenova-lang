// Même quicksort que tri.last, en Rust sûr. Argument : main (écrit à la main), fourni (sort_unstable) ou rien (pas de tri).
fn tri(v: &mut [i64], a: usize, b: usize) {
    if b - a < 2 { return }
    v.swap(a, a + (b - a) / 2);
    let (p, mut i, mut j) = (v[a], a + 1, b - 1);
    while i <= j {
        while i <= j && v[i] < p { i += 1 }
        while i <= j && v[j] > p { j -= 1 }
        if i <= j { v.swap(i, j); i += 1; j -= 1 }
    }
    v.swap(a, j);
    tri(v, a, j);
    tri(v, j + 1, b);
}

fn main() {
    let mode = std::env::args().nth(1).expect("main, fourni ou rien");
    let n = 5_000_000;
    let mut v = vec![0i64; n];
    let mut x = 42i64;
    for c in &mut v { x = (x * 1103515245 + 12345) % 2147483648; *c = x }
    let t = std::time::Instant::now();
    match mode.as_str() { "main" => tri(&mut v, 0, n), "fourni" => v.sort_unstable(), _ => {} }
    eprint!("{:.3}", t.elapsed().as_secs_f64() * 1e3);
    let h = v.iter().fold(0, |h, c| (h * 31 + c % 1000003) % 1000003);
    println!("{h}");
}
