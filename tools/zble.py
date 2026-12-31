"""Companion for the encrypted ZMarkable transfer characteristic."""

import argparse
import asyncio
from pathlib import Path
import struct
import sys

CHAR = "c1db5501-6a2d-45bb-989d-9c30e1250b14"
LIMIT = 4 << 20


def pack(n):
    return struct.pack(">I", n)


async def put(client, name, data):
    raw = name.encode("ascii")
    if (
        len(data) > LIMIT
        or not 1 <= len(raw) <= 15
        or name.startswith(".")
        or any(c in b"/\\" or not 32 <= c < 127 for c in raw)
    ):
        raise ValueError("use an ASCII basename up to 15 bytes and a file up to 4 MiB")

    async def write(frame):
        await client.write_gatt_char(CHAR, frame, response=True)

    await write(b"P" + pack(len(data)) + raw)
    for i in range(0, len(data), 15):
        await write(b"W" + pack(i) + data[i : i + 15])
    await write(b"F")


async def get(client):
    await client.write_gatt_char(CHAR, b"I", response=True)
    meta = await client.read_gatt_char(CHAR)
    if len(meta) < 5:
        raise ValueError("no file")
    size = int.from_bytes(meta[:4], "big")
    if size > LIMIT:
        raise ValueError("oversized file")
    data = bytearray()
    while len(data) < size:
        await client.write_gatt_char(CHAR, b"R" + pack(len(data)), response=True)
        chunk = await client.read_gatt_char(CHAR)
        if not chunk or len(chunk) > min(512, size - len(data)):
            raise ValueError("invalid chunk")
        data.extend(chunk)
    return bytes(data)


async def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("address")
    parser.add_argument("action", choices=("send", "receive"))
    parser.add_argument("file", type=Path)
    parser.add_argument("--name")
    args = parser.parse_args()
    from bleak import BleakClient

    async with BleakClient(
        args.address, pair=sys.platform != "darwin", timeout=60
    ) as client:
        if args.action == "send":
            await put(client, args.name or args.file.name, args.file.read_bytes())
        else:
            data = await get(client)
            with args.file.open("xb") as f:
                f.write(data)


if __name__ == "__main__":
    asyncio.run(main())
