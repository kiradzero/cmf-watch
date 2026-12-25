#!/usr/bin/env python3
"""Makes the watch's T9 dictionaries, ru.t9 and en.t9: build.py LISTS OUTPUT [NOTES]

LISTS has ru_full.txt and en_full.txt of github.com/hermitdave/FrequencyWords (2018, CC BY-SA 4.0), lines of `word count`.
NOTES is a directory of Markdown whose words get a say too; the result then holds them, so keep it private.

A file, little endian: `T9D1`, language u8 (0 Russian, 1 English), 3 zero bytes, u32 length of the file, u32 words, u32
blocks, a u32 per block with its first bit after this table, then the words, lowest bits first. Words are ordered by their keys and
then by how common they are. Each is 4 bits of letters shared with the word before (0 at the start of a block of 64), 4 bits
of letters that follow, 4 bits of commonness, 5 bits per letter.
"""
import math
import os
import re
import struct
import sys
from collections import Counter
from pathlib import Path

BLOCK, LIMIT, LONGEST = 64, 256 * 1024, 20
RU = "абвгдежзийклмнопрстуфхцчшщъыьэюя"
EN = "abcdefghijklmnopqrstuvwxyz'"
RU_KEYS = ["аб", "вгде", "жзийкл", "мн", "опрс", "ту", "фхцчшщ", "ъыьэюя"]
EN_KEYS = ["abc", "def", "ghi", "jkl", "mno", "pqrs", "tuv", "wxyz"]
KEYS = {"ru": {c: i for i, k in enumerate(RU_KEYS) for c in k}, "en": {c: i for i, k in enumerate(EN_KEYS) for c in k}}
LETTERS = {"ru": RU, "en": EN}
SHAPE = {"ru": re.compile(r"[а-я]+"), "en": re.compile(r"[a-z]+")}
SINGLE = {"ru": set("авиоксуя"), "en": set("ai")}
# The subtitles have these in two pieces.
CONTRACTIONS = """i'm i'll i've i'd it's it'll that's what's there's here's who's let's he's she's he'll she'll you're you'll
you've you'd we're we'll we've we'd they're they'll they've don't doesn't didn't isn't aren't wasn't weren't can't couldn't
won't wouldn't shouldn't haven't hasn't hadn't""".split()
# Talk of programming that films lack, each as common as word 4000.
JARGON = {"ru": """сборка сборки сборку сборке сборкой собери собрать коммит коммита коммиты коммитов закоммить ветка ветки ветку ветке
репозиторий репозитория пуш запушь мерж смержи ребейз патч патча патчи клод клода клоду клодом чат чата чате чату код кода коде кодом
баг бага баги багов тест теста тесты тестов тестах прошивка прошивки прошивку эмулятор эмулятора эмуляторе ноут ноута ноуте ноутбук
телефон часы часов часах скрипт скрипта скрипты конфиг конфига конфиге лог лога логи логов логах функция функции функцию файл файла
файлы файлов файле папка папки папке ошибка ошибки ошибку ошибок модуль модуля модули библиотека библиотеки зависимость зависимости
обнови обновить обновление установи установить удали удалить исправь исправить поправь проверь запусти перезапусти отмени
откати покажи продолжай коротко подробнее короче сервер сервера сервис сервиса ядро ядра драйвер драйвера шрифт клавиатура клавиатуру
кнопка кнопки кнопку экран экрана экране приложение приложения приложении словарь словаря словари шейдер шейдера шейдеры
компилятор компилятора отладка отладку рефакторинг токен токены модель модели агент агента агенты терминал терминале""".split(),
          "en": """commit commits rebase merge branch repo build builds compile compiler linker claude config kernel driver
shader firmware emulator debug debugger refactor regex json zig rust python kotlin gradle wayland vulkan niri lenore karta""".split()}
NOTES_SAY = 0.25
SKIP = {"zig-pkg", "node_modules", "Lenore-friend", "work", ".git"}


def corpus(path, language):
    counts = Counter()
    for line in path.read_text().splitlines():
        word, _, count = line.rpartition(" ")
        word = word.replace("ё", "е")
        if SHAPE[language].fullmatch(word):
            counts[word] += int(count)
    return counts


