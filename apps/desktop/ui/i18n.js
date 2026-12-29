'use strict';
/*
 * Traduction de Riftcom (client et serveur : même fichier).
 *
 * Principe : les textes de l'interface sont écrits en français (langue source). En anglais (ou toute autre langue),
 * chaque texte affiché est cherché dans le dictionnaire de la langue — tel quel, ou avec des trous « {0} » pour les
 * phrases qui contiennent des valeurs (« Message privé à {0}… ») — et remplacé à l'écran. L'application n'a donc pas
 * à appeler la traduction : elle écrit en français, et ce fichier traduit ce qui apparaît (textes, infobulles,
 * champs d'aide, boîtes de dialogue). Changer de langue est immédiat, sans recharger la page.
 *
 * Ajouter une langue : créer lang/<code>.js sur le modèle de lang/en.js (window.OV_LANGS.<code> = { 'français': 'traduction' })
 * puis l'inscrire dans LANG_NAMES ci-dessous et dans index.html (balise <script>). Un texte sans traduction reste en français.
 * Les contenus des utilisateurs (chat, pseudos) ne sont jamais traduits : ils portent l'attribut translate="no".
 */
(function () {
  const SOURCE = 'fr';
  const LANG_NAMES = { fr: 'Français', en: 'English', es: 'Español', it: 'Italiano', de: 'Deutsch' }; // noms affichés dans le sélecteur
  const ATTRS = ['title', 'placeholder', 'aria-label', 'alt'];
  const SKIP = new Set(['SCRIPT', 'STYLE', 'TEXTAREA', 'NOSCRIPT']);
  const dicts = (window.OV_LANGS = window.OV_LANGS || {});

  let lang = SOURCE;
  let exact = new Map();
  let pats = [];
  const textRec = new WeakMap(); // nœud texte -> { src, out }
  const attrRec = new WeakMap(); // élément -> { attr: { src, out } }

  const escRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

  function compile(dict) {
    exact = new Map();
    pats = [];
    for (const [rawKey, v] of Object.entries(dict || {})) {
      const k = rawKey.replace(/\s+/g, ' ');
      if (!/\{\d+(:t)?\}/.test(k)) { exact.set(k, v); continue; }
      const order = [];
      const re = new RegExp('^' + escRe(k).replace(/\\\{(\d+)(:t)?\\\}/g, (_m, n, t) => { order.push([Number(n), !!t]); return '([\\s\\S]*?)'; }) + '$');
      pats.push({ re, order, v, weight: k.replace(/\{\d+(:t)?\}/g, '').length });
    }
    pats.sort((a, b) => b.weight - a.weight); // le motif le plus précis d'abord
  }

  function translate(s) {
    if (lang === SOURCE || typeof s !== 'string' || !s) return s;
    const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(s);
    const core = m[2].replace(/\s+/g, ' ');
    if (!core) return s;
    let out = exact.get(core);
    if (out === undefined) {
      for (const p of pats) {
        const r = p.re.exec(core);
        if (!r) continue;
        const vals = {};
        p.order.forEach(([n, rec], i) => { vals[n] = rec ? translate(r[i + 1]) : r[i + 1]; });
        out = p.v.replace(/\{(\d+)\}/g, (_x, n) => (vals[n] === undefined ? '' : vals[n]));
        break;
      }
    }
    if (out === undefined && core.includes(', ')) { // liste de libellés connus : « Chuchoter, Annonces forcées »
      const parts = core.split(', ').map((x) => exact.get(x));
      if (parts.every((x) => x !== undefined)) out = parts.join(', ');
    }
    if (out === undefined && core.includes(' + ')) { // raccourci : « Ctrl gauche + F7 » (F7 n'a pas de traduction)
      const keys = core.split(' + ');
      if (keys.some((x) => exact.has(x))) out = keys.map((x) => exact.get(x) ?? x).join(' + ');
    }
    return out === undefined ? s : m[1] + out + m[3];
  }

  function doText(node) {
    const rec = textRec.get(node);
    const src = rec && node.data === rec.out ? rec.src : node.data; // écrit par nous : on repart du français d'origine
    const out = translate(src);
    if (node.data !== out) node.data = out;
    if (out === src) textRec.delete(node); else textRec.set(node, { src, out });
  }

  function doAttr(el, name) {
    if (!el.hasAttribute(name)) return;
    const recs = attrRec.get(el) || {};
    const rec = recs[name];
    const cur = el.getAttribute(name);
    const src = rec && cur === rec.out ? rec.src : cur;
    const out = translate(src);
    if (cur !== out) el.setAttribute(name, out);
    if (out === src) delete recs[name]; else recs[name] = { src, out };
    attrRec.set(el, recs);
  }

  function walk(node) {
    if (node.nodeType === 3) { if (!(node.parentNode && notr(node.parentNode))) doText(node); return; }
    if (node.nodeType !== 1 || SKIP.has(node.tagName) || node.getAttribute('translate') === 'no') return;
    for (const a of ATTRS) doAttr(node, a);
    for (let c = node.firstChild; c; c = c.nextSibling) walk(c);
  }
  function notr(el) { return !!(el.closest && el.closest('[translate="no"]')); }

  let observer = null;
  function observe() {
    if (observer || !window.MutationObserver) return;
    observer = new MutationObserver((muts) => {
      for (const m of muts) {
        if (m.type === 'childList') m.addedNodes.forEach((n) => { if (!n.parentNode || !notr(n.parentNode)) walk(n); });
        else if (m.type === 'characterData') { if (!notr(m.target.parentNode || m.target)) doText(m.target); }
        else if (m.type === 'attributes') { if (!notr(m.target)) doAttr(m.target, m.attributeName); }
      }
    });
    observer.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  }

  function resolve(pref) {
    if (pref === 'auto' || !pref) {
      const sys = String((navigator.languages && navigator.languages[0]) || navigator.language || SOURCE).slice(0, 2).toLowerCase();
      return LANG_NAMES[sys] && (sys === SOURCE || dicts[sys]) ? sys : 'en';
    }
    return LANG_NAMES[pref] && (pref === SOURCE || dicts[pref]) ? pref : SOURCE;
  }

  function apply(l) {
    lang = l;
    compile(l === SOURCE ? {} : dicts[l]);
    document.documentElement.lang = l;
    if (document.body) walk(document.body);
    const t = document.querySelector('title');
    if (t) doText(t.firstChild || t.appendChild(document.createTextNode('')));
  }

  let pref = 'auto';
  try { pref = localStorage.getItem('ov_lang') || 'auto'; } catch (e) { /* stockage indisponible : « auto » */ }

  const api = {
    t: translate,
    langs: () => Object.keys(LANG_NAMES).filter((k) => k === SOURCE || dicts[k]).map((k) => ({ code: k, name: LANG_NAMES[k] })),
    pref: () => pref,
    lang: () => lang,
    /** Date/heure : « fr-FR », « en-GB »… */
    locale: () => ({ fr: 'fr-FR', en: 'en-GB', es: 'es-ES', it: 'it-IT', de: 'de-DE' }[lang] || lang),
    /** Choisit la langue (« auto », « fr », « en »…) ; l'interface se met à jour tout de suite. */
    set(p) {
      pref = p || 'auto';
      try { localStorage.setItem('ov_lang', pref); } catch (e) { /* ignoré */ }
      apply(resolve(pref));
      document.dispatchEvent(new CustomEvent('ov-lang', { detail: { pref, lang } }));
    },
  };
  window.OVi18n = api;

  // Les fenêtres natives (alert, confirm, prompt) passent aussi par la traduction.
  for (const fn of ['alert', 'confirm', 'prompt']) {
    const orig = window[fn];
    if (typeof orig === 'function') window[fn] = (msg, ...rest) => orig.call(window, translate(String(msg)), ...rest);
  }

  observe();
  const start = () => apply(resolve(pref));
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
})();
