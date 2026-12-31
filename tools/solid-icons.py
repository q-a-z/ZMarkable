"""Generate native one-bit icons using a local Chrome executable. No network assets."""
from pathlib import Path
import base64, json, re, subprocess, sys, tempfile

root = Path(__file__).resolve().parents[1]
ui = root / 'rust/src/ui'
# Each entry has its final pixel size and a path in a 24 x 24 view box.
# The six approved quick settings masks are reused byte for byte.
quick = (root/'tools/quick-icons.html').read_text().split('const solid=[')[1].split('];')[0]
wifi, flight, rotation, sync, web, capture = re.findall("'([^']+)'", quick)
pen='M2 22L3.5 15L15 3.5L20.5 9L9 20.5Z M5 16L4.5 19.5L8 19Z M16.5 2L17.5 1Q19 0 20 1L23 4Q24 5 23 6L22 7Z'
bt='M10 1H12L20 7L14 12L20 17L12 23H10V15L6 19L4 17L9 12L4 7L6 5L10 9Z M12.7 6V10L15.5 7.7Z M12.7 14V18L15.5 16.3Z'
folder='M1 6Q1 4 3 4H9L12 7H21Q23 7 23 9V19Q23 21 21 21H3Q1 21 1 19Z M3 9V10.5H21V9Z'
notebook='M4 2Q4 1 6 1H19Q21 1 21 3V21Q21 23 19 23H6Q4 23 4 21Z M7 2V22H8.5V2Z M11 6V8H18V6Z'
circle='M22 12A10 10 0 1 0 2 12A10 10 0 1 0 22 12Z'
clock=circle+' M10.5 5H13V11L17 14L15.5 16L10.5 12.5Z'
plus='M10 2H14V10H22V14H14V22H10V14H2V10H10Z'
sliders='M2 5H6V3H10V5H22V7.5H10V9H6V7.5H2Z M2 11H15V9H19V11H22V13.5H19V15H15V13.5H2Z M2 17H8V15H12V17H22V19.5H12V21H8V19.5H2Z'
icons={
'Wifi':(60,wifi),'Flight':(60,flight),'Rotation':(60,rotation),'Sync':(60,sync),'Web':(60,web),'Capture':(60,capture),
'Home':(58,'M1 11L12 1L23 11V13H21V22H14V15H10V22H3V13H1Z'),
'Library':(58,'M2 3H7V22H2Z M3 6H6V8H3Z M9 2H13V22H9Z M14 5L18.5 4L23 21L18.5 22Z'),
'Calendar':(56,'M2 5Q2 4 4 4H6V1H9V4H15V1H18V4H20Q22 4 22 6V20Q22 22 20 22H4Q2 22 2 20Z M4 8H20V10H4Z M6 13H9V16H6Z M11 13H14V16H11Z M16 13H19V16H16Z'),
'Apps':(56,''.join(f'M{x} {y}h8v8h-8Z' for x in (2,14) for y in (2,14))),
'Pen':(54,pen),'List':(54,' '.join(f'M2 {y}h4v4h-4Z M8 {y}h14v4H8Z' for y in (3,10,17))),
'Search':(56,'M17 14L23 20L20 23L14 17A8.5 8.5 0 1 1 17 14Z M15 10A5 5 0 1 0 5 10A5 5 0 1 0 15 10Z'),
'New':(52,plus),'Settings':(59,sliders),
'Book':(58,'M1 4Q6 2 11 5V22Q6 19 1 21Z M23 4Q18 2 13 5V22Q18 19 23 21Z'),
'Note':(54,notebook),'Folder':(60,folder),'LargeFolder':(94,folder),'LargeNote':(94,notebook),
'File':(96,'M4 1H14L21 8V23H4Z M13 2V9H20Z M7 12H18V14H7Z M7 16H15V18H7Z'),
'Contrast':(59,circle+' M12 4.5A7.5 7.5 0 0 1 12 19.5Z'),
'Widgets':(55,'M2 2H11V14H2Z M2 16H11V22H2Z M13 2H22V8H13Z M13 10H22V22H13Z'),
'Bluetooth':(58,bt),'Display':(58,'M1 3H23V18H14V20H19V22H5V20H10V18H1Z M4 6H20V15H4Z'),
'Clock':(57,clock),'Moon':(57,'M15 1A11 11 0 1 0 23 15A10 10 0 0 1 15 1Z'),
'Lock':(57,'M5 10H6V7A6 6 0 0 1 18 7V10H19Q21 10 21 12V20Q21 22 19 22H5Q3 22 3 20V12Q3 10 5 10Z M9 10H15V7A3 3 0 0 0 9 7Z M10.5 14V19H13.5V14Z'),
'Info':(58,circle+' M10.5 6H13.5V9H10.5Z M10.5 11H13.5V18H10.5Z'),
'Cloud':(60,'M6 20A5.5 5.5 0 0 1 6 9A7 7 0 0 1 19.5 10A5 5 0 0 1 18 20Z'),
'Calculator':(58,'M4 1H20V23H4Z M6 4H18V9H6Z '+''.join(f'M{x} {y}h2v2h-2Z' for x in (7,11,15) for y in (12,17))),
'Timer':(58,'M9 1H15V3H13V4A9.5 9.5 0 1 1 11 4V3H9Z M10.5 7V14H13.5V7Z M18 4L20 2L22 4L20 6Z'),
'Filter':(55,'M1 3H23V6L14 14V20L10 22V14L1 6Z'),
'Storage':(59,'M5 4H19L23 14H1Z M1 15.5H23V21H1Z M17 17H21V19.5H17Z'),
'History':(56,'M2 2L5 5A10 10 0 1 1 2.5 16L6 15A6.5 6.5 0 1 0 7.5 7.5L10 10H2Z M11 8H13V12L16 14L15 16L11 13Z'),
'Back':(52,'M1 12L11 2L14 5L9 10H23V14H9L14 19L11 22Z'),
'Left':(42,'M5 12L15 2L18 5L11 12L18 19L15 22Z'),
'Right':(42,'M19 12L9 2L6 5L13 12L6 19L9 22Z'),
'Down':(42,'M2 9L5 6L12 13L19 6L22 9L12 19Z'),
'Up':(42,'M2 15L5 18L12 11L19 18L22 15L12 5Z'),
'Check':(40,'M1 12L4 9L9 14L20 3L23 6L9 20Z'),
'Close':(44,'M2 5L5 2L12 9L19 2L22 5L15 12L22 19L19 22L12 15L5 22L2 19L9 12Z'),
'More':(53,''.join(f'M{x} 12a2.45 2.45 0 1 0 4.9 0a2.45 2.45 0 1 0-4.9 0' for x in (1,9.55,18.1))),
'Star':(42,'M12 1L15.4 8L23 9L17.5 14.5L19 22L12 18.5L5 22L6.5 14.5L1 9L8.6 8Z'),
'Bookmark':(49,'M4 1H20V23L12 17L4 23Z'),
'Undo':(55,'M1 10L10 2V7Q23 7 23 22Q20 13 10 13V18Z'),
'Redo':(55,'M23 10L14 2V7Q1 7 1 22Q4 13 14 13V18Z'),
'Eraser':(56,'M1 14L13 2L23 12L13 22H9Z M5 14L10 19H12L15 16L9 10Z'),
'Open':(43,'M3 4H10V7H6V18H17V14H20V21H3Z M12 2H22V12H19V7L11 15L9 13L17 5H12Z'),
'Rename':(40,pen),'Pin':(42,'M5 2H19V5H17V11L21 15V17H13L12 23L11 17H3V15L7 11V5H5Z'),
'Copy':(42,'M2 2H16V5H5V16H2Z M7 7H22V22H7Z'),
'Upload':(42,'M2 15H5V19H19V15H22V22H2Z M3 10L12 1L21 10H14V17H10V10Z'),
'Save':(42,'M2 2H18L22 6V22H2Z M7 2V9H16V2Z M6 14H18V20H6Z'),
'Trash':(42,'M2 4H8V2H16V4H22V7H2Z M4 9H20L18 22H6Z M8 11L9 20H10.5L10 11Z M14 11L13.5 20H15L16 11Z'),
'Plus':(74,plus),'Minus':(42,'M2 10H22V14H2Z'),
'Stylus':(38,pen),'SmallBt':(43,bt),'Signal':(48,wifi),'Joining':(48,wifi[wifi.index('M5.5'):]),
'Sun':(58,'M18 12A6 6 0 1 1 6 12A6 6 0 1 1 18 12Z M11 0H13V4H11Z M11 20H13V24H11Z M0 11H4V13H0Z M20 11H24V13H20Z M3 4L4 3L7 6L6 7Z M17 18L18 17L21 20L20 21Z M17 6L20 3L21 4L18 7Z M3 20L6 17L7 18L4 21Z'),
}
# Nibs follow the tool order in settings::TOOLS.
icons.update({
'Ballpoint':(78,'M8 1H16V13H8Z M8 14H16L13 20V22H11V20Z M10 3V10H11V3Z'),
'Fineliner':(78,'M9 1H15V12H9Z M9 13H15L14 17H10Z M11 18H13V23H11Z'),
'Marker':(78,'M6 1H18V13H6Z M7 14H17V16H7Z M8 17H16V22H8Z'),
'Pencil':(78,'M8 1H16V15L12 23L8 15Z M9 15H15L13 19H11Z M10 2V14H11.5V2Z'),
'Mechanical':(78,'M9 1H15V6H9Z M9 7H15V16L13 19H11L9 16Z M11.4 20H12.6V23H11.4Z '+''.join(f'M10 {y}h4v1h-4Z' for y in (8,10,12,14))),
'Brush':(78,'M10 1H14L16 10H8Z M8 11H16V13H8Z M8 14H16Q18 19 10 23Q12 21 9 19Q7 17 8 14Z'),
'Highlighter':(78,'M5 1H19V12L16 15H8L5 12Z M8 16H16V20L8 23Z M7 9H17V10.5H7Z'),
'Calligraphy':(78,'M8 1H16V7H8Z M8 8H16L18 13L12 23L6 13Z M11.5 21V15A1.7 1.7 0 1 1 12.5 15V21Z'),
'Shader':(78,'M9 1H15L17 10H7Z M7 11H17V14H7Z M7 15H17L21 22H3Z M9 16L7 21H8.5L10 16Z M14 16L15.5 21H17L15 16Z'),
})
# The web client is served as one HTML file, even without Wi-Fi.
if sys.argv[1:] in (['--web'], ['--check-web']):
    aliases = {'Library':'Library','Local notes':'Note','Drafts':'List','Trash':'Trash',
               'Mirror':'Display','Rename':'Rename','Copy':'Copy','Restore':'Undo',
               'Open notebook':'Open','Folder':'Folder','Upload':'Upload','Search':'Search',
               'Sync':'Sync','File':'File','Close':'Close','Left':'Left','Right':'Right',
               'More':'More','Note':'Note','Pen':'Pen','Book':'Book'}
    paths = {label:icons[name][1] for label,name in aliases.items()}
    paths.update({
        'Disconnect':'M2 2H12V5H5V19H12V22H2Z M8 10H16V6L23 12L16 18V14H8Z',
        'Download':'M2 15H5V19H19V15H22V22H2Z M10 2H14V9H20L12 17L4 9H10Z',
        'Fit':'M2 2H10V5H5V10H2Z M14 2H22V10H19V5H14Z M2 14H5V19H10V22H2Z M19 14H22V22H14V19H19Z',
        'Move':'M1 4H9L12 7H23V21H1Z M5 13H13V10L19 14L13 18V15H5Z',
    })
    html = root/'app/web/index.html'
    content = html.read_text()
    start = content.index('const icons=')
    end = content.index('function icon(',start)
    out = content[:start]+'const icons='+json.dumps(paths,indent=1)+';\n'+content[end:]
    if '--check-web' in sys.argv:
        if content != out:
            raise SystemExit('Run python3 tools/solid-icons.py --web')
    else:
        html.write_text(out)
    sys.exit(0)

