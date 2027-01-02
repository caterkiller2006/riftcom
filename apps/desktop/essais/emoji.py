"""Dessine des emojis dans WebKitGTK et dit si la page a survécu. Usage : emoji.py [emoji à vérifier seul] (la police vient de FONTCONFIG_FILE)."""
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

PAGE = """<meta charset=utf-8><p style="font-size:40px">👀 💜 🩷 🎮 🏁 😀 🇫🇷 🔥 🌈</p><p id=tous style="font-size:13px"></p><canvas id=c width=400 height=60></canvas><script>
// Tous les emojis : un seul suffit à faire planter la page.
for (let i = 0x2300; i < 0x1FB00; i++) { if (i === 0x2C00) i = 0x1F000; const e = String.fromCodePoint(i); if (/\\p{Emoji_Presentation}/u.test(e)) tous.append(e, ' '); }
setTimeout(() => { const g = c.getContext('2d'); g.font = '40px sans-serif'; g.fillText('TEXTE', 0, 45);
const d = g.getImageData(0, 0, 400, 60).data; let n = 0;
for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 200 && Math.max(d[i], d[i+1], d[i+2]) - Math.min(d[i], d[i+1], d[i+2]) > 60) n++;
document.title = n > 300 ? 'OK' : 'SANS COULEUR ' + n; }, 1500);</script>"""
result = ["SANS REPONSE"]


def done(text):
    result[0] = text
    Gtk.main_quit()


if len(sys.argv) > 1:  # seul : la page ne contient rien d'autre, pour ne pas planter sur un autre emoji
    PAGE = "<meta charset=utf-8><canvas id=c width=400 height=60></canvas>" + PAGE[PAGE.index("<script>"):].replace("for (let i = 0x2300", "for (let i = 0x1FB00")
PAGE = PAGE.replace("TEXTE", sys.argv[1] if len(sys.argv) > 1 else "👀💜🩷🎮🏁")
view = WebKit2.WebView()
view.connect("notify::title", lambda v, _: v.get_title() and done(v.get_title()))
view.connect("web-process-terminated", lambda *_: done("PLANTAGE"))
window = Gtk.Window(default_width=1200, default_height=750)
window.add(view)
window.show_all()
view.load_html(PAGE, None)
GLib.timeout_add_seconds(30, Gtk.main_quit)
Gtk.main()
print(result[0])
sys.exit(0 if result[0] == "OK" else 1)
