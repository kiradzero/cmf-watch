"""The cryptography of Bluetooth LE pairing: AES-128, CMAC, P-256 and the Secure Connections functions f4, f5, f6, g2.

For the emulator only: slow and not constant time. Numbers are big-endian, as in the specification's examples; HCI and
SMP send the same values in reverse.
"""
import secrets

P = 2**256 - 2**224 + 2**192 + 2**96 - 1
N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
G = (0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
     0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5)


def _double(a):
    return a << 1 ^ (0x11B if a & 0x80 else 0)


def _sbox():
    box, p, q = [0x63] * 256, 1, 1
    while True:  # p runs through the field, q is its inverse
        p ^= _double(p)
        for shift in 1, 2, 4:
            q ^= q << shift & 0xFF
        q ^= 0x09 if q & 0x80 else 0
        box[p] = 0x63 ^ q ^ _spread(q)
        if p == 1:
            return bytes(box)


def _spread(q):
    result = 0
    for turn in 1, 2, 3, 4:
        result ^= (q << turn | q >> 8 - turn) & 0xFF
    return result


SBOX = _sbox()


def _xor(a, b):
    return bytes(x ^ y for x, y in zip(a, b, strict=True))


def aes(key, block):
    words, constant = [key[i:i + 4] for i in range(0, 16, 4)], 1
    for i in range(4, 44):
        word = words[-1]
        if i % 4 == 0:
            word = bytes(SBOX[b] for b in word[1:] + word[:1])
            word = bytes([word[0] ^ constant]) + word[1:]
            constant = _double(constant)
        words.append(_xor(words[i - 4], word))
    keys = [b"".join(words[i:i + 4]) for i in range(0, 44, 4)]
    state = _xor(block, keys[0])
    for number in range(1, 11):
        state = bytes(SBOX[state[(i + 4 * (i % 4)) % 16]] for i in range(16))
        if number < 10:
            mixed = b""
            for c in range(0, 16, 4):
                column = state[c:c + 4]
                total = column[0] ^ column[1] ^ column[2] ^ column[3]
                mixed += bytes(column[i] ^ total ^ _double(column[i] ^ column[(i + 1) % 4]) for i in range(4))
            state = mixed
        state = _xor(state, keys[number])
    return state


def cmac(key, message):
    def twice(block):
        value = int.from_bytes(block) << 1
        return (value ^ (0x87 | 1 << 128 if value >> 128 else 0)).to_bytes(16)

    subkey = twice(aes(key, bytes(16)))
    cut = max(0, (len(message) - 1) // 16 * 16)
    last = message[cut:]
    if len(last) < 16:
        last, subkey = last + b"\x80" + bytes(15 - len(last)), twice(subkey)
    state = bytes(16)
    for i in range(0, cut, 16):
        state = aes(key, _xor(state, message[i:i + 16]))
    return aes(key, _xor(_xor(state, last), subkey))


def _add(a, b):
    if a is None or b is None:
        return a or b
    if a[0] == b[0]:
        if (a[1] + b[1]) % P == 0:
            return None
        slope = 3 * (a[0] * a[0] - 1) * pow(2 * a[1], -1, P)
    else:
        slope = (b[1] - a[1]) * pow(b[0] - a[0], -1, P)
    x = (slope * slope - a[0] - b[0]) % P
    return x, (slope * (a[0] - x) - a[1]) % P


def multiply(scalar, point=G):
    result = None
    while scalar:
        if scalar & 1:
            result = _add(result, point)
        point, scalar = _add(point, point), scalar >> 1
    return result


def on_curve(point):
    x, y = point
    return x < P and y < P and (y * y - x * x * x + 3 * x - B) % P == 0


def private_key():
    return 1 + secrets.randbelow(N - 1)


def f4(u, v, x, z):
    return cmac(x, u + v + bytes([z]))


def f5(shared, n1, n2, a1, a2):
    """MacKey and LTK. An address is its type byte and six address bytes."""
    key = cmac(bytes.fromhex("6C888391AAF5A53860370BDB5A6083BE"), shared)
    return tuple(cmac(key, bytes([i]) + b"btle" + n1 + n2 + a1 + a2 + b"\x01\x00") for i in (0, 1))


def f6(key, n1, n2, r, capabilities, a1, a2):
    return cmac(key, n1 + n2 + r + capabilities + a1 + a2)


def g2(u, v, x, y):
    """The number both sides show, before it is cut to six digits."""
    return int.from_bytes(cmac(x, u + v + y)[-4:])
