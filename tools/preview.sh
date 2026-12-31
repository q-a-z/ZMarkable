#!/usr/bin/env bash
# Build an offline viewer from the host tests' encoded panel masks (macOS).
set -euo pipefail
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="${OUT:-$repo/build/preview}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
FERRARI_PREVIEW="$out" bash "$repo/tools/test.sh" ui::screens::tests::preview -- --exact
for page in logo home reader day settings display writing tools power network saved profile bluetooth clock access about paper palette radio keyboard book notes grid; do
	sips -s format png "$out/$page.pgm" --out "$out/$page-full.png" >/dev/null
	sips -s format png -Z 720 "$out/$page.pgm" --out "$out/$page.png" >/dev/null
done
{
	cat <<'HTML'
<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ZMarkable · Preview</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#e5e3dd;color:#20221f;font:15px system-ui,sans-serif}
main{width:min(94vw,calc(75dvh - 92px),850px);min-width:min(94vw,320px);margin:18px auto}
nav{flex-wrap:wrap;display:flex;align-items:center;justify-content:space-between;margin-bottom:12px;gap:4px}
a{color:inherit;text-decoration:none}
nav a{font-size:clamp(12px,2.7vw,15px);padding:7px 4px;border-bottom:2px solid transparent}
nav a:hover{border-color:currentColor}
section{display:none;position:relative;background:white;box-shadow:0 6px 26px #28252018}
section:target,main:not(:has(section:target)) #home{display:block}
img{display:block;width:100%;height:auto;aspect-ratio:3/4}
section a{position:absolute;inset:0}
section a:focus-visible,section a:hover{outline:2px solid #385655;outline-offset:-2px}
p{font-size:13px;line-height:1.45;margin:12px 0;color:#50544c}
</style>
<main>
<nav aria-label="Screens"><a href="#logo">Start</a><a href="#home">Library</a><a href="#reader">Reading</a><a href="#day">Today</a><a href="#settings">Settings</a><a href="#writing">Writing</a><a href="#tools">Tools</a><a href="#power">Power</a><a href="#network">IP</a><a href="#radio">Wi-Fi</a><a href="#saved">Saved</a><a href="#paper">Note</a></nav>
HTML
	for page in logo home reader day settings display writing tools power network saved profile bluetooth clock access about paper palette radio keyboard book notes grid; do
		case "$page" in
			logo) title="ZMarkable logo" ;;
			home) title="Library" ;;
			reader) title="Reading" ;;
            day) title="Today" ;;
            settings|writing|tools|power|network|display|clock|access|about|paper|palette|saved|profile|bluetooth) title="$page" ;;
            keyboard) title="Wi-Fi password" ;;
            radio) title="Nearby networks" ;;
            book) title="The Odyssey" ;;
            notes) title="Field notes" ;;
			grid) title="Dot grid" ;;
		esac
		printf '<section id="%s"><img alt="%s" src="data:image/png;base64,' "$page" "$title"
		base64 < "$out/$page-full.png" | tr -d '\r\n'
		echo '">'
        case "$page" in
            settings)
                i=0
                for tab in radio bluetooth display writing clock power access about; do
                    echo "<a href='#$tab' aria-label='$tab' style='top:$((27+i*8))%;height:8%'></a>"
                    i=$((i+1))
                done ;;
            display|clock|power|access|about|bluetooth)
                echo '<a href="#settings" aria-label="Settings"></a>' ;;
            writing)
                echo '<a href="#settings" aria-label="Back" style="bottom:75%"></a><a href="#tools" aria-label="Choose tool" style="top:27%;bottom:58%"></a>' ;;
            tools) echo '<a href="#writing" aria-label="Writing"></a>' ;;
            saved) echo '<a href="#profile" aria-label="View profile" style="top:34%;bottom:60%"></a><a href="#settings" aria-label="Settings" style="bottom:70%"></a>' ;;
            profile) echo '<a href="#saved" aria-label="Saved networks"></a>' ;;
            paper) echo '<a href="#palette" aria-label="Show tools" style="left:63%;bottom:92%"></a><a href="#home" aria-label="Home" style="right:75%;bottom:90%"></a>' ;;
            palette) echo '<a href="#paper" aria-label="Done"></a>' ;;
            home|reader|day|radio|book)
                echo '<a href="#home" aria-label="Library" style="bottom:85%;right:65%"></a><a href="#reader" aria-label="Reading" style="top:7%;bottom:85%;left:35%;right:35%"></a><a href="#day" aria-label="Today" style="top:7%;bottom:85%;left:65%"></a><a href="#radio" aria-label="Settings" style="bottom:93%;left:60%"></a>'
                if [ "$page" != radio ] && [ "$page" != book ]; then echo '<a href="#settings" aria-label="Settings" style="top:86%;left:50%;right:27%"></a><a href="#paper" aria-label="Note" style="top:86%;left:73%"></a>'; fi
                if [ "$page" = radio ]; then echo '<a href="#keyboard" aria-label="Password entry" style="top:34%;bottom:61%"></a>'; fi
                if [ "$page" = home ] || [ "$page" = reader ]; then
                    if [ "$page" = home ]; then start=37; middle=47; end=57; else start=16; middle=62; end=70; fi
                    echo "<a href='#book' aria-label='The Odyssey' style='top:$start%;bottom:$((100-middle))%'></a><a href='#notes' aria-label='Note' style='top:$middle%;bottom:$((100-end))%'></a><a href='#grid' aria-label='Grid' style='top:$end%;bottom:$((91-end))%'></a>"
                fi ;;
            *) echo '<a href="#home" aria-label="Library"></a>' ;;
        esac
        echo '</section>'
    done
    echo '<p>Sample data from the Rust renderer. Network actions are available on the tablet.</p></main></html>'
} > "$out/prototype.html"
echo "$out/prototype.html"
