# Real EDIDs for tests

From the [linuxhw/EDID](https://github.com/linuxhw/EDID) repository (EDIDs collected by
linux-hardware.org users), licensed **CC BY 4.0**
(<https://creativecommons.org/licenses/by/4.0/>). Used only by `tests/edid_corpus.rs`;
nothing here ships in Seraphim.

**Changes made:** only the EDID itself was kept (the source files repeat it and add
`edid-decode` output); the numeric serial (bytes 12–15) is zeroed; the serial-number
descriptor (tag 0xFF) reads `SERIAL`; block 0's checksum is recomputed. The test checks
these stay anonymous.

The expected values in the test come from `edid-decode`'s output in the same source files,
not from Seraphim's parser.

| File | Monitor | Source (`Digital/…`), ID = MD5 of the original EDID as hex | SHA-256 of the file here |
| --- | --- | --- | --- |
| `pg27uqr.bin` | ASUS PG27UQR, 4K HDR, DisplayID | `ASUS/AUS274B/01BEE4D4ECC8` | `c1f0bc1c9928d6e7117d300fcd546bd66faecf4c5b5cf8c384ed1063f80f27ac` |
| `xg27acmg.bin` | ASUS XG27ACMG, 1440p 270 Hz HDR, DisplayID | `ASUS/AUS1B5E/C8EAFE8885FB` | `05bf29af3c62f76a17a986665446c22b87d656921161cfec106905f50027426f` |
| `pa278qv.bin` | ASUS PA278QV, 1440p office | `ASUS/AUS2700/094BF2FDB378` | `3735db6a82b926b2a407026bce27ca87ce6bfb8eb3228ed73e5a8a16da585163` |
| `b156han10.bin` | AUO B156HAN10.2, 15.6" 240 Hz laptop panel, HDR | `AU Optronics/AUO048E/5DFC6955325B` | `d40f598ac438e9ed8249ba58871519070389e5ddb61b64f1ffc7af0c740516a2` |
| `aoc24g2.bin` | AOC 24G2WG3-, 1080p 144 Hz | `AOC/AOC2402/375DED8E54D4` | `5c29c9695abeadcf7dcf0e6dcd726413f40fdd243503f17272f0a8ad7f031d36` |

To add one: take the hex under "edid-decode (hex):" up to 128 × (1 + byte 126) bytes,
check its lowercase-hex MD5 starts with the file's ID, anonymise as above, and add a row
here and a case to the test with values from the file's `edid-decode` text.
