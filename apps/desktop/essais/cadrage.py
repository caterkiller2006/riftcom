"""Ouvre cadrage.html dans WebKitGTK, le moteur d'affichage de Riftcom sous Linux, et lit le résultat dans le titre."""
import pathlib
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

result = ["ECHEC aucun résultat en 60 secondes"]


def titled(view, _):
    title = view.get_title() or ""
    if title.startswith(("OK", "ECHEC")):
        result[0] = title
        Gtk.main_quit()


view = WebKit2.WebView()
view.connect("notify::title", titled)
window = Gtk.Window(default_width=800, default_height=700)
window.add(view)
window.show_all()
view.load_uri(pathlib.Path(__file__).with_name("cadrage.html").resolve().as_uri())
GLib.timeout_add_seconds(60, Gtk.main_quit)
Gtk.main()
ok = result[0].startswith("OK")
print(f"::{'notice' if ok else 'error'}::Cadrage : {result[0]}")
sys.exit(0 if ok else 1)
