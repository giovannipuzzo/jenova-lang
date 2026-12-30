# Dessine les graphiques du README à partir de resultats.csv (relevés de mesure.py et de autres/autres.py) et de formes.csv.
# LGP est en bleu, sa bibliothèque timsorted en orange, tous les autres en gris. Lancer : python graphiques.py
import csv, os
from html import escape

ici = os.path.dirname(os.path.abspath(__file__)); images = os.path.join(ici, '..', 'images'); os.makedirs(images, exist_ok=True)
MODES = {'clair': dict(fond='#ffffff', encre='#191919', gris='#666666', axe='#c2c2c2', lgp='#257de0', timsorted='#f47230', autre='#8c8c8c', autre2='#4d4d4d'),
         'sombre': dict(fond='#0d1117', encre='#efefef', gris='#9c9c9c', axe='#474747', lgp='#338ced', timsorted='#e76624', autre='#777d86', autre2='#c3c8cf')}
TITRES = {
    'quicksort': ('Le même quicksort, écrit à la main', '5 millions de nombres, en ms : plus court = plus rapide. Python, 5 054 ms, sortirait du cadre.'),
    'tri_fourni': ('Le tri fourni par chaque langage', '5 millions de nombres, en ms : plus court = plus rapide. Preuve des bibliothèques LGP non comprise : 0,2 s.'),
    'formes': ('Trier selon l\'ordre de départ', '5 millions de nombres, en ms : plus court = plus rapide.'),
    'programmes': ('Cinq autres programmes, LGP et Rust', 'Programme entier, en ms : plus court = plus rapide.')}
L, GAUCHE, DROITE, E, ECART = 760, 200, 90, 20, 2  # largeur, marges, épaisseur d'une barre, espace entre deux barres voisines

groupes = {}
for r in csv.DictReader(open(os.path.join(ici, 'resultats.csv'), encoding='utf-8')): groupes.setdefault(r['graphique'], {}).setdefault(r['ligne'], []).append((r['serie'], float(r['ms'])))
for r in csv.DictReader(open(os.path.join(ici, 'formes.csv'), encoding='utf-8')): groupes.setdefault('formes', {}).setdefault(r['forme'][0].upper() + r['forme'][1:], []).append((r['tri'], float(r['ms'])))
couleur = lambda serie: {'LGP': 'lgp', 'LGP notimesorted': 'lgp', 'LGP timsorted': 'timsorted', 'Rust sort': 'autre2'}.get(serie, 'autre')
nombre = lambda x: f'{x:,.1f}'.replace(',', '\u202f').replace('.', ',') + ' ms'
for nom, lignes in groupes.items():
    legende = any(len(b) > 1 for b in lignes.values()); haut = 100 if legende else 76
    echelle = (L - GAUCHE - DROITE) / max(ms for b in lignes.values() for _, ms in b)
    for mode, c in MODES.items():
        s, y = [], haut
        for ligne, barres in lignes.items():
            h = len(barres) * E + (len(barres) - 1) * ECART; gras = ' font-weight="600"' if not legende and barres[0][0].startswith('LGP') else ''
            s.append(f'<text x="{GAUCHE - 12}" y="{y + h / 2 + 5}" text-anchor="end" fill="{c["encre"]}"{gras}>{escape(ligne)}</text>')
            for i, (serie, ms) in enumerate(barres):
                b, w = y + i * (E + ECART), ms * echelle
                s.append(f'<path d="M{GAUCHE} {b}h{w - 4:.1f}a4 4 0 0 1 4 4v{E - 8}a4 4 0 0 1 -4 4h{4 - w:.1f}z" fill="{c[couleur(serie)]}"/>')
                s.append(f'<text x="{GAUCHE + w + 8:.1f}" y="{b + E / 2 + 5}" fill="{c["encre"]}"{gras}>{nombre(ms)}</text>')
            y += h + 14
        H = y + 6; titre, sous = TITRES[nom]
        s.append(f'<path d="M{GAUCHE} {haut - 8}V{y - 6}" stroke="{c["axe"]}"/>')
        if legende:
            x = 20
            for serie, _ in next(iter(lignes.values())):
                s.append(f'<rect x="{x}" y="70" width="12" height="12" rx="3" fill="{c[couleur(serie)]}"/><text x="{x + 18}" y="81" fill="{c["gris"]}">{serie}</text>'); x += 42 + 7 * len(serie)
        texte = ' ; '.join(f'{l} : ' + ', '.join((f'{k} ' if len(b) > 1 else '') + nombre(ms) for k, ms in b) for l, b in lignes.items())
        open(os.path.join(images, f'{nom}-{mode}.svg'), 'w', encoding='utf-8', newline='\n').write(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {L} {H}" width="{L}" height="{H}" role="img" font-family="system-ui, -apple-system, \'Segoe UI\', sans-serif" font-size="14">\n'
            f'<title>{escape(titre)}</title><desc>{escape(texte)}</desc>\n<rect width="{L}" height="{H}" rx="8" fill="{c["fond"]}"/>\n'
            f'<text x="20" y="32" font-size="18" font-weight="600" fill="{c["encre"]}">{escape(titre)}</text>\n<text x="20" y="54" font-size="13" fill="{c["gris"]}">{escape(sous)}</text>\n' + '\n'.join(s) + '\n</svg>\n')
