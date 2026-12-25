import shutil
import struct
import subprocess
import tempfile
import unittest
from pathlib import Path

from flash.volume import add_directory


def empty(size=31 << 20):
    volume = bytearray(size)
    volume[:11] = b"\xeb\xfe\x90MSDOS5.0"
    struct.pack_into("<HBHBHHBHHHII", volume, 11, 512, 4, 1, 1, 512, size // 512, 0xF8, 479, 63, 255, 0, 0)
    volume[36:62] = b"\x80\x00\x29\x00\x00\x21\x48NO NAME    FAT     "
    volume[510:516] = b"\x55\xaa\xf8\xff\xff\xff"
    return volume


class VolumeTest(unittest.TestCase):
    @unittest.skipUnless(shutil.which("fsck.fat"), "needs fsck.fat")
    def test_fsck_accepts_the_volume(self):
        volume = empty()
        add_directory(volume, "wp2apps", {"L.pkg": b"x" * 70001, "0.pkg": b"y", "1.pkg": b"z" * 2048})
        with tempfile.TemporaryDirectory() as folder:
            image = Path(folder, "udisk.img")
            image.write_bytes(volume)
            result = subprocess.run(["fsck.fat", "-n", "-v", image], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("4 files", result.stdout)

    def test_refuses_a_used_volume(self):
        volume = empty()
        add_directory(volume, "wp2apps", {"0.pkg": b"y"})
        with self.assertRaises(ValueError):
            add_directory(volume, "wp2apps", {"0.pkg": b"y"})


if __name__ == "__main__":
    unittest.main()
