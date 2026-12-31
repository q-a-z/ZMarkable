import io
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import zble
from rmf_sync import Library

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_sync import ID, bundle, Store


class Transport:
    """An ATT-sized loopback. Does not emulate Bluetooth security or Zephyr."""

    async def write_gatt_char(self, char, frame, response):
        assert response and char == zble.CHAR and len(frame) <= 20
        self.op = frame[:1]
        pos = int.from_bytes(frame[1:5], "big")
        if self.op == b"P":
            self.name = frame[5:]
            self.size = pos
            self.data = bytearray()
        elif self.op == b"W":
            assert pos == len(self.data)
            self.data.extend(frame[5:])
        elif self.op == b"F":
            assert len(self.data) == self.size
        elif self.op == b"R":
            self.pos = pos

    async def read_gatt_char(self, char):
        assert char == zble.CHAR
        if self.op == b"I":
            return zble.pack(self.size) + self.name
        assert self.op == b"R"
        return self.data[self.pos : self.pos + 22]


class TestExchange(unittest.IsolatedAsyncioTestCase):
    async def test_native_roundtrip(self):
        with tempfile.TemporaryDirectory() as d:
            src = Library(Path(d) / "src")
            dst = Library(Path(d) / "dst")
            store = Store()
            src.stage(ID, bundle(bytes(range(256)) * 3))
            src.sync(store, True)
            client = Transport()
            await zble.put(client, "notes.rmdoc", src.export(ID))
            dst.ingest(ID, await zble.get(client))
            dst.sync(store, True)
            self.assertEqual(dst.state["local"], src.state["local"])
            self.assertEqual(store.commits, 1)

    async def test_stale_tablet(self):
        with tempfile.TemporaryDirectory() as d:
            lib = Library(d)
            lib.stage(ID, bundle(b"first"))
            prev = lib.export(ID)
            lib.stage(ID, bundle(b"newer"))
            newer = lib.state["local"][ID]
            lib.ingest(ID, prev)
            self.assertEqual(lib.state["local"][ID], newer)
            data = io.BytesIO()
            with (
                zipfile.ZipFile(io.BytesIO(prev)) as old,
                zipfile.ZipFile(data, "w") as new,
            ):
                new.comment = old.comment
                for name, payload in bundle(b"edited").items():
                    new.writestr(name, payload)
            lib.ingest(ID, data.getvalue())
            self.assertEqual(lib.state["conflicts"][ID]["remote"], newer)
            lib.resolve(ID, "local")
            self.assertNotEqual(lib.state["local"][ID], newer)

    async def test_bounds(self):
        for name in ("../../x", "", "x" * 16):
            with self.assertRaises(ValueError):
                await zble.put(Transport(), name, b"")
        with tempfile.TemporaryDirectory() as d:
            dst = Library(d)
            raw = io.BytesIO()
            with zipfile.ZipFile(raw, "w") as z:
                for k, v in bundle(b"page").items():
                    z.writestr(k, v)
                z.writestr(ID + "/../invalid", b"data")
            with self.assertRaises(ValueError):
                dst.ingest(ID, raw.getvalue())
            self.assertEqual(dst.state["local"], {})

    async def test_edit_after_export_conflict(self):
        with tempfile.TemporaryDirectory() as d:
            src = Library(Path(d) / "src")
            dst = Library(Path(d) / "dst")
            store = Store()
            src.stage(ID, bundle(b"first"))
            src.sync(store, True)
            dst.sync(store)
            dst.stage(ID, bundle(b"tablet"))
            src.stage(ID, bundle(b"remote"))
            src.sync(store, True)
            client = Transport()
            await zble.put(client, "notes.rmdoc", dst.export(ID))
            dst.ingest(ID, await zble.get(client))
            dst.sync(store, True)
            self.assertIn(ID, dst.state["conflicts"])
            self.assertEqual(store.commits, 2)


if __name__ == "__main__":
    unittest.main()
