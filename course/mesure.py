# Compile les versions (Kova et Java seulement s'ils sont installés), vérifie que toutes trient pareil, puis chronomètre. Lancer : python mesure.py [tours]
# Jénova n'a pas d'horloge : pour tous, temps du tri = programme entier avec tri - même programme sans tri (médianes).
# L'horloge interne du programme sert de contrôle ; pour Jénova, c'est le temps d'exécution qu'il affiche, avec tri - sans tri.
# Jénova fournit deux tris : biblio/notimesorted.jnv et biblio/timsorted.jnv. « Sans tri » charge et prouve aussi la bibliothèque :
# le temps de preuve est affiché à part. Comme il varie de 20 ms d'un lancement à l'autre, le temps de ces deux tris est celui
# de l'horloge interne, plus stable.
# Tous tournent sur un seul cœur, sauf Java : il compile pendant qu'il trie, à côté du tri. Sur un seul cœur, il serait ralenti.
import atexit, ctypes, glob, os, re, shutil, statistics, subprocess, sys, tempfile, time

ici = os.path.dirname(os.path.abspath(__file__)); tours = int(sys.argv[1]) if len(sys.argv) > 1 else 11
jenova = os.path.join(ici, '..', 'jenova.exe'); BON = '912038'  # empreinte des 5 millions de nombres une fois triés
d = tempfile.mkdtemp(prefix='course_'); atexit.register(shutil.rmtree, d, True)
src = lambda f: os.path.join(ici, f)

vc = sorted(glob.glob(r'C:\Program Files*\Microsoft Visual Studio\*\*\VC\Auxiliary\Build\vcvars64.bat'))
vc = max(vc, key=lambda p: int(p.split('Microsoft Visual Studio\\')[1].split('\\')[0]) % 2000)  # 18 est plus récent que 2022 (17)
def cl(f, *o): return f'cl /nologo /O2 {" ".join(o)} "{src(f)}" /Fe"{d}\\{f.replace(".", "_")}.exe" /Fo"{d}\\\\"'
bat = os.path.join(d, 'c.bat')
open(bat, 'w', encoding='mbcs').write(f'@call "{vc}" >nul\n@{cl("tri.c", "/std:c17")}\n@{cl("tri.cpp", "/std:c++20", "/EHsc")}\n')
r = subprocess.run(['cmd', '/c', bat], capture_output=True, text=True, errors='replace')
subprocess.run(['rustc', '--edition', '2024', '-C', 'opt-level=3', src('tri.rs'), '-o', d + r'\tri_rs.exe'], check=True)
assert os.path.exists(d + r'\tri_c.exe') and os.path.exists(d + r'\tri_cpp.exe'), r.stdout + r.stderr
for f, appel in (('tri.jnv', '  tri(&mut v, &0, &n)\n'), ('fusion.jnv', '  trie(&mut v)\n'), ('notimesorted.jnv', '  trie_sans_saut(&mut v)\n')):
    t = open(src(f), encoding='utf-8').read(); assert t.count(appel) == 1
    open(os.path.join(d, 'sans_' + f), 'w', encoding='utf-8', newline='\n').write(t.replace(appel, ''))

kova = shutil.which('kova') or next(iter(sorted(glob.glob(os.path.expandvars(r'%LOCALAPPDATA%\Programs\kova\versions\*\kova.exe')), key=os.path.getmtime, reverse=True)), None)
K = []
for nom, reglage in [('Kova', ''), ('Kova sans contrôles', '\n[release]\nchecks = false\n')] if kova else []:  # par défaut, Kova contrôle indices et débordements pendant l'exécution
    p = os.path.join(d, 'kova' + str(len(K))); os.makedirs(p + r'\src'); shutil.copy(src('tri.kova'), p + r'\src\main.kova')
    open(p + r'\kova.toml', 'w', encoding='utf-8', newline='\n').write('name = "tri"\nversion = "0.1.0"\n' + reglage)
    subprocess.run([kova, 'build', '--release'], cwd=p, check=True, capture_output=True); K.append((nom, [p + r'\kova-out\release\tri.exe']))

