# Compile les versions (Kova seulement s'il est installé), vérifie que toutes trient pareil, puis chronomètre. Lancer : python mesure.py [tours]
# LGP n'a pas d'horloge : pour tous, temps du tri = programme entier avec tri - même programme sans tri (médianes).
# Pour les autres, l'horloge interne du programme sert de contrôle.
import atexit, ctypes, glob, os, shutil, statistics, subprocess, sys, tempfile, time

ici = os.path.dirname(os.path.abspath(__file__)); tours = int(sys.argv[1]) if len(sys.argv) > 1 else 11
lgp = os.path.join(ici, '..', 'lgp.exe'); BON = '912038'  # empreinte des 5 millions de nombres une fois triés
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
appel = '  tri(&mut v, &0, &n)\n'; t = open(src('tri.last'), encoding='utf-8').read(); assert t.count(appel) == 1
open(d + r'\sans.last', 'w', encoding='utf-8', newline='\n').write(t.replace(appel, ''))

kova = shutil.which('kova') or next(iter(sorted(glob.glob(os.path.expandvars(r'%LOCALAPPDATA%\Programs\kova\versions\*\kova.exe')), key=os.path.getmtime, reverse=True)), None)
K = []
for nom, reglage in [('Kova', ''), ('Kova sans contrôles', '\n[release]\nchecks = false\n')] if kova else []:  # par défaut, Kova contrôle indices et débordements pendant l'exécution
    p = os.path.join(d, 'kova' + str(len(K))); os.makedirs(p + r'\src'); shutil.copy(src('tri.kova'), p + r'\src\main.kova')
    open(p + r'\kova.toml', 'w', encoding='utf-8', newline='\n').write('name = "tri"\nversion = "0.1.0"\n' + reglage)
    subprocess.run([kova, 'build', '--release'], cwd=p, check=True, capture_output=True); K.append((nom, [p + r'\kova-out\release\tri.exe']))

C = {}
for nom, base in K + [('C', [d + r'\tri_c.exe']), ('C++', [d + r'\tri_cpp.exe']), ('Rust', [d + r'\tri_rs.exe']), ('Python', [sys.executable, src('tri.py')])]:
    for m in ('rien', 'main', 'fourni'): C[nom, m] = base + [m]
C['LGP', 'rien'] = [lgp, d + r'\sans.last']; C['LGP', 'main'] = [lgp, src('tri.last')]

k = ctypes.windll.kernel32; k.GetCurrentProcess.restype = ctypes.c_void_p  # un seul cœur rapide pour tous, en priorité haute
k.SetProcessAffinityMask(ctypes.c_void_p(k.GetCurrentProcess()), ctypes.c_size_t(1 << 4)); k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)
T = {c: [] for c in C}; interne = {c: [] for c in C}
for tour in range(tours):
    for c, cmd in C.items():
        if c[0] == 'Python' and tour >= 3: continue  # très long, et l'écart est sans commune mesure
        a = time.perf_counter(); p = subprocess.run(cmd, capture_output=True, text=True, errors='replace'); T[c].append((time.perf_counter() - a) * 1e3)
        assert p.returncode == 0, p.stderr
        assert (p.stdout.strip() == BON) == (c[1] != 'rien'), (c, p.stdout)
        if c[0] != 'LGP': interne[c].append(float(p.stderr))
M = {c: statistics.median(v) for c, v in T.items()}
print(f'5 millions de nombres de 64 bits au hasard, {tours} tours (Python : {min(tours, 3)}), résultats tous identiques\n')
for m, titre in (('main', 'MÊME QUICKSORT ÉCRIT À LA MAIN'), ('fourni', 'TRI FOURNI PAR LE LANGAGE')):
    print(titre); L = sorted((M[c] - M[c[0], 'rien'], c) for c in C if c[1] == m); mieux = L[0][0]
    for t, c in L:
        s = statistics.median(interne[c]) if interne[c] else None
        print(f'  {c[0]:20}{t:9.1f} ms   x{t / mieux:6.2f}   horloge interne {f"{s:9.1f} ms" if s else "       —"}   (le plus rapide {min(T[c]) - min(T[c[0], "rien"]):.1f} ms, écart entre tours {statistics.pstdev(T[c]):.1f})')
print('\nHors tri (démarrage, remplissage, contrôle) :', ', '.join(f'{c[0]} {M[c]:.0f} ms' for c in C if c[1] == 'rien'))
