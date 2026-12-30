# Dessine les deux graphiques du README à partir de resultats.csv (relevés de mesure.py). LGP est en bleu, les autres en gris.
# Lancer : python graphiques.py
import csv, os
from html import escape

ici = os.path.dirname(os.path.abspath(__file__)); images = os.path.join(ici, '..', 'images'); os.makedirs(images, exist_ok=True)
MODES = {'clair': dict(fond='#ffffff', encre='#191919', gris='#666666', axe='#c2c2c2', lgp='#257de0', autre='#8c8c8c'),
         'sombre': dict(fond='#0d1117', encre='#efefef', gris='#9c9c9c', axe='#474747', lgp='#338ced', autre='#777d86')}
TITRES = {  # titre, ce que l'on compare, note du bas
    'quicksort': ('Même quicksort, écrit à la main', 'Le même algorithme partout : seul le langage change.', '5 millions de nombres au hasard, en millisecondes. Plus la barre est courte, plus c\'est rapide.'),
    'tri_fourni': ('Tri fourni', 'Le tri déjà prêt de chaque langage : l\'algorithme change aussi.', '5 millions de nombres au hasard, en millisecondes. Preuve des tris de LGP non comptée : 0,2 s.')}
HORS_CADRE = {('quicksort', 'Python')}  # sa barre, 20 fois plus longue, écraserait toutes les autres : son temps est écrit, sans barre
L, GAUCHE, DROITE, HAUT, E, PAS = 760, 200, 90, 80, 20, 34  # largeur, marges, début des barres, épaisseur d'une barre, d'une ligne à l'autre

groupes = {}
for r in csv.DictReader(open(os.path.join(ici, 'resultats.csv'), encoding='utf-8')):
    if r['graphique'] in TITRES: groupes.setdefault(r['graphique'], []).append((r['ligne'], r['serie'], float(r['ms'])))
nombre = lambda x: f'{x:,.1f}'.replace(',', '\u202f').replace('.', ',') + ' ms'
for nom, lignes in groupes.items():
    lignes.sort(key=lambda b: b[2]); titre, sujet, note = TITRES[nom]
    dehors = lambda ligne: (nom, ligne) in HORS_CADRE
    echelle = (L - GAUCHE - DROITE) / max(ms for ligne, _, ms in lignes if not dehors(ligne)); bas = HAUT + PAS * len(lignes) - (PAS - E)
    for mode, c in MODES.items():
        s = [f'<path d="M{GAUCHE} {HAUT - 8}V{bas + 8}" stroke="{c["axe"]}"/>']
        for i, (ligne, serie, ms) in enumerate(lignes):
            y, w, lgp = HAUT + i * PAS, ms * echelle, serie.startswith('LGP'); gras = ' font-weight="600"' if lgp else ''
            s.append(f'<text x="{GAUCHE - 12}" y="{y + 15}" text-anchor="end" fill="{c["encre"]}"{gras}>{escape(ligne)}</text>')
            if dehors(ligne): s.append(f'<text x="{GAUCHE + 8}" y="{y + 15}" fill="{c["encre"]}">{nombre(ms)}<tspan fill="{c["gris"]}"> : barre trop longue pour ce graphique</tspan></text>'); continue
            s.append(f'<path d="M{GAUCHE} {y}h{w - 4:.1f}a4 4 0 0 1 4 4v{E - 8}a4 4 0 0 1 -4 4h{4 - w:.1f}z" fill="{c["lgp" if lgp else "autre"]}"/>')
            s.append(f'<text x="{GAUCHE + w + 8:.1f}" y="{y + 15}" fill="{c["encre"]}"{gras}>{nombre(ms)}</text>')
        H = bas + 48; texte = ' ; '.join(f'{ligne} : {nombre(ms)}' for ligne, _, ms in lignes)
        open(os.path.join(images, f'{nom}-{mode}.svg'), 'w', encoding='utf-8', newline='\n').write(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {L} {H}" width="{L}" height="{H}" role="img" font-family="system-ui, -apple-system, \'Segoe UI\', sans-serif" font-size="14">\n'
            f'<title>{escape(titre)}</title><desc>{escape(texte)}</desc>\n<rect width="{L}" height="{H}" rx="8" fill="{c["fond"]}"/>\n'
            f'<text x="20" y="32" font-size="18" font-weight="600" fill="{c["encre"]}">{escape(titre)}</text>\n<text x="20" y="54" fill="{c["gris"]}">{escape(sujet)}</text>\n'
            + '\n'.join(s) + f'\n<text x="20" y="{H - 14}" font-size="12" fill="{c["gris"]}">{escape(note)}</text>\n</svg>\n')
