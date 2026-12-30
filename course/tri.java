// Même quicksort que tri.last, en Java. Argument : main (écrit à la main), fourni (Arrays.sort) ou rien (pas de tri).
import java.util.Arrays;

class Tri {
    static void echange(long[] v, int i, int j) { long t = v[i]; v[i] = v[j]; v[j] = t; }

    static void tri(long[] v, int a, int b) {
        if (b - a < 2) return;
        echange(v, a, a + (b - a) / 2);
        long p = v[a];
        int i = a + 1, j = b - 1;
        while (i <= j) {
            while (i <= j && v[i] < p) i++;
            while (i <= j && v[j] > p) j--;
            if (i <= j) { echange(v, i, j); i++; j--; }
        }
        echange(v, a, j);
        tri(v, a, j);
        tri(v, j + 1, b);
    }

    public static void main(String[] args) {
        int n = 5_000_000;
        long[] v = new long[n];
        long x = 42;
        for (int k = 0; k < n; k++) { x = (x * 1103515245 + 12345) % 2147483648L; v[k] = x; }
        long t = System.nanoTime();
        if (args[0].equals("main")) tri(v, 0, n);
        if (args[0].equals("fourni")) Arrays.sort(v);
        System.err.print((System.nanoTime() - t) / 1e6);
        long h = 0;
        for (long c : v) h = (h * 31 + c % 1000003) % 1000003;
        System.out.println(h);
    }
}
