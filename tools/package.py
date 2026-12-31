"""Compile declarative resources. Install only with the explicit --install flag."""
import argparse, json, pathlib, struct, subprocess, zlib, hashlib, re

BANK = 320*1024
ACTIONS = ["", "native", "home", "library", "planner", "apps", "settings", "new", "drafts", "note", "wifi", "calculator", "stopwatch"]
STYLES = ["gesture", "title", "label", "solid", "outline", "black", "pink", "olive", "blue", "cyan", "red", "yellow"]
ROOTS = ["home","library","planner","apps"]

def check(ok, message):
    if not ok:
        raise ValueError(message)

def label(text, limit):
    check(len(text)<=limit and all(32<=ord(c)<127 for c in text), text)
    return text.encode("ascii")

# Stable ABI shared with ui/layout.rs. Append new contexts only.
VIEWS = "reader reading export bookmarks drawer browse confirm note local annotate toolbar tools templates settings display writing clock power access device pens alternate preferences readingPrefs quick wifi bluetooth password profile forget drafts localNotes noteActions rename delete rail widgets profiles widgetSize appearance newItem libraryList libraryGrid fileMenu fileChoices details search folder renameFile copy move trash selection dashboard planner apps calculator stopwatch editor sleep cloud servers schedule transfer syncPower storage conflicts history files addServer cloudOption link syncDocument cloudConfirm status retryNote retryPdf loading".split()
PAINT = ["native","title","label","solid","outline","black","pink","olive","blue","cyan","red","yellow","paper","frame","invert","surface","body"]
SWIPES = ["up","down","left","right"]

