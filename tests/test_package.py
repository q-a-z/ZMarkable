import importlib.util
import json
import re
from pathlib import Path
import unittest

root = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('zmp', root/'tools/package.py')
zmp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(zmp)

class Content(unittest.TestCase):
    def setUp(self):
        self.paper = json.loads((root/'content/paper.json').read_text())
        self.ui = json.loads((root/'content/ui.json').read_text())

    def test_context_ids_match_device(self):
        layout = (root/'rust/src/ui/layout.rs').read_text()
        enum = layout.split('pub enum View {',1)[1].split('}',1)[0]
        ids = {key[0].lower()+key[1:]:int(value)
               for key,value in re.findall(r'(\w+) = (\d+),',enum)}
        self.assertEqual(ids, {name:i for i,name in enumerate(zmp.VIEWS,64)})

    def test_variants_keep_paper(self):
        other = json.loads((root/'content/brushes.json').read_text())
        def paths(data):
            count, rows = zmp.struct.unpack_from("<HH",data)
            start = 4+32*count
            return data[4:start],data[start+64*rows:]
        a,b = (zmp.compile_data(self.paper,d) for d in (self.ui,other))
        self.assertNotEqual(a,b)
        self.assertEqual(paths(a),paths(b))

    def test_bundle(self):
        items=zmp.sources(root/"content",None)
        body=zmp.compile_data(self.paper,items)
        offset=4+32*len(self.paper)
        for item in items:
            marker,version,n,ident,title=zmp.struct.unpack_from("<BBH20s16s",body,offset)
            self.assertEqual((marker,version),(63,1))
            self.assertEqual(ident.rstrip(bytes(1)).decode(),item["id"])
            self.assertEqual(title.rstrip(bytes(1)).decode(),item["name"])
            self.assertEqual(body[offset+64:offset+64+64*n],zmp.compile_ui(item["ui"]))
            offset+=64+64*n
        self.assertEqual(offset,4+32*len(self.paper)+64*zmp.struct.unpack_from("<H",body,2)[0])
        for bad in [[],items*2,items*5,[dict(items[0],id="bad id")]]:
            with self.assertRaises(ValueError):
                zmp.compile_data(self.paper,bad)

    def test_gallery(self):
        for rect in [[0,0,1140,1302],[240,210,1450,1302],[240,210,800,400]]:
            with self.assertRaises(ValueError):
                zmp.layout_rows({"views":{"templates":{"gallery":rect}}})
        for path in ["ui.json","brushes.json"]:
            settings=json.loads((root/"content"/path).read_text())
            self.assertEqual(len(zmp.layout_rows({"views":{"templates":settings["views"]["templates"]}})),64)

    def test_torn_update(self):
        body = zmp.compile_data(self.paper, self.ui)
        prev = zmp.bank(1,body)
        self.ui['screens']['shortcuts']['items'][0][5] = 'My desk'
        live = zmp.bank(2,zmp.compile_data(self.paper,self.ui))
        self.assertEqual(zmp.revision(live),2)
        for data in [live[:-1],live[:23],live[:4]+bytes(4)+live[8:]]:
            self.assertEqual(zmp.revision(data),0)
            self.assertEqual(zmp.revision(prev),1)

    def test_guardrails(self):
        item = self.ui['screens']['shortcuts']['items'][2]
        for cmd in ['screen:missing','delete','shell']:
            item[6]=cmd
            with self.assertRaises(ValueError):
                zmp.compile_data(self.paper,self.ui)
        item[6]='note'
        item[2]=0
        with self.assertRaises(ValueError):
            zmp.compile_data(self.paper,self.ui)

    def test_view_bounds_and_authority(self):
        for name,block in [
            ("toolbar",{"from":"tools","to":[800,0,100,100]}),
            ("note",{"from":"templates","to":[0,180,200,100]}),
            ("reader",{"from":"shell"}),
            ("confirm",{"from":"save","command":"upload"}),
            ("quick",{"path":[[880,200],[1529,200]],"width":4}),
            ("sleep",{"from":[0,0,120,120]}),
        ]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                zmp.layout_rows({"styles":{}, "views":{name:{"blocks":[block]}}})

    def test_copy_budget_and_position(self):
        expensive={"from":[0,0,1620,2160],"to":[0,0,1,1]}
        for view in [{"blocks":[expensive]*5},{"position":[100,500]}]:
            with self.assertRaises(ValueError):
                zmp.layout_rows({"styles":{}, "views":{"reader":view}})

    def test_immutable_indices(self):
        self.paper[8],self.paper[9]=self.paper[9],self.paper[8]
        with self.assertRaises(ValueError):
            zmp.compile_data(self.paper,self.ui)

if __name__ == '__main__':
    unittest.main()

