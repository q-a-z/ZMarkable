"""Generate self-contained two-page fixtures. No network or library access."""
from pathlib import Path
import zipfile

out = Path("build/desk")
pdf = bytearray(b"%PDF-1.4\n")
offsets = []

def obj(raw):
    offsets.append(len(pdf))
    pdf.extend(f"{len(offsets)} 0 obj\n".encode() + raw + b"\nendobj\n")

obj(b"<< /Type /Catalog /Pages 2 0 R >>")
obj(b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>")
for i in [5, 6]:
    obj(f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] /Resources << >> /Contents {i} 0 R >>".encode())
pdf.extend(b"% padding\n" * 1800000)
for x in [20, 200]:
    data = f"0 g {x} 60 120 300 re f 1 0 0 rg 10 450 20 20 re f\n".encode()
    obj(f"<< /Length {len(data)} >>\nstream\n".encode()+data+b"endstream")
xref = len(pdf)
pdf.extend(b"xref\n0 7\n0000000000 65535 f \n")
for pos in offsets:
    pdf.extend(f"{pos:010} 00000 n \n".encode())
pdf.extend(f"trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode())
(out / "viewer-test.pdf").write_bytes(pdf)
# Lossless 16x16 grayscale JPEG 2000 codestream encoded with OpenJPEG.
# Left half black, right half white. No fonts or vector marks in this PDF.
jpx = bytes.fromhex(
    "ff4fff5100290000000000100000001000000000000000000000001000000010"
    "00000000000000000001070101ff52000c00000001000404040001ff5c0010"
    "4040484850484850484850484850ff64002500014372656174656420627920"
    "4f70656e4a5045472076657273696f6e20322e352e34ff90000a000000000034"
    "0001ff93cfb408071fcfc0080069cfc01408f14b5d25cfc024172ca8893a2616"
    "57adc7da0800216e07faffd9"
)
pdf = bytearray(b"%PDF-1.6\n")
offsets.clear()
obj(b"<< /Type /Catalog /Pages 2 0 R >>")
obj(b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>")
obj(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] "
    b"/Resources << /XObject << /Tile 5 0 R >> >> /Contents 4 0 R >>")
data = b"q 400 0 0 500 0 0 cm /Tile Do Q\n"
obj(f"<< /Length {len(data)} >>\nstream\n".encode() + data + b"endstream")
obj(b"<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray "
    b"/BitsPerComponent 8 /Filter /JPXDecode " +
    f"/Length {len(jpx)} >>\nstream\n".encode() + jpx + b"\nendstream")
xref = len(pdf)
pdf.extend(b"xref\n0 6\n0000000000 65535 f \n")
for pos in offsets:
    pdf.extend(f"{pos:010} 00000 n \n".encode())
pdf.extend(f"trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode())
(out / "viewer-jpx.pdf").write_bytes(pdf)

with zipfile.ZipFile(out / "viewer-test.epub", "w") as z:
    z.writestr("mimetype", "application/epub+zip")
    z.writestr("META-INF/container.xml", '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="main.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
    z.writestr("main.opf", """<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
    <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">test</dc:identifier><dc:title>Test</dc:title><dc:language>en</dc:language></metadata>
    <manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/></manifest>
    <spine><itemref idref="a"/><itemref idref="b"/></spine></package>""")
    z.writestr("unused.bin", bytes(17 << 20))
    for x in ["a","b"]:
        z.writestr(x+".xhtml", '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Test</title></head><body><h1>Chapter '+x+'</h1><p style="color:#0000ff">'+x*15+'</p></body></html>')
