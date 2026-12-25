#!/usr/bin/env python3
"""Compares ways to put the letters on eight buttons: groups.py LISTS LANGUAGE [NOTES]. Needs numpy.

`right`: how often the first guess of the dictionary is the wanted word. `presses`: per letter without the dictionary,
with the letters of a button in the alphabet's order and with the common ones first.
"""
import random
import sys
from collections import Counter
from pathlib import Path

import numpy as np

import build

MOST_ON_A_BUTTON = 5


def main():
    language = sys.argv[2]
    alphabet = build.LETTERS[language].replace("'", "")
    own = build.notes(sys.argv[3])[language] if len(sys.argv) > 3 else Counter()
    weights = build.weigh(build.corpus(Path(sys.argv[1]) / f"{language}_full.txt", language), own)
    words = [w for w in sorted(weights, key=weights.get, reverse=True) if len(w) <= 15 and "'" not in w][:60_000]
    weight = np.array([weights[w] for w in words])
    matrix = np.full((len(words), 15), len(alphabet))
    for i, w in enumerate(words):
        matrix[i, :len(w)] = [alphabet.index(c) for c in w]
    power = 9 ** np.arange(15, dtype=np.int64)
    letters = Counter()
    for w, n in zip(words, weight):
        for c in w:
            letters[c] += n

    def right(groups, count):
        button = np.zeros(len(alphabet) + 1, dtype=np.int64)
        for i, g in enumerate(groups):
            for c in g:
                button[alphabet.index(c)] = i + 1
        codes = button[matrix[:count]] @ power
        # The words come by weight, so the first of each code is the guess.
        return weight[np.unique(codes, return_index=True)[1]].sum() / weight[:count].sum()

    def presses(groups, order):
        return sum(letters[c] * (i + 1) for g in groups for i, c in enumerate(sorted(g, key=order))) / letters.total()

    def show(name, groups):
        common = lambda c: -letters[c]
        print(f"{language} {name:22} right {right(groups, len(words)):.1%}  presses {presses(groups, alphabet.index):.2f} / "
              f"{presses(groups, common):.2f}  {' '.join(''.join(sorted(g, key=alphabet.index)) for g in groups)}", flush=True)

    def climb(start, moves):
        best, score = start, right(start, FEW)
        improved = True
        while improved:
            improved = False
            for candidate in moves(best):
                if (s := right(candidate, FEW)) > score + 1e-6:
                    best, score, improved = candidate, s, True
                    break
        return score, best

    def cut(groups):
        """Moves a letter over a border."""
        out = []
        for i in range(7):
            for a, b in ((groups[i][:-1], groups[i][-1] + groups[i + 1]), (groups[i] + groups[i + 1][0], groups[i + 1][1:])):
                if a and b and max(len(a), len(b)) <= MOST_ON_A_BUTTON + 1:
                    out.append(groups[:i] + [a, b] + groups[i + 2:])
        # Two borders at once, against getting stuck.
        return out + [g for c in out for g in cut_once(c)] if len(out) else out

    def cut_once(groups):
        i = random.randrange(7)
        a, b = groups[i], groups[i + 1]
        return [groups[:i] + [a[:-1], a[-1] + b] + groups[i + 2:]] if len(a) > 1 and len(b) <= MOST_ON_A_BUTTON else []

    def swap(groups):
        """Trades two letters, or moves one."""
        out = []
        for i in range(8):
            for k in range(8):
                for a in groups[i]:
                    if i != k and len(groups[k]) < MOST_ON_A_BUTTON and len(groups[i]) > 1:
                        g = list(groups)
                        g[i], g[k] = g[i].replace(a, ""), g[k] + a
                        out.append(g)
                    for b in groups[k] if i < k else "":
                        g = list(groups)
                        g[i], g[k] = g[i].replace(a, b), g[k].replace(b, a)
                        out.append(g)
        random.shuffle(out)
        return out

    FEW = 4000
    random.seed(1)
    now = ["".join(c for c in alphabet if build.KEYS[language][c] == i) for i in range(8)]
    show("in use", now)
    if language == "ru":
        show("four on each", [alphabet[i:i + 4] for i in range(0, 32, 4)])
    show("alphabet, new borders", max(climb(now, cut) for _ in range(6))[1])
    by_use = sorted(alphabet, key=lambda c: -letters[c])
    show("fewest presses", ["".join(by_use[i::8]) for i in range(8)])
    show("free", max(climb(now, swap) for _ in range(2))[1])


if __name__ == "__main__":
    main()
