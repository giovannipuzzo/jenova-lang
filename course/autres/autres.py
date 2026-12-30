# Cinq petits programmes, Jénova contre Rust : mêmes calculs, mêmes résultats exigés. Temps du programme entier (médianes),
# démarrage compris, et pour Jénova preuves et production du code machine comprises. Lancer : python autres.py [tours]
import atexit, ctypes, os, shutil, statistics, subprocess, sys, tempfile, time

ici = os.path.dirname(os.path.abspath(__file__)); tours = int(sys.argv[1]) if len(sys.argv) > 1 else 11
d = tempfile.mkdtemp(prefix='autres_'); atexit.register(shutil.rmtree, d, True)
rust = os.path.join(d, 'autres.exe'); jenova = os.path.join(ici, '..', '..', 'jenova.exe')
subprocess.run(['rustc', '--edition', '2024', '-C', 'opt-level=3', os.path.join(ici, 'autres.rs'), '-o', rust], check=True)

k = ctypes.windll.kernel32; k.GetCurrentProcess.restype = ctypes.c_void_p  # un seul cœur rapide pour tous, en priorité haute
k.SetProcessAffinityMask(ctypes.c_void_p(k.GetCurrentProcess()), ctypes.c_size_t(1 << 4)); k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)
P = ['boucle', 'crible', 'fib', 'mat', 'pile']; T = {(p, v): [] for p in P for v in ('Jénova', 'Rust')}
for _ in range(tours):
    for p in P:
        sorties = set()
        for v, cmd in (('Jénova', [jenova, os.path.join(ici, p + '.jnv')]), ('Rust', [rust, p])):
            a = time.perf_counter(); r = subprocess.run(cmd, capture_output=True, text=True, errors='replace'); T[p, v].append((time.perf_counter() - a) * 1e3)
            assert r.returncode == 0, r.stderr
            sorties.add(r.stdout.strip())
        assert len(sorties) == 1, (p, sorties)
print(f'{"":8}{"Jénova":>10}{"Rust":>10}   ({tours} tours)')
for p in P:
    a, b = (statistics.median(T[p, v]) for v in ('Jénova', 'Rust'))
    print(f'{p:8}{a:7.1f} ms{b:7.1f} ms   x{a / b:.2f}')
