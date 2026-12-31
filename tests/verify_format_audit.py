"""Check the first 42 libresults rows against the host decoder and each other."""
import re
import sys
from pathlib import Path

FORMATS = ["FB2", "FB2.ZIP", "TXT", "MOBI", "HTML", "CBZ", "DjVu"]


def verify(host, board):
    reference = [tuple(map(int, re.findall(r"\d+", line)))
                 for line in host if line.startswith("kind=")]
    assert len(reference) == 42
    count, docs = map(int, board[-1].removeprefix("LIB ").split())
    assert count == len(board) - 1 and count >= 42 and docs > 0
    for i, name in enumerate(FORMATS):
        results = []
        for j in range(6):
            pos = i * 6 + j
            tag, index, sample, kind, step, pages, pixels, crc, ms = board[pos].split()
            stream = j // 3
            k, mode, page, rc, got, total, ink = reference[pos]
            assert (k, mode, page, rc, got) == (5+i, stream, 1+(j%3 == 1), 0, 5+i)
            assert tag == "ROW" and int(index) == pos
            assert (int(sample), int(kind), int(step)) == (10*stream+i, k, j%3+1)
            assert int(pages) == total >= 2 and int(pixels) == ink > 0, (name, j, pixels, ink)
            assert re.fullmatch("[0-9a-f]{8}", crc)
            results.append((crc, int(ms)))
        a, b, c, d, e, f = results
        assert a[0] == c[0] == d[0] == f[0] and b[0] == e[0] != a[0]
        print(f"| {name} | {total} | {a[0]} | {b[0]} | {a[1]} | {b[1]} |")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O so assertions are active")
    verify(*(Path(f).read_text().splitlines() for f in sys.argv[1:]))
