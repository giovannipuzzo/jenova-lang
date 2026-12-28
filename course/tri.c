// Même quicksort que tri.last. Argument : main (écrit à la main), fourni (qsort) ou rien (pas de tri).
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static void echange(int64_t *x, int64_t *y) { int64_t t = *x; *x = *y; *y = t; }

static void tri(int64_t *v, int64_t a, int64_t b) {
    if (b - a < 2) return;
    echange(&v[a], &v[a + (b - a) / 2]);
    int64_t p = v[a], i = a + 1, j = b - 1;
    while (i <= j) {
        while (i <= j && v[i] < p) i++;
        while (i <= j && v[j] > p) j--;
        if (i <= j) { echange(&v[i], &v[j]); i++; j--; }
    }
    echange(&v[a], &v[j]);
    tri(v, a, j);
    tri(v, j + 1, b);
}

static int compare(const void *x, const void *y) { int64_t a = *(const int64_t *)x, b = *(const int64_t *)y; return (a > b) - (a < b); }
static double heure(void) { struct timespec t; timespec_get(&t, TIME_UTC); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }

int main(int argc, char **argv) {
    int64_t n = 5000000, x = 42, h = 0, *v = malloc(n * sizeof *v);
    if (!v || argc < 2) return 2;
    for (int64_t k = 0; k < n; k++) { x = (x * 1103515245 + 12345) % 2147483648; v[k] = x; }
    double t = heure();
    if (!strcmp(argv[1], "main")) tri(v, 0, n);
    if (!strcmp(argv[1], "fourni")) qsort(v, n, sizeof *v, compare);
    fprintf(stderr, "%.3f", heure() - t);
    for (int64_t k = 0; k < n; k++) h = (h * 31 + v[k] % 1000003) % 1000003;
    printf("%lld\n", (long long)h);
    free(v);
}