# Design-space bindings, resolved at pack time. Runtime only dispatches
# within the active native surface, never to an arbitrary firmware address.
SLOTS = {
    "reader": dict(back=[0,0,320,110], title=[320,0,340,110],
        bookmarks=[660,0,320,110], export=[980,0,200,110],
        annotate=[1180,0,440,110], previous=[0,2050,460,110],
        progress=[460,2050,700,110], next=[1160,2050,460,110]),
    "toolbar": dict(tools=[30,18,191,76], eraser=[231,10,119,92],
        undo=[351,10,120,92], redo=[471,10,120,92], hide=[591,10,120,92],
        color=[711,10,124,92]),
    "confirm": dict(title=[235,875,1150,98], cancel=[245,1090,330,106],
        discard=[645,1090,330,106], save=[1045,1090,330,106]),
    "settings": {key:[24+(i%2)*806,530+(i//2)*242,766,242]
        for i,key in enumerate("appearance widgets wifi bluetooth display writing clock power access device cloud reading".split())},
    "quick": dict(brightness=[880,252,630,118],wifi=[880,370,630,124],
        flight=[880,494,630,112],rotation=[880,606,630,112],sync=[880,718,630,124]),
    "rename": dict(cancel=[80,766,330,106],clear=[650,766,320,106],rename=[1160,766,350,106]),
    "delete": dict(cancel=[983,862,365,106],delete=[570,862,300,106]),
    "tools": dict(swap=[846,1250,144,92],done=[857,1740,123,74]),
    "bookmarks": dict(toggle=[740,207,760,134]),
}
for key in ["note","local","annotate"]:
    SLOTS[key]=dict(back=[0,60,320,110],toolbar=[1230,60,390,110])
    if key=="annotate":
        SLOTS[key]["save"]=[990,60,238,110]
    else:
        SLOTS[key].update(templates=[320,60,315,110],library=[635,60,350,110],zoom=[985,60,225,110])

def region(view,value):
    if isinstance(value,str):
        check(value in SLOTS.get(view,{}),f"Unknown slot {view}.{value}")
        return SLOTS[view][value]
    return value

def layout_rows(ui):
    out = bytearray()
    for name, view in ui.get("views", {}).items():
        key = 64 + VIEWS.index(name)
        check(set(view) <= {"blocks","swipes","position","gallery"}, name)
        area = 0
        def emit(style, source, dest, text="", a=0, b=0):
            out.extend(struct.pack("<4B8H44s",key,style,a,b,*dest,*source,label(text,44)))
        if "gallery" in view:
            x,y,w,h=view["gallery"]
            check(name=="templates" and x>=0 and y>=184 and w>=1110 and h>=1210
                  and x+w<=1620 and y+h<=2160, "gallery bounds")
            emit(253,[0]*4,[x,y,w,h])
        if "position" in view:
            x,y=view["position"]
            check(name=="toolbar" and 0<=x<=764 and 184<=y<=2048, "toolbar position")
            emit(253,[0]*4,[x,y,856,112])
        for before, after in view.get("swipes",{}).items():
            check(name not in ("toolbar","status","sleep","note","annotate","local","readingPrefs","retryNote","retryPdf"), name)
            emit(254,[0]*4,[0]*4,"",SWIPES.index(before)+1,SWIPES.index(after)+1)
        def expand():
            for block in view.get("blocks",[]):
                if "path" not in block:
                    yield block, 0, 0
                    continue
                points=block["path"]
                width=block.get("width",3)
                check(set(block)<={"path","width"} and len(points)>=2 and 1<=width<=8,block)
                for (x,y),(u,v) in zip(points,points[1:]):
                    rect=[min(x,u),min(y,v),abs(x-u)+1,abs(y-v)+1]
                    yield {"to":rect}, width, int(u<x) | (int(v<y)<<1)
        for block, width, flags in expand():
            check(set(block)<={"from","to","style","text"},block)
            src=region(name,block.get("from",[0]*4))
            dst=region(name,block.get("to",src))
            style=block.get("style","native")
            k=17 if width else PAINT.index(ui["styles"].get(style,style))
            text=block.get("text","")
            check(k!=0 or "from" in block, "missing source")
            check(bool(text)==(k in (1,2,3,4,16)), "text style")
            check(not (name=="sleep" and "from" in block),"sleep is paint only")
            for x,y,w,h in [dst]+([src] if "from" in block else []):
                if width: w,h=w+width-1,h+width-1
                check(x>=0 and y>=0 and w>0 and h>0 and x+w<=1620 and y+h<=2160,block)
                if name=="toolbar": check(x+w<=856 and y+h<=112,block)
                if name in ("note","annotate","local","retryNote","retryPdf"): check(y>=60 and y+h<=170,block)
                if name=="status": check(y+h<=60,block)
                if name=="quick": check(x>=854 and x+w<=1530 and y>=145 and y+h<=895,block)
            if k in (3,4): check(dst[2]>=96 and dst[3]>=88,block)
            if k in (13,15): check(min(dst[2:])>=40,block)
            area+=dst[2]*dst[3]+src[2]*src[3]+width*width*max(dst[2:])
            check(area<=1620*2160*4,"layout complexity")
            emit(k,src,dst,text,width,flags)
    return out

def compile_data(papers, ui):
    check(2<=len(papers)<=255, "catalog size")
    paths = bytearray()
    headers = bytearray()
    for i, p in enumerate(papers):
        kind = ["tile","lines","dots","grid"].index(p["kind"])
        wide = p["landscape"]
        mask = p["categories"]
        name = label(p["name"], 20)
        lines = p.get("lines", [])
        pitch = p.get("pitch",0)
        check(p["id"]==i and type(wide)==bool and 1<=mask<=15 and name, i)
        check((not kind and not pitch) or (kind and 24<=pitch<=512 and not lines),i)
        if i<2:
            check(not kind and not lines and mask==15 and wide==bool(i), "reserved blank")
        headers.extend(struct.pack("<BBBBHHI20s",kind,wide,mask,len(name),pitch,len(lines),len(paths),name))
        w,h=(1976,1620) if wide else (1620,1976)
        cost = sum(max(abs(x-a), abs(y-b))+1 for x,y,a,b in lines)
        check(cost<=2_000_000, "template too complex")
        for x,y,a,b in lines:
            check(0<=x<=w and 0<=a<=w and 0<=y<=h and 0<=b<=h,i)
            paths.extend(struct.pack("<4H",x,y,a,b))
    if isinstance(ui,list):
        check(1<=len(ui)<=8,"package count")
        rows=bytearray()
        seen=set()
        for item in ui:
            ident=item["id"]
            check(re.fullmatch("[a-z0-9_-]{1,20}",ident) and ident not in seen,"package id")
            seen.add(ident)
            title=item["name"]
            check(title.strip() and len(title)<=16,"package title")
            payload=compile_ui(item["ui"])
            check(0<len(payload)<=1023*64,"package size")
            rows.extend(struct.pack("<BBH20s16s24x",63,1,len(payload)//64,label(ident,20),label(title,16)))
            rows.extend(payload)
    else:
        rows=compile_ui(ui)
    check(len(rows)<=1024*64,"UI too large")
    body=struct.pack("<HH",len(papers),len(rows)//64)+headers+rows+paths
    check(len(body)<=BANK-16,"bank full")
    return bytes(body)

def compile_ui(ui):
    screens = ui["screens"]
    names = ROOTS+[n for n in screens if n not in ROOTS]
    check(len(names)<=32, "screen count")
    rows = bytearray()
    def row(style, gesture, x,y,w,h, text, cmd):
        action=32+names.index(cmd[7:]) if cmd.startswith("screen:") else ACTIONS.index(cmd)
        if action>=32:
            check(screens.get(names[action-32],{}).get("items"), "screen has no body")
        if gesture:
            check(action,"missing gesture action")
        else:
            check(24<=x and 120<=y and w>0 and h>0 and x+w<=1596 and y+h<=2136,"bounds")
            check(not action or (w>=100 and h>=88), "small target")
            check(style>=5 or (w>=100 and h>=88 and len(text)* (54 if style==1 else 29)<=w), "label width")
        rows.extend(struct.pack("<4B4H52s",names.index(n),style,gesture,action,x,y,w,h,label(text,52)))
    for n, s in screens.items():
        for key,cmd in s.get("gestures",{}).items():
            row(0,1+["up","down","left","right"].index(key),0,0,0,0,"",cmd)
        for style,x,y,w,h,text,cmd in s.get("items",[]):
            idx=STYLES.index(ui["styles"][style])
            check(idx>0,style)
            row(idx,0,x,y,w,h,text,cmd)
        check(n in ROOTS or s.get("items"), "empty screen")
    rows.extend(layout_rows(ui))
    return rows

def sources(folder, single):
    if single:
        return json.loads(single.read_text())
    manifest=folder/"packages.json"
    if not manifest.exists():
        return json.loads((folder/"ui.json").read_text())
    items=json.loads(manifest.read_text())
    check(isinstance(items,list),"packages list")
    for item in items:
        check(re.fullmatch(r"[a-zA-Z0-9_-]+[.]json",item["file"]),"layout filename")
        item["ui"]=json.loads((folder/item["file"]).read_text())
    return items

def bank(seq, body):
    header=struct.pack("<4sII",b"ZMP1",seq,len(body))
    return header+struct.pack("<I",zlib.crc32(header+body))+body

def revision(data):
    magic,seq,n,crc=struct.unpack_from("<4sIII",data)
    if magic!=b"ZMP1" or n>BANK-16 or zlib.crc32(data[:12]+data[16:16+n])!=crc:
        return 0
    return seq

def install(body):
    marker=re.search(r'CONTENT_MARKER "(ZCONTENT[0-9a-f]{32})"',pathlib.Path("build/desk/content_map.h").read_text())[1]
    def run(mode,cmd,data=None):
        script="""set -eu
test "$(cat /sys/devices/platform/lpgpr/root_part)" = a
test "$(cat /sys/class/block/mmcblk0p3/size)" = 8388608
test "$(cat /sys/class/block/mmcblk0p3/start)" = 8593442
if grep -q '^/dev/mmcblk0p3 ' /proc/mounts; then exit 1; fi
m=/tmp/zm-content
mkdir "$m"
mount -o MODE /dev/mmcblk0p3 "$m"
trap 'umount "$m"; rmdir "$m"' EXIT
p="$m/boot/zmarkable.content"
test ! -L "$m/boot"
test ! -L "$p"
test -f "$p"
test "$(stat -c %s:%h "$p")" = 663552:1
test "$(dd if="$p" bs=40 count=1 2>/dev/null)" = MARKER
""".replace("MODE",mode).replace("MARKER",marker)
        return subprocess.check_output(["ssh","-o","BatchMode=yes","root@10.11.99.1",script+cmd], input=data)
    raw=run("ro",'cat "$p"')
    check(len(raw)==663552 and raw[4096:4136]==marker.encode(),"container")
    a,b=raw[8192:8192+BANK],raw[8192+BANK:]
    check(not any(bank.startswith(b"ZMS") for bank in (a,b)), "resolve pending update in UI packages first")
    va,vb=revision(a),revision(b)
    if not (va or vb):
        check(not any(a+b),"unknown content, refusing overwrite")
    if (va or vb) and (a if va>vb else b).startswith(bank(max(va,vb),body)):
        print("Already installed",max(va,vb))
        return
    seq=max(va,vb)+1
    pos=8192+int(va>vb)*BANK
    payload=bank(seq,body).ljust(BANK,b"\0")
    digest=hashlib.sha256(raw).hexdigest()
    result=run("rw",f'''test "$(sha256sum "$p" | cut -d ' ' -f1)" = {digest}
dd of="$p" bs=4096 seek={pos//4096} conv=notrunc 2>/dev/null
sync
cat "$p"''',payload)
    check(result==raw[:pos]+payload+raw[pos+BANK:],"content readback failed")
    print("B content verified",seq,len(body))

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--install",action="store_true")
    parser.add_argument("--source",type=pathlib.Path,default=pathlib.Path("content"))
    parser.add_argument("--ui",type=pathlib.Path,help="Use a different layout JSON with the same paper catalog")
    parser.add_argument("--stdout",action="store_true")
    parser.add_argument("--describe", action="store_true")
    args=parser.parse_args()
    if args.describe:
        print(json.dumps(dict(views=VIEWS, slots=SLOTS, styles=PAINT, directions=SWIPES, commands=ACTIONS),indent=2))
        raise SystemExit
    body=compile_data(json.loads((args.source/"paper.json").read_text()), sources(args.source,args.ui))
    if args.stdout:
        import sys
        sys.stdout.buffer.write(bank(1,body))
    elif args.install:
        install(body)
    else:
        pathlib.Path("build/desk").mkdir(parents=True,exist_ok=True)
        pathlib.Path("build/desk/preview.zmp").write_bytes(bank(1,body))
        print("Package bytes",len(body)+16)
