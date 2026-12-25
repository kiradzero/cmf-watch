"""Adds files to the empty FAT16 app volume that cmf-watch-utils stages into the virtual NAND."""
import struct

ENTRY = 32
LOWER_CASE = 0x18  # both the name and the extension are shown in lower case
DATE = (2026 - 1980) << 9 | 1 << 5 | 1


def geometry(volume):
    sector, per_cluster, reserved, fats, root_entries, _, _, fat_sectors = struct.unpack_from("<HBHBHHBH", volume, 11)
    root = (reserved + fats * fat_sectors) * sector
    return reserved * sector, root, root + root_entries * ENTRY, per_cluster * sector


def directory_entry(name, attributes, cluster, size):
    stem, _, extension = name.partition(".")
    if not 0 < len(stem) <= 8 or len(extension) > 3:
        raise ValueError(f"Not an 8.3 name: {name}")
    raw = stem.upper().ljust(8).encode("ascii") + extension.upper().ljust(3).encode("ascii")
    return struct.pack("<11sBBBHHHHHHHI", raw, attributes, LOWER_CASE, 0, 0, DATE, DATE, 0, 0, DATE, cluster, size)


def add_directory(volume, directory, files):
    """Writes `directory` with `files` (name -> bytes) into a volume that has nothing in it yet."""
    fat, root, data, cluster_size = geometry(volume)
    if any(volume[root:data]):
        raise ValueError("The volume is not empty")
    following = 2

    def store(content):
        nonlocal following
        first = following
        count = max(1, -(-len(content) // cluster_size))
        start = data + (first - 2) * cluster_size
        if start + count * cluster_size > len(volume):
            raise ValueError("The files do not fit in the app volume")
        volume[start:start + count * cluster_size] = content.ljust(count * cluster_size, b"\0")
        for cluster in range(first, first + count):
            link = 0xFFFF if cluster == first + count - 1 else cluster + 1
            struct.pack_into("<H", volume, fat + 2 * cluster, link)
        following += count
        return first

    entries = [directory_entry(name, 0x20, store(content), len(content)) for name, content in files.items()]
    if (len(entries) + 2) * ENTRY > cluster_size:
        raise ValueError("Too many files for one directory cluster")
    own = following
    dots = [struct.pack("<11sBBBHHHHHHHI", mark.ljust(11), 0x10, 0, 0, 0, DATE, DATE, 0, 0, DATE, cluster, 0)
            for mark, cluster in ((b".", own), (b"..", 0))]
    store(b"".join(dots + entries))
    volume[root:root + ENTRY] = directory_entry(directory, 0x10, own, 0)
