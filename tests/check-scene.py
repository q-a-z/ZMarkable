"""Independent decoder check using the separately obtained rmscene source."""
import sys
from pathlib import Path
src = Path(__file__).resolve().parents[1] / 'build/desk'
sys.path.insert(0,str(src/'formats/rmscene/src'))
from rmscene.scene_stream import read_tree

with (src/'test-page.rm').open('rb') as f:
    lines=list(read_tree(f).walk())
    assert len(lines)==131 and len(lines[0].points)==2 and lines[0].points[0].x==0
with (src/'roundtrip.rm').open('rb') as f:
    lines=list(read_tree(f).walk())
    assert [int(l.color) for l in lines]==[0,7]
    assert [len(l.points) for l in lines]==[2,1]
    assert [(int(l.tool),l.points[0].pressure) for l in lines]==[(15,32),(17,128)]
print('rmscene decoded generated page and local sync round trip')