with tempfile.TemporaryDirectory() as tmp:
    page=Path(tmp)/'solid.html'
    page.write_text('<canvas width="96" height="96"></canvas><script>const paths='+json.dumps(list(icons.values()))+""";
const c=document.querySelector('canvas').getContext('2d');
const bytes=[];
for(const [size,path] of paths){
 c.resetTransform();c.clearRect(0,0,96,96);c.scale(size/24,size/24);
 c.fill(new Path2D(path),'evenodd');
 const rgba=c.getImageData(0,0,size,size).data;
 for(let y=0;y<size;y++)for(let x=0;x<size;x+=8){
  let b=0;
  for(let k=0;k<8&&x+k<size;k++)if(rgba[(y*size+x+k)*4+3]>=128)b|=128>>k;
  bytes.push(b);
 }
}
document.body.textContent=btoa(String.fromCharCode(...bytes));
</script>""")
    dom=subprocess.check_output([sys.argv[1],'--headless','--disable-background-networking',
        '--no-first-run','--user-data-dir='+tmp+'/profile','--dump-dom',page.as_uri()],text=True)
    data=base64.b64decode(dom.split('<body>')[1].split('<')[0].strip(),validate=True)
assert data[:2880]==(ui/'quick-solid.bin').read_bytes()
offset=0
lines=['// Generated by tools/solid-icons.py. Each row is MSB first.']
for name,(size,_) in icons.items():
    lines.append(f'pub const {name.upper()}: Icon = Icon({offset}, {size});')
    offset+=size*((size+7)//8)
assert len(data)==offset
lines.append(f'static MASKS: &[u8; {offset}] = include_bytes!("solid.bin");')
lines.append('#[cfg(test)]')
lines.append('const ALL: &[Icon] = &['+', '.join(k.upper() for k in icons)+'];')
(ui/'solid.bin').write_bytes(data)
(ui/'solid_data.rs').write_text(chr(10).join(lines)+chr(10))
print(len(icons),'icons,',offset,'bytes')
