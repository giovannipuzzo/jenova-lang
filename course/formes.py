# Les deux tris de Jénova (biblio/sorting.jnv) et les deux tris de Rust, sur 5 millions de nombres rangés de cinq façons. Lancer : python formes.py [tours]
# Chaque programme chronomètre sa propre exécution : ni démarrage, ni preuves, ni compilation. On retire celle du même programme
# sans tri (médianes), et tous doivent afficher la même empreinte de la liste triée. Résultats dans formes.csv.
import atexit, csv, ctypes, os, re, shutil, statistics, subprocess, sys, tempfile

ici = os.path.dirname(os.path.abspath(__file__)); tours = int(sys.argv[1]) if len(sys.argv) > 1 else 9
jenova = os.path.join(ici, '..', 'jenova.exe'); d = tempfile.mkdtemp(prefix='formes_'); atexit.register(shutil.rmtree, d, True)
FORMES = {  # ce que reçoit la case k : en Jénova, puis en Rust ; x est au hasard
    'au hasard': ('v[k] = x', 'x'),
    'presque triée': ('if x % 1000 == 0 { v[k] = x % n } else { v[k] = k }', 'if x % 1000 == 0 { x % n } else { k }'),  # un nombre sur mille n'est pas à sa place
    '10 listes triées bout à bout': ('v[k] = k % 500000', 'k % 500000'),
    'déjà triée': ('v[k] = k', 'k'),
    "triée à l'envers": ('v[k] = n - k', 'n - k'),
}
RUST = '''fn main() {
    let t = std::time::Instant::now();
    let (n, mut x) = (5_000_000usize, 42i64);
    let mut v = vec![0i64; n];
    let m = n as i64;
    for (k, c) in v.iter_mut().enumerate() { x = (x * 1103515245 + 12345) % 2147483648; let (k, n) = (k as i64, m); let _ = (k, n); *c = FORME }
    match std::env::args().nth(1).as_deref() { Some("sort") => v.sort(), Some(_) => v.sort_unstable(), _ => {} }
    println!("{}", v.iter().fold(0, |h, a| (h * 31 + a % 1000003) % 1000003));
    drop(v);
    eprintln!("exécution {:?}", t.elapsed());
}'''
lit = lambda f: open(os.path.join(ici, f), encoding='utf-8').read()
def ecrit(nom, texte):
    p = os.path.join(d, nom); open(p, 'w', encoding='utf-8', newline='\n').write(texte); return p
def change(t, a, b): assert t.count(a) == 1, a; return t.replace(a, b)

C, rustc = {}, []
for i, (forme, (l, r)) in enumerate(FORMES.items()):
    saut, fusion, tri = (change(lit(f), '    v[k] = x\n', f'    {l}\n') for f in ('notimesorted.jnv', 'fusion.jnv', 'tri.jnv'))
    C[forme, 'sans Jénova'] = [jenova, ecrit(f'sans{i}.jnv', change(tri, '  tri(&mut v, &0, &n)\n', ''))]
    C[forme, 'Jénova notimesorted'] = [jenova, ecrit(f'saut{i}.jnv', saut)]; C[forme, 'Jénova timsorted'] = [jenova, ecrit(f'fusion{i}.jnv', fusion)]
    rustc.append(subprocess.Popen(['rustc', '--edition', '2024', '-C', 'opt-level=3', ecrit(f'r{i}.rs', RUST.replace('FORME', r)), '-o', os.path.join(d, f'r{i}.exe')]))
    C[forme, 'sans Rust'] = [os.path.join(d, f'r{i}.exe')]
    for t in ('sort_unstable', 'sort'): C[forme, 'Rust ' + t] = [os.path.join(d, f'r{i}.exe'), t]
assert all([p.wait() == 0 for p in rustc])

k = ctypes.windll.kernel32; k.GetCurrentProcess.restype = ctypes.c_void_p  # un seul cœur rapide pour tous, en priorité haute
k.SetProcessAffinityMask(ctypes.c_void_p(k.GetCurrentProcess()), ctypes.c_size_t(1 << 4)); k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)
T, vus = {c: [] for c in C}, {}
for _ in range(tours):
    for c, cmd in C.items():
        p = subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8'); assert p.returncode == 0, p.stderr
        m = re.search(r'exécution ([\d.]+)(ms|µs|s)\b', p.stderr); T[c].append(float(m[1]) * {'s': 1e3, 'ms': 1, 'µs': 1e-3}[m[2]])
        assert vus.setdefault((c[0], c[1].startswith('sans')), p.stdout) == p.stdout, (c, p.stdout)
M = {c: statistics.median(v) for c, v in T.items()}
TRIS = {'Jénova notimesorted': 'sans Jénova', 'Jénova timsorted': 'sans Jénova', 'Rust sort_unstable': 'sans Rust', 'Rust sort': 'sans Rust'}
print(f'5 millions de nombres, médianes de {tours} tours, en ms ; résultats tous identiques\n\n{"":30}' + ''.join(f'{t:>20}' for t in TRIS))
with open(os.path.join(ici, 'formes.csv'), 'w', encoding='utf-8', newline='\n') as f:
    w = csv.writer(f, lineterminator='\n'); w.writerow(['forme', 'tri', 'ms'])
    for forme in FORMES:
        L = [(t, M[forme, t] - M[forme, s]) for t, s in TRIS.items()]
        print(f'{forme:30}' + ''.join(f'{x:20.1f}' for _, x in L)); w.writerows([forme, t, f'{x:.1f}'] for t, x in L)
