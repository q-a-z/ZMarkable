"""Small deterministic books shared by native host and opt-in board checks."""
from pathlib import Path
from struct import pack
from zipfile import ZipFile, ZIP_DEFLATED
import zlib
base = Path('build/desk')
out = base/'reader-formats'
out.mkdir(exist_ok=True)
text = 'ZMarkable — Книга о море. Синий берег и высокие волны. '
body = ''.join(f'<p>{i}. {text}</p>' for i in range(120))
fb = ('<?xml version="1.0" encoding="UTF-8"?><FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0"><description><title-info><book-title>Sea</book-title><lang>ru</lang></title-info></description><body><section>'+body+'</section></body></FictionBook>').encode()
(out/'test.fb2').write_bytes(fb)
with ZipFile(out/'test.fb2.zip','w',ZIP_DEFLATED) as z:
 z.writestr('folder/book.FB2',fb)
(out/'test.txt').write_text(''.join(str(i)+text+'\n' for i in range(140)))
(out/'test.html').write_text('<html><head><meta charset="utf-8"></head><body><h1>Ocean</h1>'+body+'</body></html>')
def png(x):
 def chunk(tag,b):
  return pack('>I',len(b))+tag+b+pack('>I',zlib.crc32(tag+b))
 rows=(b'\0'+bytes([255])*x+bytes(36)+bytes([255])*(64-x))*125
 return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',pack('>IIBBBBB',100,125,8,0,0,0,0))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b'')
with ZipFile(out/'test.cbz','w',ZIP_DEFLATED) as z:
 for i in (0,1):z.writestr(f'{i}.png',png(i*64))
html=('<html><body>'+body+'</body></html>').encode()
records=[html[i:i+4096] for i in range(0,len(html),4096)]
header=pack('>HHIHHI',1,0,len(html),len(records),4096,0)+pack('>4sIII',b'MOBI',232,2,65001)+bytes(216)
records.insert(0,header)
palm=b'Sea'+bytes(57)+b'BOOKMOBI'+bytes(8)+pack('>H',len(records))
pos=len(palm)+len(records)*8+2
for i,r in enumerate(records):
 palm+=pack('>II',pos,i)
 pos+=len(r)
(out/'test.mobi').write_bytes(palm+b'\0\0'+b''.join(records))
(out/'test.djvu').write_bytes((base/'djvulibre/doc/lizard2002.djvu').read_bytes())
with (out/'formats.h').open('w') as f:
 for i,ext in enumerate(['fb2','fb2.zip','txt','mobi','html','cbz','djvu'],5):
  b=(out/('test.'+ext)).read_bytes()
  print('static const unsigned char sample%d[]={'%i, file=f)
  for n in range(0,len(b),32): print(','.join(map(str,b[n:n+32]))+',',file=f)
  print('};',file=f)
 print('static const struct { const unsigned char *data; unsigned size; } samples[]={',file=f)
 for i in range(5,12):print('{sample%d,sizeof(sample%d)},'%(i,i),file=f)
 print('};',file=f)