def notes(root):
    found, seen = {"ru": Counter(), "en": Counter()}, set()
    for directory, names, files in os.walk(root, followlinks=True):
        real = os.path.realpath(directory)
        names[:] = [] if real in seen else [n for n in names if n not in SKIP and not n.startswith(".")]
        if real in seen:
            continue
        seen.add(real)
        for name in files:
            if name.endswith(".md"):
                text = Path(directory, name).read_text(errors="replace").lower().replace("ё", "е")
                text = re.sub(r"```.*?```|`[^`\n]*`|https?://\S+|\[\[[^\]]*\]\]", " ", text, flags=re.S)
                for word in re.findall(r"[^\W\d_]+", text):
                    for language, shape in SHAPE.items():
                        if shape.fullmatch(word):
                            found[language][word] += 1
    return {language: Counter({w: n for w, n in c.items() if n >= 4 and len(w) > 2}) for language, c in found.items()}


def weigh(counts, own):
    total, own_total = sum(counts.values()), sum(own.values()) or 1
    weights = {w: n / total * (1 - NOTES_SAY) + own[w] / own_total * NOTES_SAY for w, n in counts.items()}
    for word in own.keys() - counts.keys():
        weights[word] = own[word] / own_total * NOTES_SAY
    return weights


def keys(word, language):
    return tuple(KEYS[language][c] for c in word if c != "'")


def encode(words, language):
    """`words` from the most common down."""
    rank = {w: i for i, w in enumerate(words)}
    ordered = sorted(words, key=lambda w: (keys(w, language), rank[w]))
    bits, used, table, before = 0, 0, [], ""
    pieces = []

    def put(value, width):
        nonlocal bits, used
        bits |= value << used
        used += width
        if used >= 4096:
            pieces.append((bits & (1 << 4096) - 1).to_bytes(512, "little"))
            bits >>= 4096
            used -= 4096

    for i, word in enumerate(ordered):
        if i % BLOCK == 0:
            table.append(len(pieces) * 4096 + used)
            before = ""
        shared = 0
        while shared < min(len(before), len(word), 15) and before[shared] == word[shared]:
            shared += 1
        rest = word[shared:]
        put(shared, 4)
        put(len(rest), 4)
        put(15 - min(int(math.log2(rank[word] + 1)), 15), 4)
        for letter in rest:
            put(LETTERS[language].index(letter), 5)
        before = word
    data = b"".join(pieces) + bits.to_bytes((used + 7) // 8, "little")
    head = 20 + 4 * len(table)
    return struct.pack("<4sB3xIII", b"T9D1", ("ru", "en").index(language), head + len(data), len(ordered), len(table)) \
        + struct.pack(f"<{len(table)}I", *table) + data


def main():
    lists, output = Path(sys.argv[1]), Path(sys.argv[2])
    own = notes(sys.argv[3]) if len(sys.argv) > 3 else {"ru": Counter(), "en": Counter()}
    for language, most in (("ru", 60_000), ("en", 30_000)):
        counts = corpus(lists / f"{language}_full.txt", language)
        weights = weigh(counts, own[language])
        if len(weights) > 4000:
            floor = sorted(weights.values(), reverse=True)[4000]
            weights |= {w: max(weights.get(w, 0), floor) for w in JARGON[language]}
        # Lengths over 15 would not fit the 4 bits of a word that shares nothing with the one before.
        words = [w for w in sorted(weights, key=weights.get, reverse=True)
                 if len(w) <= 15 and (len(w) > 1 or w in SINGLE[language])]
        if language == "en":
            words = [w for w in words if w not in ("ll", "ve", "re", "don", "didn", "doesn", "isn", "wasn", "couldn", "wouldn")]
            words[30:30] = CONTRACTIONS
        words = words[:most]
        while len(data := encode(words, language)) > LIMIT:
            words = words[:len(words) * 24 // 25]
        (output / f"{language}.t9").write_bytes(data)
        kept, total = set(words), sum(counts.values())
        first = {}
        for word in words:
            first.setdefault(keys(word, language), word)
        right = sum(counts[w] for w in kept if first[keys(w, language)] == w)
        mine = own[language]
        print(f"{language}: {len(words)} words, {len(data)} bytes; of the subtitles {sum(counts[w] for w in kept) / total:.1%} "
              f"known, {right / total:.1%} the first guess" +
              (f"; of the notes {sum(n for w, n in mine.items() if w in kept) / sum(mine.values()):.1%} known" if mine else ""))


if __name__ == "__main__":
    main()
