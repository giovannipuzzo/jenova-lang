# Dessine les graphiques du README à partir de resultats.csv (relevés de mesure.py et de autres/autres.py) et de formes.csv.
# Jénova est en bleu, les autres en gris ; quand ses deux tris sont côte à côte, timsorted est en orange. Lancer : python graphiques.py
import csv, os
from html import escape

ici = os.path.dirname(os.path.abspath(__file__)); images = os.path.join(ici, '..', 'images'); os.makedirs(images, exist_ok=True)
MODES = {'clair': dict(fond='#ffffff', encre='#191919', gris='#666666', axe='#c2c2c2', jenova='#257de0', jenova2='#f47230', autre='#8c8c8c', autre2='#4d4d4d'),
         'sombre': dict(fond='#0d1117', encre='#efefef', gris='#9c9c9c', axe='#474747', jenova='#338ced', jenova2='#e76624', autre='#777d86', autre2='#c3c8cf')}
TITRES = {  # titre, ce que l'on compare, note du bas
    'quicksort': ('Même quicksort, écrit à la main', 'Le même algorithme partout : seul le langage change.', '5 millions de nombres au hasard, en millisecondes. Plus la barre est courte, plus c\'est rapide.'),
    'tri_fourni': ('Tri fourni', 'Le tri déjà prêt de chaque langage : l\'algorithme change aussi.', '5 millions de nombres au hasard, en millisecondes. Preuve des tris de Jénova non comptée : 0,2 s sur tous les cœurs.'),
    'formes': ('Les deux tris de Jénova', 'Leur temps selon l\'ordre de départ de la liste. Les tris de Rust servent de repère.', '5 millions de nombres, en millisecondes. Preuve des tris de Jénova non comptée : 0,2 s sur tous les cœurs.'),
    'programmes': ('Cinq autres programmes', 'Le même programme écrit en Jénova et en Rust.', 'Programme entier, en millisecondes, preuves de Jénova comprises. Plus la barre est courte, plus c\'est rapide.')}
HORS_CADRE = {('quicksort', 'Python')}  # sa barre, 20 fois plus longue, écraserait toutes les autres : son temps est écrit, sans barre
L, GAUCHE, DROITE, E = 760, 225, 90, 20  # largeur, marges, épaisseur d'une barre

groupes = {nom: {} for nom in TITRES}  # graphique -> ligne -> [(série, ms)]
for r in csv.DictReader(open(os.path.join(ici, 'resultats.csv'), encoding='utf-8')): groupes[r['graphique']].setdefault(r['ligne'], []).append((r['serie'], float(r['ms'])))
for r in csv.DictReader(open(os.path.join(ici, 'formes.csv'), encoding='utf-8')): groupes['formes'].setdefault(r['forme'][0].upper() + r['forme'][1:], []).append((r['tri'], float(r['ms'])))
nombre = lambda x: f'{x:,.1f}'.replace(',', '\u202f').replace('.', ',') + ' ms'
for nom, lignes in groupes.items():
    legende = [s for s, _ in next(iter(lignes.values()))] if any(len(b) > 1 for b in lignes.values()) else []
    if not legende: lignes = dict(sorted(lignes.items(), key=lambda l: l[1][0][1]))  # du plus rapide au plus lent
    couleur = lambda s: ('jenova2' if s == 'Jénova timsorted' and legende else 'jenova') if s.startswith('Jénova') else 'autre2' if s == 'Rust sort' else 'autre'
    dehors = lambda ligne: (nom, ligne) in HORS_CADRE
    echelle = (L - GAUCHE - DROITE) / max(ms for ligne, b in lignes.items() if not dehors(ligne) for _, ms in b); titre, sujet, note = TITRES[nom]
    for mode, c in MODES.items():
        s, y, haut = [], 108 if legende else 80, 108 if legende else 80; x = 20
        for serie in legende: s.append(f'<rect x="{x}" y="72" width="12" height="12" rx="3" fill="{c[couleur(serie)]}"/><text x="{x + 18}" y="83" fill="{c["encre"]}">{escape(serie)}</text>'); x += 46 + 7 * len(serie)
        for ligne, barres in lignes.items():
            h = len(barres) * (E + 2) - 2; gras = ' font-weight="600"' if not legende and barres[0][0].startswith('Jénova') else ''
            s.append(f'<text x="{GAUCHE - 12}" y="{y + h / 2 + 5:g}" text-anchor="end" fill="{c["encre"]}"{gras}>{escape(ligne)}</text>')
            for i, (serie, ms) in enumerate(barres):
                b, w = y + i * (E + 2), ms * echelle
                if dehors(ligne): s.append(f'<text x="{GAUCHE + 8}" y="{b + 15}" fill="{c["encre"]}">{nombre(ms)}<tspan fill="{c["gris"]}"> : barre trop longue pour ce graphique</tspan></text>'); continue
                r = min(4, w)  # coins arrondis, sauf pour une barre plus fine que l'arrondi
                s.append(f'<path d="M{GAUCHE} {b}h{w - r:.1f}a{r:.3g} {r:.3g} 0 0 1 {r:.3g} {r:.3g}v{E - 2 * r:.3g}a{r:.3g} {r:.3g} 0 0 1 -{r:.3g} {r:.3g}h{r - w:.1f}z" fill="{c[couleur(serie)]}"/>')
                s.append(f'<text x="{GAUCHE + w + 8:.1f}" y="{b + 15}" fill="{c["encre"]}"{gras}>{nombre(ms)}</text>')
            y += h + 14
        bas = y - 14; H = bas + 48; s.insert(0, f'<path d="M{GAUCHE} {haut - 8}V{bas + 8}" stroke="{c["axe"]}"/>')
        texte = ' ; '.join(f'{l} : ' + ', '.join((f'{k} ' if legende else '') + nombre(ms) for k, ms in b) for l, b in lignes.items())
        open(os.path.join(images, f'{nom}-{mode}.svg'), 'w', encoding='utf-8', newline='\n').write(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {L} {H}" width="{L}" height="{H}" role="img" font-family="system-ui, -apple-system, \'Segoe UI\', sans-serif" font-size="14">\n'
            f'<title>{escape(titre)}</title><desc>{escape(texte)}</desc>\n<rect width="{L}" height="{H}" rx="8" fill="{c["fond"]}"/>\n'
            f'<text x="20" y="32" font-size="18" font-weight="600" fill="{c["encre"]}">{escape(titre)}</text>\n<text x="20" y="54" fill="{c["gris"]}">{escape(sujet)}</text>\n'
            + '\n'.join(s) + f'\n<text x="20" y="{H - 14}" font-size="12" fill="{c["gris"]}">{escape(note)}</text>\n</svg>\n')
