#!/usr/bin/env python3
"""Checks that each exe given loads its linked libraries only from System32.

    python scripts/check-load-flag.py seraphim.exe seraphim-cli.exe

Reads DependentLoadFlags in a 64-bit PE file's load configuration, which the linker's
/DEPENDENTLOADFLAG sets (the build.rs of seraphim-app and seraphim-cli).
"""

import struct
import sys

# LOAD_LIBRARY_SEARCH_SYSTEM32 (libloaderapi.h).
SYSTEM32 = 0x800
# Places from the PE format: the load configuration's entry in the data directories, and
# DependentLoadFlags in IMAGE_LOAD_CONFIG_DIRECTORY64.
LOAD_CONFIG_ENTRY = 10
DEPENDENT_LOAD_FLAGS = 78


def dependent_load_flags(data):
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[:2] != b"MZ" or data[pe : pe + 4] != b"PE\0\0":
        raise ValueError("not an exe")
    sections, optional_size = struct.unpack_from("<H12xH", data, pe + 6)
    optional = pe + 24
    if struct.unpack_from("<H", data, optional)[0] != 0x20B:
        raise ValueError("not a 64-bit exe")
    address = struct.unpack_from("<I", data, optional + 112 + 8 * LOAD_CONFIG_ENTRY)[0]
    if address == 0:
        raise ValueError("no load configuration")
    for n in range(sections):
        start, size, offset = struct.unpack_from("<III", data, optional + optional_size + 40 * n + 12)
        if start <= address < start + size:
            place = offset + address - start
            if struct.unpack_from("<I", data, place)[0] < DEPENDENT_LOAD_FLAGS + 2:
                raise ValueError("a load configuration without DependentLoadFlags")
            return struct.unpack_from("<H", data, place + DEPENDENT_LOAD_FLAGS)[0]
    raise ValueError("the load configuration is in no section")


def main(paths):
    if not paths:
        sys.exit(__doc__)
    failed = False
    for path in paths:
        try:
            with open(path, "rb") as f:
                flags = dependent_load_flags(f.read())
            good, says = flags == SYSTEM32, f"DependentLoadFlags {flags:#x}, wanted {SYSTEM32:#x}"
        except (OSError, ValueError, struct.error) as e:
            good, says = False, str(e)
        print(f"{'ok   ' if good else 'FAIL '} {path}: {says}")
        failed |= not good
    sys.exit(failed)


if __name__ == "__main__":
    main(sys.argv[1:])