version = lambda p: [int(x) for x in re.findall(r'\d+', (lambda r: r.stdout + r.stderr)(subprocess.run([p, '-version'], capture_output=True, text=True)))]
javac = {p for g in (r'C:\Program Files\*\jdk*\bin\javac.exe', r'C:\Program Files\*\*\jdk*\bin\javac.exe') for p in glob.glob(g)} | {p for p in [shutil.which('javac')] if p}
if javac:  # le plus récent
    p = max(javac, key=version); subprocess.run([p, '-encoding', 'UTF-8', '-d', d, src('tri.java')], check=True)
    K.append(('Java', [os.path.join(os.path.dirname(p), 'java.exe'), '-cp', d, 'Tri'])); print('Java', '.'.join(map(str, version(p))))

C = {}
for nom, base in K + [('C', [d + r'\tri_c.exe']), ('C++', [d + r'\tri_cpp.exe']), ('Rust', [d + r'\tri_rs.exe']), ('Python', [sys.executable, src('tri.py')])]:
    for m in ('rien', 'main', 'fourni'): C[nom, m] = base + [m]
C['Jénova', 'rien'] = [jenova, d + r'\sans_tri.jnv']; C['Jénova', 'main'] = [jenova, src('tri.jnv')]
for nom, f in (('Jénova notimesorted', 'notimesorted.jnv'), ('Jénova timsorted', 'fusion.jnv')): C[nom, 'rien'] = [jenova, os.path.join(d, 'sans_' + f)]; C[nom, 'fourni'] = [jenova, src(f)]
sans = lambda c: (c[0], 'rien')  # le même programme, sans l'appel au tri

k = ctypes.windll.kernel32; k.GetCurrentProcess.restype = ctypes.c_void_p  # un seul cœur rapide, en priorité haute
def coeurs(masque): assert k.SetProcessAffinityMask(ctypes.c_void_p(k.GetCurrentProcess()), ctypes.c_size_t(masque))
k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)
T = {c: [] for c in C}; interne = {c: [] for c in C}
for tour in range(tours):
    for c, cmd in C.items():
        if c[0] == 'Python' and tour >= 3: continue  # très long, et l'écart est sans commune mesure
        coeurs((1 << min(16, os.cpu_count())) - 1 if c[0] == 'Java' else 1 << 4)
        a = time.perf_counter(); p = subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8', errors='replace'); T[c].append((time.perf_counter() - a) * 1e3)
        assert p.returncode == 0, p.stderr
        assert (p.stdout.strip() == BON) == (c[1] != 'rien'), (c, p.stdout)
        if not c[0].startswith('Jénova'): interne[c].append(float(p.stderr)); continue
        m = re.search(r'exécution ([\d.]+)(ms|µs|s)\b', p.stderr); interne[c].append(float(m[1]) * {'s': 1e3, 'ms': 1, 'µs': 1e-3}[m[2]])
M = {c: statistics.median(v) for c, v in T.items()}
horloge = lambda c: statistics.median(interne[c]) - (statistics.median(interne[sans(c)]) if c[0].startswith('Jénova') else 0)
temps = lambda c: horloge(c) if c[0].startswith('Jénova ') else M[c] - M[sans(c)]
print(f'5 millions de nombres de 64 bits au hasard, {tours} tours (Python : {min(tours, 3)}), résultats tous identiques\n')
for m, titre in (('main', 'MÊME QUICKSORT ÉCRIT À LA MAIN'), ('fourni', 'TRI FOURNI PAR LE LANGAGE')):
    print(titre); L = sorted((temps(c), c) for c in C if c[1] == m); mieux = L[0][0]
    for t, c in L:
        print(f'  {c[0]:20}{t:9.1f} ms   x{t / mieux:6.2f}   horloge interne {horloge(c):9.1f} ms   (le plus rapide {min(T[c]) - min(T[sans(c)]):.1f} ms, écart entre tours {statistics.pstdev(T[c]):.1f})')
print('\nHors tri (démarrage, remplissage, contrôle) :', ', '.join(f'{c[0]} {M[c]:.0f} ms' for c in C if c[1] == 'rien'))
print('Preuve de la bibliothèque, à chaque lancement et sur un seul cœur, non comptée ci-dessus :', ', '.join(f"{n} {M[n, 'rien'] - M['Jénova', 'rien']:.0f} ms" for n in ('Jénova notimesorted', 'Jénova timsorted')))
