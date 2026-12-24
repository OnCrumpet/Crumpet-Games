#!/usr/bin/env python3
"""Make the CJK font Crumpet Games carries again.

    scripts/cjk-font.py <folder with NotoSansCJKsc-Regular.otf and -Bold.otf>

The two fonts come from Noto CJK's release Sans2.004
(https://github.com/notofonts/noto-cjk, Sans/OTF/SimplifiedChinese/). Needs
fontTools (pip install fonttools).

Crumpet Market carries only the characters of its own text. Here the names of games are
what is shown most, so this one has the characters in common use, by the standards that
list them: the first level of GB 2312 (Chinese), Big5 (traditional Chinese) and JIS X 0208
(Japanese), all of KS X 1001's Korean, and whatever the app's own text uses besides.
"""
import glob
import os
import subprocess
import sys
import tempfile

from crates import folder

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates/app/ui/fonts")


def rows(encoding, first, last, lows):
    """The characters an old two-byte encoding has in these rows."""
    found = set()
    for high in range(first, last + 1):
        for low in lows:
            try:
                found.add(bytes([high, low]).decode(encoding))
            except UnicodeDecodeError:
                pass
    return found


def characters():
    full = range(0xA1, 0xFF)
    found = rows("gb2312", 0xB0, 0xD7, full)
    found |= rows("big5", 0xA4, 0xC6, [*range(0x40, 0x7F), *full])
    found |= rows("euc_jp", 0xB0, 0xCF, full)
    found |= rows("euc_kr", 0xB0, 0xC8, full)
    files = []
    for crate in ("crumpet-kit", "crumpet-fetch", "crumpet-fetch-accounts", "crumpet-fetch-install"):
        files += glob.glob(os.path.join(folder(crate), "src/**/*.rs"), recursive=True)
    files += glob.glob(os.path.join(folder("crumpet-kit"), "i18n/*.json"))
    files += glob.glob(os.path.join(ROOT, "crates/app/i18n/*.json"))
    for path in files:
        found |= {c for c in open(path, encoding="utf-8").read() if ord(c) >= 0x2E80}
    # Kana, their punctuation, Korean's single letters, and the wide forms of Latin ones.
    for start, end in [(0x20, 0x7F), (0x3000, 0x3100), (0x3131, 0x318F), (0x31F0, 0x3200), (0xFF00, 0xFFF0)]:
        found |= {chr(c) for c in range(start, end)}
    return "".join(sorted(found))


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    text = characters()
    print(len(text), "characters")
    with tempfile.NamedTemporaryFile("w", suffix=".txt", encoding="utf-8") as kept:
        kept.write(text)
        kept.flush()
        for weight in ["Regular", "Bold"]:
            subprocess.run(
                ["pyftsubset", os.path.join(sys.argv[1], f"NotoSansCJKsc-{weight}.otf"), f"--text-file={kept.name}",
                 f"--output-file={os.path.join(OUT, f'NotoSansCJK-{weight}-common.otf')}",
                 "--layout-features=", "--no-hinting"],
                check=True,
            )


if __name__ == "__main__":
    main()
