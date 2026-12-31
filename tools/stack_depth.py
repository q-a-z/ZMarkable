#!/usr/bin/env python3
"""Deepest stack path of a call graph, from a disassembly of the image.

usage: stack_depth.py <objdump -d file> <root symbol fragment> [<root> ...]

Every function gets the stack it takes on entry (the one subtraction from
the stack pointer, or the pre-indexed store that opens its frame) and the
functions it calls directly.  Calls through a register are listed along
the deepest paths, for they are not followed: the numbers are a lower
bound of what the path needs, and a function pointer on it means more.
"""

import re
import sys

RE_FUNC = re.compile(r"^([0-9a-f]+) <(.+)>:$")
RE_FRAME = re.compile(
    r"\b(?:sub\tsp, sp, #(0x[0-9a-f]+|\d+)"
    r"|stp\tx\d+, x\d+, \[sp, -(0x[0-9a-f]+|\d+)\]!"
    r"|str\tx\d+, \[sp, -(0x[0-9a-f]+|\d+)\]!)"
)
RE_CALL = re.compile(r"\b(bl|xbl)\s+[0-9a-f]+ <(.+)>")
RE_INDIRECT = re.compile(r"\bblr?\t")


def functions(path):
    funcs = {}
    order = []
    name = None
    with open(path) as lines:
        for line in lines:
            found = RE_FUNC.match(line)
            if found:
                name = found.group(2)
                funcs[name] = {"frame": 0, "calls": [], "indirect": False, "seen_frame": False}
                order.append(name)
                continue
            if name is None:
                continue
            func = funcs[name]
            if not func["seen_frame"]:
                found = RE_FRAME.search(line)
                if found:
                    func["frame"] = int(next(g for g in found.groups() if g), 0)
                    func["seen_frame"] = True
            found = RE_CALL.search(line)
            if found:
                func["calls"].append(found.group(2))
            elif RE_INDIRECT.search(line):
                func["indirect"] = True
    return funcs, order


def deepest(funcs, root, limit=40):
    best = {}
    on_path = []

    def visit(name, depth):
        # Returns the deepest stack below this node, ignoring cycles.
        func = funcs.get(name)
        if func is None or len(on_path) > limit:
            return (0, [])
        if name in on_path:
            # Recursion: reported where it closes, counted once.
            return (0, [f"<recursion: {name[:60]}>"])
        below = (0, [])
        for callee in dict.fromkeys(func["calls"]):
            on_path.append(name)
            other = visit(callee, depth + func["frame"])
            on_path.pop()
            if other[0] > below[0]:
                below = other
        tail = [name] + below[1]
        if func["indirect"]:
            tail.append(f"<function pointer in {name[:60]}>")
        return (func["frame"] + below[0], tail)

    return visit(root, 0)


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    funcs, order = functions(sys.argv[1])
    for fragment in sys.argv[2:]:
        roots = [n for n in order if fragment in n]
        if not roots:
            print(f"{fragment}: no such function")
            continue
        for root in roots:
            total, path = deepest(funcs, root)
            print(f"== {root[:120]}: at least {total} bytes")
            used = 0
            for name in path:
                func = funcs.get(name)
                if func is None:
                    print(f"      {name}")
                    continue
                used += func["frame"]
                mark = "  (calls through a register)" if func["indirect"] else ""
                print(f"{used:6d}  {name[:110]}{mark}")


if __name__ == "__main__":
    main()
