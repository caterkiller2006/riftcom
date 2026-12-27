#!/usr/bin/env python3
"""Génère les pages HTML (embarquées dans les installeurs) à partir de README*.md et CHANGELOG*.md.

Ajouter une langue : copier README.en.md et CHANGELOG.en.md en README.<code>.md / CHANGELOG.<code>.md, les traduire, puis ajouter une ligne dans LANGS
(et dans « resources » de chaque tauri.conf.json, et dans le hook windows/hooks.nsh).

Usage :  pip install markdown     puis     python deploy/build-docs.py
Les fichiers sont écrits dans apps/desktop/src-tauri/docs et apps/server-desktop/src-tauri/docs.
"""
import html, pathlib, re, sys
import markdown

ROOT = pathlib.Path(__file__).resolve().parent.parent
VERSION = re.search(r'^version\s*=\s*"([^"]+)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(1)

CSS = """
:root{color-scheme:light dark;--bg:#fff;--fg:#1c2330;--muted:#5b6678;--line:#d9dee7;--code:#f1f4f9;--accent:#2457d6}
@media(prefers-color-scheme:dark){:root{--bg:#0f141c;--fg:#dde3ee;--muted:#98a3b6;--line:#2a3342;--code:#18202c;--accent:#6aa0ff}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.6 system-ui,"Segoe UI",Roboto,sans-serif}
main{max-width:56rem;margin:0 auto;padding:2rem 1.25rem 4rem}
header.top{border-bottom:1px solid var(--line);margin-bottom:1.5rem;padding-bottom:.75rem;color:var(--muted);font-size:.9rem}
header.top a{margin-right:1rem}
h1{font-size:2rem;margin:.2em 0 .4em}h2{font-size:1.45rem;margin:2.2em 0 .6em;padding-bottom:.25em;border-bottom:1px solid var(--line)}
h3{font-size:1.15rem;margin:1.8em 0 .5em}
a{color:var(--accent)}
code{font:.9em ui-monospace,Consolas,"Cascadia Mono",monospace;background:var(--code);padding:.1em .35em;border-radius:4px}
pre{background:var(--code);padding:.9rem 1rem;border-radius:6px;overflow:auto;line-height:1.45}
pre code{background:none;padding:0}
table{border-collapse:collapse;margin:1rem 0;display:block;overflow:auto}
th,td{border:1px solid var(--line);padding:.4rem .7rem;text-align:left;vertical-align:top}
th{background:var(--code)}
li{margin:.25em 0}
"""

def slug(value, sep):
    # même règle que GitHub : minuscules, ponctuation retirée, espaces -> tirets, accents conservés
    value = re.sub(r"<[^>]+>", "", value).strip().lower()
    value = re.sub(r"[^\w\s-]", "", value, flags=re.U)
    return re.sub(r"\s", "-", value)

# code : (README, CHANGELOG, page guide, page journal, titre guide, titre journal, libellés d'en-tête)
LANGS = {
    "fr": ("README.md", "CHANGELOG.md", "LISEZMOI.html", "CHANGELOG.html", "Riftcom — guide", "Riftcom — journal des changements",
           "Guide (LISEZMOI)", "Journal des changements"),
    "en": ("README.en.md", "CHANGELOG.en.md", "README.en.html", "CHANGELOG.en.html", "Riftcom — guide", "Riftcom — changelog",
           "Guide (README)", "Changelog"),
    "es": ("README.es.md", "CHANGELOG.es.md", "README.es.html", "CHANGELOG.es.html", "Riftcom — guía", "Riftcom — historial de cambios",
           "Guía (README)", "Historial de cambios"),
    "it": ("README.it.md", "CHANGELOG.it.md", "README.it.html", "CHANGELOG.it.html", "Riftcom — guida", "Riftcom — registro delle modifiche",
           "Guida (README)", "Registro delle modifiche"),
    "de": ("README.de.md", "CHANGELOG.de.md", "README.de.html", "CHANGELOG.de.html", "Riftcom — Anleitung", "Riftcom — Änderungsprotokoll",
           "Anleitung (README)", "Änderungsprotokoll"),
}

def render(src, title, lang, guide_page, log_page, guide_label, log_label):
    md = markdown.Markdown(extensions=["tables", "fenced_code", "sane_lists", "toc"],
                           extension_configs={"toc": {"slugify": slug}})
    text = src.read_text(encoding="utf-8")
    # Les blocs « gh:start … gh:end » (logo, badges, captures) ne sont faits que pour la page GitHub : images introuvables hors ligne.
    text = re.sub(r"<!-- gh:start -->.*?<!-- gh:end -->\s*", "", text, flags=re.S)
    body = md.convert(text)
    return f"""<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(title)}</title><style>{CSS}</style></head>
<body><main>
<header class="top"><strong>Riftcom {VERSION}</strong> &nbsp;·&nbsp; <a href="{guide_page}">{guide_label}</a><a href="{log_page}">{log_label}</a></header>
{body}
</main></body></html>
"""

def main():
    for app in ("desktop", "server-desktop"):
        out = ROOT / "apps" / app / "src-tauri" / "docs"
        out.mkdir(parents=True, exist_ok=True)
        for lang, (readme, change, gp, lp, gt, lt, gl, ll) in LANGS.items():
            (out / gp).write_text(render(ROOT / readme, gt, lang, gp, lp, gl, ll), encoding="utf-8")
            (out / lp).write_text(render(ROOT / change, lt, lang, gp, lp, gl, ll), encoding="utf-8")
        print("écrit :", out)

if __name__ == "__main__":
    sys.exit(main())
