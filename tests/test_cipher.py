"""Examples from FIPS 197, RFC 4493 and the Bluetooth Core Specification (Vol 3, Part H, Appendix D)."""
import unittest

from radio import cipher

h = bytes.fromhex
U = h("20b003d2f297be2c5e2c83a7e9f9a5b9eff49111acf4fddbcc0301480e359de6")
V = h("55188b3d32f6bb9a900afcfbeed4e72a59cb9ac2f19d7cfb6b4fdd49f47fc5fd")
N1, N2 = h("d5cb8454d177733effffb2ec712baeab"), h("a6e8e7cc25a75f6e216583f7ff3dc4cf")
A1, A2 = h("0056123737bfce"), h("00a713702dcfc1")
SHARED = h("ec0234a357c8ad05341010a60a397d9b99796b13b4f866f1868d34f373bfa698")
MAC_KEY = h("2965f176a1084a02fd3f6a20ce636e20")


class CipherTest(unittest.TestCase):
    def test_aes(self):
        self.assertEqual(cipher.aes(bytes(range(16)), h("00112233445566778899aabbccddeeff")),
                         h("69c4e0d86a7b0430d8cdb78070b4c55a"))

    def test_cmac(self):
        key = h("2b7e151628aed2a6abf7158809cf4f3c")
        text = h("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411")
        self.assertEqual(cipher.cmac(key, b""), h("bb1d6929e95937287fa37d129b756746"))
        self.assertEqual(cipher.cmac(key, text[:16]), h("070a16b46b4d4144f79bdd9dd04a287c"))
        self.assertEqual(cipher.cmac(key, text), h("dfa66747de9ae63030ca32611497c827"))

    def test_shared_secret(self):
        a = 0x3F49F6D4A3C55F3874C9B3E3D2103F504AFF607BEB40B7995899B8A6CD3C1ABD
        b = int.from_bytes(V)
        self.assertEqual(cipher.multiply(a)[0].to_bytes(32), U)
        self.assertEqual(cipher.multiply(a, cipher.multiply(b))[0].to_bytes(32), SHARED)
        self.assertTrue(cipher.on_curve(cipher.multiply(b)))
        self.assertFalse(cipher.on_curve((1, 1)))

    def test_pairing_functions(self):
        self.assertEqual(cipher.f4(U, V, N1, 0), h("f2c916f107a9bd1cf1eda1bea974872d"))
        self.assertEqual(cipher.f5(SHARED, N1, N2, A1, A2), (MAC_KEY, h("6986791169d7cd23980522b594750a38")))
        self.assertEqual(cipher.f6(MAC_KEY, N1, N2, h("12a3343bb453bb5408da42d20c2d0fc8"), h("010102"), A1, A2),
                         h("e3c473989cd0e8c5d26c0b09da958f61"))
        self.assertEqual(cipher.g2(U, V, N1, N2), 0x2F9ED5BA)
