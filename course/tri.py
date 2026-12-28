# Même quicksort que tri.last. Argument : main (écrit à la main), fourni (list.sort) ou rien (pas de tri).
import sys, time

def tri(v, a, b):
    if b - a < 2: return
    m = a + (b - a) // 2
    v[a], v[m] = v[m], v[a]
    p = v[a]; i = a + 1; j = b - 1
    while i <= j:
        while i <= j and v[i] < p: i += 1
        while i <= j and v[j] > p: j -= 1
        if i <= j:
            v[i], v[j] = v[j], v[i]
            i += 1; j -= 1
    v[a], v[j] = v[j], v[a]
    tri(v, a, j)
    tri(v, j + 1, b)

def principal():
    n = 5000000; v = [0] * n; x = 42
    for k in range(n):
        x = (x * 1103515245 + 12345) % 2147483648
        v[k] = x
    t = time.perf_counter()
    if sys.argv[1] == 'main': tri(v, 0, n)
    if sys.argv[1] == 'fourni': v.sort()
    print('%.3f' % ((time.perf_counter() - t) * 1e3), end='', file=sys.stderr)
    h = 0
    for c in v: h = (h * 31 + c % 1000003) % 1000003
    print(h)

principal()
