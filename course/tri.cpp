// Même quicksort que tri.last. Argument : main (écrit à la main), fourni (std::sort) ou rien (pas de tri).
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <iostream>
#include <string>
#include <utility>
#include <vector>

static void tri(std::vector<int64_t> &v, int64_t a, int64_t b) {
    if (b - a < 2) return;
    std::swap(v[a], v[a + (b - a) / 2]);
    int64_t p = v[a], i = a + 1, j = b - 1;
    while (i <= j) {
        while (i <= j && v[i] < p) i++;
        while (i <= j && v[j] > p) j--;
        if (i <= j) { std::swap(v[i], v[j]); i++; j--; }
    }
    std::swap(v[a], v[j]);
    tri(v, a, j);
    tri(v, j + 1, b);
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    const std::string mode = argv[1];
    const int64_t n = 5000000;
    std::vector<int64_t> v(n);
    int64_t x = 42, h = 0;
    for (auto &c : v) { x = (x * 1103515245 + 12345) % 2147483648; c = x; }
    const auto t = std::chrono::steady_clock::now();
    if (mode == "main") tri(v, 0, n);
    if (mode == "fourni") std::sort(v.begin(), v.end());
    std::cerr << std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t).count();
    for (auto c : v) h = (h * 31 + c % 1000003) % 1000003;
    std::cout << h << "\n";
}
