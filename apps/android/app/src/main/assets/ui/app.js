// Interface du téléphone. Tout passe par `Pont` (Pont.kt) : cette page n'a ni réseau, ni fichiers, ni mots de passe enregistrés.
'use strict';
const $ = id => document.getElementById(id);
const esc = s => String(s).replace(/[&<>"']/g, c => '&#' + c.charCodeAt(0) + ';');

const ICONS = {
  mic: 'M12 15a3 3 0 003-3V6a3 3 0 10-6 0v6a3 3 0 003 3zm7-4a7 7 0 01-14 0m7 7v3m-4 0h8',
  off: 'M12 15a3 3 0 003-3V6a3 3 0 10-6 0v6a3 3 0 003 3zm7-4a7 7 0 01-14 0m7 7v3m-4 0h8M3 3l18 18',
  head: 'M4 14v-2a8 8 0 0116 0v2M4 14h3v6H5a1 1 0 01-1-1zm16 0h-3v6h2a1 1 0 001-1z',
  headoff: 'M4 14v-2a8 8 0 0116 0v2M4 14h3v6H5a1 1 0 01-1-1zm16 0h-3v6h2a1 1 0 001-1zM3 3l18 18',
  spk: 'M5 9H3v6h2l5 4V5zm10 0a4 4 0 010 6m3-9a8 8 0 010 12',
  ear: 'M8 3h8a1 1 0 011 1v16a1 1 0 01-1 1H8a1 1 0 01-1-1V4a1 1 0 011-1zm3 3h2',
  bt: 'M7 7l10 10-5 4V3l5 4L7 17',
  tree: 'M4 6h16M8 12h12M8 18h12M4 12h.01M4 18h.01',
  gear: 'M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065zM15 12a3 3 0 11-6 0 3 3 0 016 0z',
  srv: 'M4 4h16v7H4zm0 9h16v7H4zM8 7.5h.01M8 16.5h.01',
  exit: 'M14 4h5v16h-5M10 8l-4 4 4 4m-4-4h10',
  plus: 'M12 5v14M5 12h14',
  back: 'M15 5l-7 7 7 7',
  person: 'M12 12a4 4 0 100-8 4 4 0 000 8zm-7 8a7 7 0 0114 0',
  lock: 'M6 11h12v9H6zm2 0V8a4 4 0 018 0v3',
  swap: 'M7 8h13l-4-4M17 16H4l4 4',
  chat: 'M4 5h16v11H9l-5 4z',
  mail: 'M3 6h18v12H3zm0 1l9 6 9-6',
  send: 'M4 12l16-8-6 16-3-7z',
  more: 'M12 5h.01M12 12h.01M12 19h.01',
  whis: 'M7 9a5 5 0 0110 0c0 4-4 4.5-4 8a3 3 0 01-5 2M10 9a2 2 0 014 0c0 1-1 1.5-1.5 2',
  shut: 'M6 6l12 12M18 6L6 18',
  check: 'M5 12l5 5 9-10',
  note: 'M9 18V5l11-2v13M9 18a3 3 0 11-6 0 3 3 0 016 0zm11-2a3 3 0 11-6 0 3 3 0 016 0z',
  stop: 'M7 7h10v10H7z',
  pen: 'M4 20l1-4L16 5l3 3L8 19z',
  left: 'M19 12H5l5-5M5 12l5 5',
  right: 'M5 12h14l-5-5M19 12l-5 5',
};
const icon = (n, z = 22) => `<svg width="${z}" height="${z}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${n === 'more' ? 3 : 2}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[n]}"/></svg>`;

// Couleur stable d'après le nom, toutes assez sombres pour une initiale blanche.
const COLORS = ['#a21caf', '#c2410c', '#047857', '#7e22ce', '#0f766e', '#be185d', '#1d4ed8', '#4d7c0f', '#be123c'];
const colorOf = name => COLORS[[...name].reduce((h, c) => (h * 31 + c.codePointAt(0)) >>> 0, 7) % COLORS.length];
const initial = name => esc(([...name.trim()][0] || '?').toUpperCase());

// Images déjà reçues, par empreinte. Celles qui manquent sont redemandées au téléphone jusqu'à leur arrivée.
const images = new Map(), missing = new Set();
let imagesVersion = 0, imagesAt = 0;
function image(hash) {
  if (!hash) return '';
  if (!images.has(hash)) {
    const url = call('image', hash);
    if (url) images.set(hash, url); else missing.add(hash);
  }
  return images.get(hash) || '';
}
function checkImages() {
  if (!missing.size || Date.now() - imagesAt < 1000) return;
  imagesAt = Date.now();
  for (const h of missing) {
    const url = call('image', h);
    if (url) { images.set(h, url); missing.delete(h); imagesVersion++; }
  }
}
const picture = (kind, name, hash) => {
  const url = image(hash);
  return `<span class="${kind}" translate="no" style="background:${colorOf(name)}">${url ? `<img src="${esc(url)}" alt="">` : initial(name)}</span>`;
};
const avatar = (name, hash = '') => picture('av', name, hash);
const tile = (name, hash = '') => picture('pic', name, hash);

// Une couleur de rôle vient du serveur : elle n'entre dans la page que si c'en est une, et elle est éclaircie ou assombrie
// jusqu'à être lisible sur le thème en cours (même règle que sur PC).
const luminance = rgb => {
  const [r, g, b] = rgb.map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
let light = false;
const readable = new Map();
function colorStyle(color) {
  if (!/^#[0-9a-f]{6}$/i.test(color)) return '';
  if (!readable.has(color)) {
    const back = luminance(light ? [238, 241, 246] : [30, 34, 46]), to = light ? 0 : 255;
    let rgb = [1, 3, 5].map(i => parseInt(color.slice(i, i + 2), 16));
    const contrast = c => { const l = luminance(c); return (Math.max(l, back) + 0.05) / (Math.min(l, back) + 0.05); };
    for (let i = 0; i < 40 && contrast(rgb) < 4.5; i++) rgb = rgb.map(v => v + (to - v) * 0.08);
    readable.set(color, rgb.map(v => Math.round(v)).join());
  }
  return ` style="color:rgb(${readable.get(color)})"`;
}
const roleTag = u => u.role ? `<small translate="no"${colorStyle(u.color)}>${esc(u.role)}</small>` : '';

let view = 'srv';      // srv (serveurs), tree (salons), chat, dms (conversations privées), dm (une conversation), son (soundboard), set (réglages)
let peer = '';         // personne de la conversation ouverte
let drafts = {};       // brouillon de chaque conversation
let unreadBefore = 0;
let shown = false;     // l'écran est visible
let state = null;      // dernier état du moteur, null si déconnecté
let drawn = '';        // ce qui est affiché dans la liste, pour ne la refaire que si elle change
let holding = false;
let whispering = false; // doigt posé sur la barre de chuchotement
let picked = [];        // destinataires cochés, pas encore validés
let pending = null;    // connexion en cours : ce qui a été demandé, pour la suite (empreinte, mot de passe)
let lastNotice = null;
let timer = 0;

const call = (name, ...args) => Pont[name](...args);
const get = (name, ...args) => JSON.parse(Pont[name](...args));

function toast(text, key = '') {
  const t = $('toast');
  t.setAttribute('translate', key ? 'no' : 'yes'); // le message d'une personne ne se traduit pas
  t.dataset.key = key; // message privé : toucher l'avis ouvre la conversation
  t.textContent = text;
  t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { t.hidden = true; }, 3500);
}
function sheet(html) {
  $('sheet').innerHTML = html;
  $('sheet').hidden = $('veil').hidden = false;
  $('sheet').scrollTop = 0;
}
function shut() {
  $('sheet').hidden = $('veil').hidden = true;
  $('sheet').innerHTML = '';
  padClosed();
  document.activeElement?.blur();
}

// ---- lecture de l'état

const everyone = () => state ? state.channels.flatMap(c => c.users) : [];
const here = () => state?.channels.find(c => c.id === state.channel);
const isCut = () => state.muted || state.deafened;

function refresh() {
  const all = get('etat');
  const was = !!state;
  state = all.moteur;
  if (!!state !== was) {
    holding = whispering = false;
    drafts = {};
    unreadBefore = 0;
    // En changeant de serveur, l'ancienne connexion se ferme d'abord : la tentative en cours continue.
    if (state || !pending?.busy) { pending = null; shut(); }
    lastNotice = state ? state.notice : null;
    go(state ? 'tree' : 'srv');
  }
  if (all.fin) pending = null;
  if (all.fin) sheet(`<h3>Connexion terminée</h3><p>${esc(all.fin)}</p><button class="big" data-a="shut">D'accord</button>`);
  if (!state) return;
  checkImages();
  if (state.notice !== lastNotice) {
    lastNotice = state.notice;
    toast(state.notice_text);
  }
  // `held` peut retomber tout seul (coupure, appel) : le bouton doit alors le montrer.
  if (holding && !state.held) holding = false;
  if (whispering && !state.whisper?.held) whispering = false;
  if (state.popup) {
    sheet(`<h3 translate="no">${esc(state.name || state.server)}</h3><p translate="no" style="white-space:pre-wrap">${esc(state.popup)}</p><button class="big" data-a="shut">Fermer</button>`);
    call('accueilVu');
  }
  const unread = state.privates.reduce((n, p) => n + p.unread, 0);
  if (unread > unreadBefore) {
    const p = state.privates.find(p => p.unread);
    toast(`${p.nick} : ${p.last.length > 90 ? p.last.slice(0, 90) + '…' : p.last}`, p.key);
  }
  unreadBefore = unread;
  if (view === 'son' && !hasBoard()) return go('tree'); // droit retiré entre-temps
  if (view === 'tree') drawTree();
  if (view === 'son') drawSons();
  if (view === 'dms') drawPrivates();
  if (view === 'chat' || view === 'dm') drawTalk();
  drawHead();
  drawDock();
}

// ---- dessin

function drawHead() {
  let html;
  if (view === 'tree' && state) {
    const name = state.name || state.server;
    const link = state.status === 'online'
      ? `<span class="ok">${state.rtt} ms</span> · ${state.count}${state.slots ? ' sur ' + state.slots : ''} connecté${state.count > 1 ? 's' : ''}`
      : '<span class="er">Reconnexion en cours…</span>';
    html = `${tile(name, state.icon)}<div class="g"><b translate="no">${esc(name)}</b><small>${link}</small></div><button class="ib" data-a="go" data-v="srv" aria-label="Mes serveurs">${icon('swap')}</button>`;
  } else if (view === 'chat') {
    html = `<div class="g"><b translate="no">${esc(here()?.name || '…')}</b><small>Chat du salon</small></div>`;
  } else if (view === 'dms') {
    html = '<div class="g"><b>Messages privés</b><small>Le serveur ne garde rien</small></div>';
  } else if (view === 'dm') {
    const p = partner();
    html = `${backButton()}<div class="g"><b translate="no">${esc(p.nick)}</b><small>${p.online ? 'Message privé' : 'Plus connecté'}</small></div><button class="ib" data-a="forget" aria-label="Effacer la conversation">${icon('more')}</button>`;
  } else if (view === 'son') {
    const n = board.pads.length;
    html = `<div class="g"><b>Soundboard</b><small>${editing ? 'Touche une case pour la régler' : n ? `${n} son${n > 1 ? 's' : ''}` : 'Aucun son'}</small></div>${n ? `<button class="mod ${editing ? 'on' : ''}" data-a="editSounds">${editing ? 'Terminé' : 'Modifier'}</button>` : ''}`;
  } else if (view === 'set') {
    html = `<div class="g"><b>Réglages</b><small>Sur ce téléphone</small></div>`;
  } else {
    html = `${state ? backButton() : ''}<div class="g"><b>Mes serveurs</b><small>Touche un serveur pour te connecter</small></div>`;
  }
  if ($('head').dataset.html !== html) $('head').innerHTML = $('head').dataset.html = html;
}
const backButton = () => `<button class="ib" data-a="back" aria-label="Retour" style="margin-left:-8px">${icon('back')}</button>`;

function drawTree() {
  // Qui parle change sans cesse : on ne touche alors qu'au contour, pour qu'un appui ne tombe jamais sur une ligne remplacée.
  const key = JSON.stringify([imagesVersion, state.channel, state.me, state.channels, state.banner, state.link], (k, v) => k === 'speaking' || k === 'volume' || k === 'whisper' ? undefined : v);
  if (key !== drawn) {
    drawn = key;
    const banner = showBanner ? image(state.banner) : '';
    $('main').innerHTML = (banner ? `<button class="ban" data-a="link" aria-label="Bannière du serveur"><img src="${esc(banner)}" alt=""></button>` : '') + state.channels.map(c => {
      const pad = Math.min(c.depth, 4) * 16;
      const people = c.users.map(u => {
        const flags = u.deafened ? 'headoff' : u.muted || u.silenced || u.cut ? 'off' : '';
        return `<button class="us" data-a="user" data-id="${u.id}" style="padding-left:${10 + pad}px">${avatar(u.nick, u.avatar)}<span class="n" translate="no">${esc(u.nick)}${roleTag(u)}</span><small class="wt"></small>${flags ? `<span class="er">${icon(flags, 18)}</span>` : ''}</button>`;
      }).join('');
      return `<button class="ch ${c.id === state.channel ? 'in' : ''}" data-a="room" data-id="${c.id}" style="padding-left:${10 + pad}px"><span translate="no">${esc(c.name)}</span>${c.password || c.restricted ? icon('lock', 16) : ''}<small>${c.max ? c.users.length + '/' + c.max : c.users.length || ''}</small></button>${people}`;
    }).join('');
  }
  const talking = new Set(everyone().filter(u => u.speaking && !u.cut).map(u => u.id));
  if (state.talking && !isCut()) talking.add(state.me);
  const whispers = new Map(everyone().filter(u => u.whisper && !u.cut).map(u => [u.id, u.whisper]));
  document.querySelectorAll('.us').forEach(e => {
    const w = whispers.get(+e.dataset.id);
    e.classList.toggle('sp', !w && talking.has(+e.dataset.id));
    e.classList.toggle('wsp', !!w);
    text(e.querySelector('.wt'), w ? w === 'annonce' ? 'fait une annonce' : 'te chuchote' : '');
  });
}

// Un salon et un rôle se reconnaissent à leur signe, le même dans toutes les langues.
const targetName = t => t.kind === 'c' ? `« ${t.name} »` : t.kind === 'r' ? '@' + t.name : t.name;
const targetNames = () => state.whisper.to.map(targetName).join(', ');
function whisperLabel() {
  const w = state.whisper, names = targetNames();
  if (w.reply) return `Répondre à ${names}`;
  return w.to.length === 1 || names.length <= 20 ? `Chuchoter à ${names}` : `Chuchoter à ${w.to.length} destinataires`;
}

// N'écrit que si le texte français change : la traduction remplace ensuite ce qui est affiché.
function text(el, t) { if (el.dataset.fr !== t) { el.dataset.fr = t; el.textContent = t; } }

// Les onglets du bas ; avant la connexion, seulement ceux qui servent déjà.
function drawNav() {
  const settings = ['set', 'gear', 'Réglages', hasUpdate ? '!' : 0];
  const tabs = state ? [['tree', 'tree', 'Salons', 0], ['chat', 'chat', 'Chat', state.room_unread], ['dms', 'mail', 'Messages', state.privates.reduce((n, p) => n + p.unread, 0)], ...hasBoard() ? [['son', 'note', 'Sons', 0]] : [], settings]
    : [['srv', 'srv', 'Serveurs', 0], settings];
  const html = tabs.map(([v, i, t, n]) => `<button data-a="go" data-v="${v}" class="${view === v || (v === 'dms' && view === 'dm') ? 'on' : ''}">${icon(i)}${t}${n ? `<span class="pt">${n > 99 ? '99+' : n}</span>` : ''}</button>`).join('');
  $('nav').className = tabs.length > 4 ? 'n5' : '';
  if ($('nav').dataset.html !== html) $('nav').innerHTML = $('nav').dataset.html = html;
}

function drawDock() {
  drawNav();
  $('dock').hidden = !state;
  if (!state) return;
  const cut = isCut(), ptt = state.ptt && !cut;
  const names = (here()?.users || []).filter(u => u.speaking && !u.whisper && !u.cut && u.id !== state.me).map(u => u.nick);
  const paused = micCutBySound();
  const label = cut ? 'Micro coupé' : paused ? 'Coupé par le son' : ptt ? (holding || state.held ? 'Tu parles' : 'Maintenir') : 'Micro actif';
  const key = [cut, ptt, paused, state.deafened].join();
  if ($('dock').dataset.key !== key) {
    $('dock').dataset.key = key;
    $('dock').innerHTML = `<div class="where"><span class="lvl"><i></i></span><span id="where"></span></div><div id="wb" class="wb" hidden><button id="wh" class="wh">${icon('whis')}<span></span></button><button data-a="pickWhisper" aria-label="Choisir les destinataires">${icon('plus')}</button><button data-a="closeWhisper" aria-label="Fermer le chuchotement">${icon('shut')}</button></div><div id="snd" class="son" hidden><div class="txt">${icon('note')}<span><b translate="no"></b><small><span class="reste" translate="no"></span> · <span class="pour"></span></small></span></div><button data-a="stopSound">${icon('stop')}Stop</button></div><div class="ctl"><button id="mic" class="mic ${cut ? 'off' : paused ? 'pause' : ptt ? 'ptt' : ''}" data-a="mic">${icon(cut || paused ? 'off' : 'mic')}<span></span></button><button data-a="deaf" class="${state.deafened ? 'off' : ''}" aria-label="${state.deafened ? 'Rétablir le casque' : 'Couper le casque'}">${icon(state.deafened ? 'headoff' : 'head', 24)}</button><button data-a="out" aria-label="Sortie du son">${icon('spk', 24)}</button><button data-a="exit" class="er" aria-label="Quitter le serveur">${icon('exit', 24)}</button></div>`;
  }
  text($('mic').lastChild, label);
  $('mic').classList.toggle('talk', ptt && !paused && (holding || state.held));
  $('dock').querySelector('.lvl i').style.width = Math.min(100, cut ? 0 : state.level * 400) + '%';
  drawPlaying();
  const w = state.whisper, whisperer = everyone().find(u => u.whisper && !u.cut);
  // Sous un doigt posé, la barre reste en place même si tous les destinataires sont partis.
  $('wb').hidden = !whispering && !w?.to.length;
  $('wh').classList.toggle('talk', whispering);
  if (w?.to.length) text($('wh').lastChild, whisperLabel());
  const where = state.status !== 'online' ? `<span class="er">${esc(state.detail || 'Reconnexion…')}</span>`
    : whispering ? `<span class="vi">${w?.to.length ? `Tu chuchotes à ${esc(targetNames())}` : 'Plus personne ne t\'entend'}</span>`
    : whisperer ? `<span class="vi">${esc(whisperer.nick)} ${whisperer.whisper === 'annonce' ? 'fait une annonce' : 'te chuchote'}</span>`
    : `Dans <b translate="no">${esc(here()?.name || '…')}</b>${state.deafened ? ' · casque coupé' : names.length ? ` · ${esc(names.join(', '))} parle${names.length > 1 ? 'nt' : ''}` : ''}`;
  if ($('where').dataset.html !== where) $('where').innerHTML = $('where').dataset.html = where;
}

// ---- conversations

const place = () => view === 'chat' ? 'salon' : peer;
// La personne d'en face : dans les conversations si l'on s'est déjà écrit, sinon parmi les présents.
function partner() {
  const p = state.privates.find(p => p.key === peer);
  if (p) return p;
  const u = everyone().find(u => u.key === peer);
  if (u) partner.nick = u.nick;
  return { nick: u?.nick || partner.nick || '?', online: !!u };
}
const time = at => new Date(at * 1000).toLocaleTimeString(OVi18n.locale(), { hour: '2-digit', minute: '2-digit' });

function drawTalk() {
  const input = $('txt'), online = state.status === 'online', open = online && (view === 'chat' || partner().online);
  if (input.disabled === open) input.disabled = !open;
  const hint = !online ? 'Reconnexion en cours…' : view === 'chat' ? `Message dans ${here()?.name || '…'}` : open ? `Message à ${partner().nick}` : `${partner().nick} n'est plus connecté`;
  if (input.dataset.fr !== hint) { input.dataset.fr = hint; input.placeholder = OVi18n.t(hint); } // un <textarea> n'est pas traduit tout seul
  const key = [place(), state.channel, state.talks, imagesVersion].join();
  if (key === drawn) return;
  const box = $('main'), bottom = !drawn || box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  const before = box.scrollTop;
  drawn = key;
  const lines = get('messages', place());
  const intro = view === 'dm' ? '<p class="nb" style="padding:12px 20px">Cette conversation n\'est gardée nulle part : elle s\'efface à la déconnexion.</p>'
    : lines.length ? '' : '<div class="vide"><b>Rien pour le moment</b>Écris le premier message du salon.</div>';
  box.innerHTML = intro + lines.map(m => m.welcome
    ? `<div class="wel"><b>Message du serveur</b><p translate="no">${esc(m.text)}</p></div>`
    : `<div class="msg">${avatar(m.nick, m.avatar)}<div><b translate="no"${colorStyle(m.color)}>${esc(m.nick)}</b><small>${time(m.at)}</small><p translate="no">${esc(m.text)}</p></div></div>`).join('');
  // On ne ramène en bas que si l'on y était : relire plus haut ne doit pas être interrompu.
  box.scrollTop = bottom ? box.scrollHeight : before;
}

function drawPrivates() {
  const key = imagesVersion + JSON.stringify(state.privates);
  if (key === drawn) return;
  drawn = key;
  $('main').innerHTML = state.privates.length
    ? state.privates.map(p => `<button class="row ${p.online ? '' : 'gone'}" data-a="dm" data-key="${esc(p.key)}">${avatar(p.nick, p.avatar)}<span class="g"><b translate="no">${esc(p.nick)}</b><small style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${p.mine ? '<span>Toi :</span> ' : ''}<span translate="no">${esc(p.last)}</span></small></span>${p.unread ? `<span class="pt">${p.unread}</span>` : p.online ? '' : '<small>Plus connecté</small>'}</button>`).join('')
    : '<div class="vide"><b>Aucune conversation</b>Dans Salons, touche une personne puis « Message privé ».</div>';
}

function openPrivate(key) {
  shut();
  peer = key;
  go('dm');
}

function fitInput() {
  const t = $('txt');
  t.style.height = '44px';
  t.style.height = Math.min(120, t.scrollHeight + 2) + 'px';
}

function send() {
  const refused = call('ecrire', place(), $('txt').value);
  if (refused) return $('txt').value.trim() ? toast(refused) : undefined;
  $('txt').value = drafts[place()] = '';
  fitInput();
  refresh();
  $('main').scrollTop = $('main').scrollHeight;
}

function drawServers() {
  const list = get('serveurs');
  $('main').innerHTML = updateRow() + (list.length ? list.map(s => {
    const on = state && s.adresse === state.server;
    return `<div class="srv"><button class="row" data-a="open" data-id="${esc(s.id)}">${tile(s.nom || s.adresse, s.icone)}<span class="g" translate="no"><b>${esc(s.nom || s.adresse)}</b><small>${esc(s.nom ? s.adresse : s.pseudo)}</small></span>${on ? '<small class="ok">Connecté</small>' : ''}</button><button class="ib" data-a="more" data-id="${esc(s.id)}" aria-label="Modifier ou supprimer">${icon('more')}</button></div>`;
  }).join('') : '<div class="vide"><b>Aucun serveur</b>Ajoute celui de tes amis avec son adresse.</div>')
    + `<div class="pad"><button class="big" data-a="edit">${icon('plus')}Ajouter un serveur</button></div>`;
}

// Nouvelle version trouvée toute seule : une ligne à toucher, jamais une fenêtre qui s'impose.
function updateRow() {
  const m = get('maj');
  if (!m.version) return '';
  return m.etape === 'charge' ? `<div class="row maj"><span class="g"><b>Téléchargement…</b><small>${m.pourcent} %</small></span></div>`
    : `<button class="row maj" data-a="update"><span class="g"><b>Mise à jour disponible</b><small>Version ${esc(m.version)}</small></span></button>`;
}

// La qualité en Bluetooth ne se choisit pas ici : elle dépend du téléphone et du casque.
const LE_AUDIO = {
  oui: 'Ce téléphone gère Bluetooth LE Audio. Avec un casque qui le gère aussi, le son est meilleur et le micro du casque reste utilisé.',
  non: 'Ce téléphone ne gère pas Bluetooth LE Audio : le son reste celui d\'un appel, pour garder le micro du casque.',
  '': 'Active le Bluetooth pour savoir si ce téléphone gère LE Audio, qui améliore le son en gardant le micro du casque.',
};
const THEMES = [['auto', 'Système'], ['sombre', 'Sombre'], ['clair', 'Clair']];
function drawSettings() {
  const r = get('reglages'), mine = call('monAvatar'), m = get('maj');
  const toggle = (k, t, d) => `<button class="row" data-a="toggle" data-k="${k}" role="switch" aria-checked="${r[k]}"><span class="g"><b>${t}</b><small>${d}</small></span><span class="sw ${r[k] ? 'on' : ''}"></span></button>`;
  const row = (a, t, d) => `<button class="row" data-a="${a}"><span class="g"><b>${t}</b><small>${d}</small></span></button>`;
  $('main').innerHTML = updateRow() + `<h2>Mon avatar</h2><button class="row" data-a="avatar"><span class="av" style="width:44px;height:44px;background:var(--strong)">${mine ? `<img src="${esc(mine)}" alt="">` : icon('person', 24)}</span><span class="g"><b>${mine ? 'Changer d\'avatar' : 'Choisir un avatar'}</b><small>Visible par tout le monde sur le serveur</small></span></button>`
    + `<h2>Parler</h2><div class="seg">${[[false, 'Détection de voix'], [true, 'Maintenir pour parler']].map(([v, t]) => `<button data-a="ptt" data-v="${v}" class="${r.maintenir === v ? 'on' : ''}" aria-pressed="${r.maintenir === v}">${t}</button>`).join('')}</div>`
    + toggle('bruit', 'Réduction de bruit', 'Atténue ventilateur, clavier et circulation')
    + '<h2>Écouter</h2>' + toggle('fidele', 'Son haute qualité', 'Haut-parleur et casque filaire. Sur haut-parleur, les autres peuvent s\'entendre en écho.')
    + `<div class="row"><span class="g"><b>Casque Bluetooth</b><small>${LE_AUDIO[r.leAudio]}</small></span></div>`
    + `<h2>Apparence</h2><div class="seg">${THEMES.map(([v, t]) => `<button data-a="theme" data-v="${v}" class="${r.theme === v ? 'on' : ''}" aria-pressed="${r.theme === v}">${t}</button>`).join('')}</div>`
    + toggle('banniere', 'Bannière du serveur', 'En haut de la liste des salons')
    + `<button class="row" data-a="langs"><span class="g"><b>Langue</b><small>${langName(r.langue)}</small></span></button>`
    + '<h2>Écran verrouillé</h2>'
    + row('lockhelp', 'Rien ne s\'affiche, ou il faut déverrouiller ?', 'Les réglages à vérifier, selon la marque')
    + '<h2>Aide</h2>' + row('log', 'Journal', 'Réseau, écran, appels : utile en cas de souci')
    + '<h2>Mises à jour</h2>' + `<button class="row" data-a="checkUpdate"><span class="g"><b>Vérifier maintenant</b><small>${m.etape === 'cherche' ? 'Recherche…' : `Version ${esc(r.version)}`}</small></span></button>`
    + `<button class="row" data-a="notifyUpdate" role="switch" aria-checked="${m.prevenir}"><span class="g"><b>Prévenir quand une nouvelle version est disponible</b><small>À l'ouverture, une question à GitHub par heure au plus, sans rien envoyer sur toi</small></span><span class="sw ${m.prevenir ? 'on' : ''}"></span></button>`;
}

const langName = code => code === 'auto' ? 'Automatique (celle du téléphone)' : `<span translate="no">${OVi18n.langs().find(l => l.code === code)?.name || code}</span>`;

// Thème et langue choisis ; rappelée par Android quand le téléphone passe en mode sombre ou clair.
let showBanner = true, hasUpdate = !!get('maj').version;
window.apparence = () => {
  const r = get('reglages');
  light = r.clair;
  showBanner = r.banniere;
  readable.clear();
  document.documentElement.dataset.theme = r.clair ? 'clair' : 'sombre';
  if (OVi18n.pref() !== r.langue) OVi18n.set(r.langue);
  $('txt').dataset.fr = '';
  $('txt').setAttribute('aria-label', OVi18n.t('Message'));
  go(view);
};
// Android a lu l'image choisie : on la cadre ici, avec le même code que sur PC.
let crop = null;
window.avatarChoisi = () => {
  const image = new Image();
  image.onerror = () => avatarChange('Image illisible.');
  image.onload = () => {
    sheet(`<h3>Cadrer l'avatar</h3><p>Fais glisser l'image. Écarte deux doigts pour l'agrandir.</p><canvas id="crop" width="480" height="480"></canvas><input type="range" id="zoom" aria-label="Taille"><button class="big alt" data-a="cropWhole">Image entière</button><div class="two"><button class="big alt" data-a="shut">Annuler</button><button class="big" data-a="cropOk">Utiliser</button></div>`);
    crop = RiftcomCrop($('crop'), $('zoom'), image, 1);
  };
  image.src = call('imageChoisie');
};
window.avatarChange = error => { if (view === 'set') drawSettings(); toast(error || 'Avatar changé.'); };

// Android a trouvé, téléchargé ou refusé une mise à jour.
let askedUpdate = false; // « Vérifier maintenant » : la réponse s'ouvre dans une fenêtre
window.majChange = notice => {
  const m = get('maj');
  if ($('dl')) { if (m.etape === 'charge') $('dl').textContent = `${m.pourcent} %`; else shut(); }
  if (askedUpdate && !m.etape) {
    askedUpdate = false;
    if (!notice && m.version && $('sheet').hidden) actions.update();
  }
  if (view === 'set') drawSettings();
  if (view === 'srv') drawServers();
  hasUpdate = !!m.version;
  drawDock();
  if (notice) toast(notice);
};

function go(v) {
  if (view === 'chat' || view === 'dm') drafts[place()] = $('txt').value;
  view = v;
  drawn = '';
  const talk = !!state && (v === 'chat' || v === 'dm');
  $('send').hidden = !talk;
  if (talk) { $('txt').value = drafts[place()] || ''; fitInput(); } else $('txt').blur();
  if (state) { call('regarder', talk && shown ? place() : ''); state = get('etat').moteur || state; unreadBefore = Math.min(unreadBefore, state.privates.reduce((n, p) => n + p.unread, 0)); }
  $('main').scrollTop = 0;
  if (v === 'tree' && state) drawTree();
  if (talk) drawTalk();
  if (v === 'dms' && state) drawPrivates();
  editing = false;
  if (v === 'son' && state) drawSons();
  if (v === 'srv') drawServers();
  if (v === 'set') drawSettings();
  drawHead();
  drawDock();
}

// ---- connexion

function editServer(s = { id: '', nom: '', adresse: '', pseudo: '', retenu: false }) {
  sheet(`<h3>${s.id ? 'Modifier le serveur' : 'Ajouter un serveur'}</h3>
<label class="field">Adresse<input id="f-addr" value="${esc(s.adresse)}" placeholder="vox.exemple.org" autocapitalize="none" autocomplete="off" spellcheck="false" inputmode="url"></label>
<label class="field">Pseudo<input id="f-nick" value="${esc(s.pseudo)}" autocomplete="off" maxlength="32"></label>
<label class="field">Mot de passe${s.retenu ? ' (laisse vide pour garder l\'actuel)' : ' (facultatif)'}<input id="f-pass" type="password" autocomplete="off"></label>
<label class="chk"><input id="f-keep" type="checkbox" checked>Retenir le mot de passe, protégé par Android</label>
<button class="big" data-a="save" data-id="${esc(s.id)}">Se connecter</button>${s.id ? `<button class="big no" data-a="drop" data-id="${esc(s.id)}">Supprimer ce serveur</button>` : ''}`);
}

function connect(request) {
  if (pending?.busy) return;
  pending = { ...request, busy: true };
  sheet('<h3>Connexion…</h3><p>Vérification de l\'identité du serveur.</p>');
  call('connecter', JSON.stringify(request));
}

// Appelée par Android quand la tentative est finie.
window.reponse = r => {
  if (!pending) return;
  pending.busy = false;
  if (r.id) pending.id = r.id;
  if (r.result === 'ok') return refresh();
  if (view === 'srv') drawServers();
  if (r.result === 'unknown') {
    pending.empreinte = r.fingerprint;
    sheet(`<h3>Première connexion</h3><p>Compare cette empreinte avec celle donnée par l'administrateur du serveur.</p><code>${esc(r.fingerprint)}</code><button class="big" data-a="trust">C'est la même, continuer</button><button class="big alt" data-a="shut">Annuler</button>`);
  } else if (r.result === 'changed') {
    pending.empreinte = r.fingerprint;
    sheet(`<h3 class="er">L'identité du serveur a changé</h3><p>Cela arrive si le serveur a été réinstallé, mais quelqu'un peut aussi se faire passer pour lui.</p><small>Empreinte connue</small><code>${esc(r.expected)}</code><small>Empreinte présentée</small><code>${esc(r.fingerprint)}</code><p>Ne continue que si l'administrateur t'a confirmé la nouvelle, autrement que par ce serveur.</p><label class="field">Pour la remplacer, tape REMPLACER<input id="f-word" autocomplete="off" autocapitalize="characters"></label><button class="big no" data-a="replace">Remplacer l'empreinte</button><button class="big alt" data-a="shut">Annuler</button>`);
  } else if (r.result === 'password') {
    sheet(`<h3>Mot de passe du serveur</h3><p>Ce serveur a refusé la connexion : le mot de passe manque ou n'est pas le bon.</p><label class="field">Mot de passe<input id="f-pass" type="password" autocomplete="off"></label><label class="chk"><input id="f-keep" type="checkbox" checked>Le retenir, protégé par Android</label><button class="big" data-a="retry">Se connecter</button>`);
  } else {
    sheet(`<h3>Connexion impossible</h3><p>${esc(r.message)}</p><button class="big" data-a="again">Réessayer</button><button class="big alt" data-a="shut">Fermer</button>`);
  }
};

// ---- fiches

function roomSheet(id) {
  const c = state.channels.find(c => c.id === id);
  if (!c) return;
  if (id === state.channel) return toast('Tu es déjà dans ce salon.');
  const n = c.users.length;
  sheet(`<div><h3 translate="no">${esc(c.name)}</h3><small>${n ? n + (c.max ? ' sur ' + c.max : '') + (n > 1 ? ' personnes' : ' personne') : 'Personne pour le moment'}</small>${c.restricted ? '<small>Réservé à certains rôles</small>' : ''}</div>${n ? `<div class="ppl">${c.users.map(u => `<span translate="no">${avatar(u.nick, u.avatar)}${esc(u.nick)}</span>`).join('')}</div>` : ''}${c.password ? '<label class="field">Mot de passe du salon<input id="f-room" type="password" autocomplete="off"></label>' : ''}<button class="big go" data-a="join" data-id="${id}">${icon('spk')}Rejoindre le salon</button>${whisperButton('c:' + id, 'Chuchoter à ce salon')}${here() ? `<p class="nb">Tu quitteras « ${esc(here().name)} ».</p>` : ''}`);
}

// Le droit de chuchoter dépend du rôle : sans lui, on l'explique plutôt que de cacher le bouton.
const whisperButton = (key, label) => `<button class="big wi" data-a="whisperTo" data-key="${esc(key)}">${icon('whis')}${label}</button>`;
const mayWhisper = () => state.whisper?.can || void sheet('<h3>Chuchoter</h3><p>Ton rôle sur ce serveur ne permet pas de chuchoter. Un administrateur peut te donner ce droit.</p><button class="big" data-a="shut">D\'accord</button>');

function pickSheet() {
  const row = (key, name, lead) => `<button class="pk" role="checkbox" aria-checked="${picked.includes(key)}" data-a="tick" data-key="${esc(key)}">${lead}<span class="g" translate="no">${esc(name)}</span><span class="bx">${icon('check', 16)}</span></button>`;
  const sign = i => `<span class="av" style="background:var(--strong);color:var(--t2)">${icon(i, 18)}</span>`;
  const part = (title, rows) => rows.length ? `<small>${title}</small>${rows.join('')}` : '';
  sheet(`<h3>Chuchoter à…</h3><div class="pks">${part('Personnes', everyone().filter(u => u.id !== state.me).map(u => row('p:' + u.key, u.nick, avatar(u.nick, u.avatar))))}${part('Salons', state.channels.map(c => row('c:' + c.id, c.name, sign('spk'))))}${part('Rôles', state.whisper.roles.map(r => row(r.key, r.name, sign('person'))))}</div><button id="pk-ok" class="big wi" data-a="whisperSet"></button>`);
  countPicked();
}
const countPicked = () => { $('pk-ok').textContent = picked.length ? `Valider (${picked.length} sur ${state.whisper.max})` : 'Ne plus chuchoter'; };

function userSheet(id) {
  const u = everyone().find(u => u.id === id);
  if (!u) return;
  const me = id === state.me;
  const notes = [u.silenced && 'Réduit au silence par un administrateur', u.deafened ? 'Casque coupé' : u.muted && 'Micro coupé'].filter(Boolean);
  sheet(`<div class="who">${avatar(u.nick, u.avatar)}<div><h3><span translate="no">${esc(u.nick)}</span>${me ? ' <span>(toi)</span>' : ''}</h3>${roleTag(u)}${notes.map(n => `<small>${n}</small>`).join('')}</div></div>${me ? '' : `<div><div class="lab"><label for="vol">Volume pour moi</label><span id="vol-t">${u.volume} %</span></div><input type="range" id="vol" data-id="${id}" min="0" max="200" step="5" value="${u.volume}"></div><button class="big" data-a="dm" data-key="${esc(u.key)}">${icon('mail')}Message privé</button>${whisperButton('p:' + u.key, 'Chuchoter')}<div class="two"><button class="big alt" data-a="vol100" data-id="${id}">Remettre à 100 %</button><button class="big alt" data-a="cut" data-id="${id}" data-on="${!u.cut}">${icon(u.cut ? 'spk' : 'off')}${u.cut ? 'Réentendre' : 'Couper'}</button></div>`}`);
}

function lockHelp() {
  sheet(`<h3>Parler écran verrouillé</h3><p>Avec « Maintenir pour parler », touche la notification de Riftcom : un grand bouton s'ouvre sans déverrouiller. « Parler » et « Arrêter », dans la notification, font la même chose en deux appuis.</p><p><b>Aucune notification ?</b> Autorise Riftcom sur l'écran verrouillé.</p><button class="big alt" data-a="android" data-v="notifications">Ouvrir les notifications</button><p><b>Il faut déverrouiller ?</b> Sur Xiaomi et Redmi : « Autres autorisations », puis l'affichage sur l'écran de verrouillage.</p><button class="big alt" data-a="android" data-v="application">Ouvrir la page de l'application</button>`);
}

// ---- gestes

const actions = {
  shut, go: d => go(d.v), back: () => go(home()),
  dm: d => openPrivate(d.key),
  forget: () => sheet(`<h3>Effacer cette conversation ?</h3><p>Elle disparaît de ce téléphone. ${esc(partner().nick)} garde la sienne jusqu'à sa déconnexion.</p><button class="big no" data-a="forget2">Effacer</button><button class="big alt" data-a="shut">Garder</button>`),
  forget2: () => { shut(); call('oublier', peer); drafts[peer] = ''; $('txt').value = ''; go('dms'); },
  room: d => roomSheet(+d.id), user: d => userSheet(+d.id),
  join: d => { const p = $('f-room')?.value || ''; shut(); call('salon', +d.id, p); },
  mic: () => { if (!state.ptt || isCut()) { call('micro'); refresh(); } },
  deaf: () => { call('casque'); refresh(); },
  out: () => sheet('<h3>Écouter sur</h3>' + get('sorties').map(o => `<button class="big ${o.choisie ? '' : 'alt'}" data-a="pick" data-id="${o.id}">${icon({ haut: 'spk', ecouteur: 'ear', filaire: 'head' }[o.genre] || 'bt')}${esc(o.nom)}</button>`).join('')),
  pick: d => { call('choisirSortie', +d.id); shut(); },
  exit: () => sheet(`<h3>Quitter ${esc(state.name || state.server)} ?</h3><button class="big no" data-a="leave">Se déconnecter</button><button class="big alt" data-a="shut">Rester</button>`),
  leave: () => { shut(); call('quitter'); },
  whisperTo: d => { if (!mayWhisper()) return; shut(); call('destinataires', JSON.stringify([d.key])); refresh(); },
  pickWhisper: () => { picked = state.whisper.to.map(t => t.key); pickSheet(); },
  tick: d => {
    if (picked.includes(d.key)) picked = picked.filter(k => k !== d.key);
    else if (picked.length < state.whisper.max) picked.push(d.key);
    else return toast(`${state.whisper.max} destinataires au plus.`);
    for (const b of $('sheet').querySelectorAll('.pk')) b.setAttribute('aria-checked', picked.includes(b.dataset.key));
    countPicked();
  },
  whisperSet: () => { shut(); call('destinataires', JSON.stringify(picked)); refresh(); },
  closeWhisper: () => { call('fermerChuchotement'); refresh(); },
  vol100: d => { call('volume', +d.id, 100); refresh(); userSheet(+d.id); },
  cut: d => { call('couperPersonne', +d.id, d.on === 'true'); refresh(); userSheet(+d.id); },
  ptt: d => { call('modeMaintenir', d.v === 'true'); drawSettings(); refresh(); },
  toggle: d => { call({ bruit: 'reductionBruit', banniere: 'montrerBanniere', fidele: 'sonFidele' }[d.k], !get('reglages')[d.k]); apparence(); },
  theme: d => { call('choisirTheme', d.v); apparence(); },
  langs: () => { const now = get('reglages').langue; sheet('<h3>Langue</h3>' + ['auto', ...OVi18n.langs().map(l => l.code)].map(c => `<button class="big ${c === now ? '' : 'alt'}" data-a="lang" data-v="${c}">${langName(c)}</button>`).join('')); },
  lang: d => { call('choisirLangue', d.v); shut(); apparence(); },
  avatar: () => call('monAvatar') ? sheet('<h3>Mon avatar</h3><button class="big" data-a="pickAvatar">Choisir une autre image</button><button class="big no" data-a="dropAvatar">Retirer mon avatar</button>') : call('choisirAvatar'),
  pickAvatar: () => { shut(); call('choisirAvatar'); },
  cropWhole: () => crop.showWhole(),
  cropOk: async () => {
    let error;
    try { error = call('garderAvatar', await crop.save([256, 192, 128, 96], 48 * 1024)); } catch { error = 'Image illisible.'; }
    shut();
    avatarChange(error);
  },
  dropAvatar: () => { shut(); call('retirerAvatar'); drawSettings(); },
  link: () => state.link && sheet(`<h3>Ouvrir cette page ?</h3><p>Le serveur propose ce lien. Il s'ouvre dans ton navigateur.</p><code translate="no">${esc(state.link)}</code><button class="big" data-a="openLink">Ouvrir</button><button class="big alt" data-a="shut">Annuler</button>`),
  openLink: () => { shut(); call('ouvrirLien', state.link); },
  update: () => sheet(`<h3>Mise à jour disponible</h3><p><b>Version ${esc(get('maj').version)}</b></p><p>Android peut demander de confirmer et, la première fois, d'autoriser Riftcom à installer des applications. Riftcom se ferme ensuite : une notification te propose de le rouvrir.</p>${state ? '<p>Tu seras déconnecté pendant l\'installation.</p>' : ''}<button class="big" data-a="install">Télécharger et installer</button><button class="big alt" data-a="shut">Plus tard</button>`),
  install: () => { sheet('<h3>Téléchargement…</h3><p><b id="dl">0 %</b></p><button class="big alt" data-a="shut">Continuer en arrière-plan</button>'); call('installerMaj'); },
  checkUpdate: () => { askedUpdate = true; call('chercherMaj'); },
  notifyUpdate: () => { call('prevenirMaj', !get('maj').prevenir); drawSettings(); },
  lockhelp: lockHelp, android: d => call('ouvrirReglages', d.v),
  log: () => sheet(`<h3>Journal</h3><pre translate="no">${esc(Pont.journal() || 'Rien pour le moment.')}</pre><button class="big alt" data-a="copy">Copier</button>`),
  copy: () => { call('copierJournal'); shut(); toast('Journal copié.'); },
  more: d => editServer(get('serveurs').find(s => s.id === d.id)), edit: () => editServer(),
  open: d => {
    const s = get('serveurs').find(s => s.id === d.id);
    if (!state) return connect({ id: d.id });
    if (s.adresse === state.server) return go('tree');
    sheet(`<h3>Rejoindre ${esc(s.nom || s.adresse)} ?</h3><p>Tu seras déconnecté de ${esc(state.name || state.server)}.</p><button class="big go" data-a="switch" data-id="${esc(d.id)}">Changer de serveur</button><button class="big alt" data-a="shut">Rester</button>`);
  },
  switch: d => connect({ id: d.id }),
  save: d => {
    const [adresse, pseudo] = ['f-addr', 'f-nick'].map(i => $(i).value.trim());
    const motDePasse = $('f-pass').value;
    if (!adresse || !pseudo) return toast('Indique une adresse et un pseudo.');
    connect({ id: d.id, adresse, pseudo, motDePasse, retenir: $('f-keep').checked });
  },
  drop: d => sheet(`<h3>Supprimer ce serveur ?</h3><p>Son adresse et son mot de passe seront oubliés sur ce téléphone.</p><button class="big no" data-a="drop2" data-id="${esc(d.id)}">Supprimer</button><button class="big alt" data-a="shut">Garder</button>`),
  drop2: d => { call('supprimer', d.id); shut(); drawServers(); },
  trust: () => connect(pending), again: () => connect(pending),
  retry: () => connect({ ...pending, motDePasse: $('f-pass').value, retenir: $('f-keep').checked }),
  ...soundActions,
  replace: () => {
    // Le mot à taper est celui affiché, dans la langue de l'interface ; le moteur, lui, attend toujours le même.
    if ($('f-word').value.trim().toUpperCase() !== OVi18n.t('REMPLACER')) return toast('Tape REMPLACER pour confirmer.');
    connect({ ...pending, mot: 'REMPLACER' });
  },
};

document.addEventListener('click', e => {
  const key = e.target.closest('#toast') && $('toast').dataset.key;
  if (!e.target.closest('#wh')) $('toast').hidden = true; // la barre a pu dire pourquoi elle ne chuchote pas
  if (key && state) return openPrivate(key);
  if (e.target.id === 'veil' && $('dests')) return padSheet();
  if (e.target.id === 'veil') { if (!pending?.busy) shut(); return; }
  const b = e.target.closest('[data-a]');
  if (b) actions[b.dataset.a](b.dataset);
});
document.addEventListener('keydown', e => {
  if (e.key === 'Enter' && e.target.id === 'txt' && !e.shiftKey && !e.isComposing) { e.preventDefault(); return send(); }
  if (e.key !== 'Enter' || e.target.tagName !== 'INPUT') return;
  if (e.target.id === 'pname') return e.target.blur();
  if (e.target.id !== 'f-word') $('sheet').querySelector('.big')?.click();
});
document.addEventListener('submit', e => { e.preventDefault(); send(); });
// Garde le clavier ouvert en touchant « Envoyer ».
$('go').addEventListener('pointerdown', e => e.preventDefault());
$('go').innerHTML = icon('send');
let tallest = innerHeight;
addEventListener('resize', () => {
  tallest = Math.max(tallest, innerHeight);
  const box = $('main'), talk = view === 'chat' || view === 'dm';
  document.body.classList.toggle('kbd', innerHeight < tallest * 0.75);
  if (talk) box.scrollTop = box.scrollHeight;
});
document.addEventListener('input', e => {
  if (e.target.id === 'txt') fitInput();
  if (e.target.id !== 'vol') return;
  $('vol-t').textContent = e.target.value + ' %';
  call('volume', +e.target.dataset.id, +e.target.value);
});

function hold(on) {
  if (on === holding || (on && (!state?.ptt || isCut()))) return;
  holding = on;
  call('maintenir', on);
  refresh();
}
function whisper(on) {
  if (on === whispering) return;
  if (on) {
    if (isCut()) return toast('Ton micro est coupé : personne ne t\'entendrait.');
    if (everyone().find(u => u.id === state.me)?.silenced) return toast('Un administrateur t\'a réduit au silence.');
    if (!state.whisper?.slot || state.status !== 'online') return;
  }
  whispering = on;
  // Le numéro affiché, pas « le dernier » : la phrase part vers le nom que l'on a sous le doigt.
  call('chuchoter', on ? state.whisper.slot : 0);
  refresh();
}
document.addEventListener('pointerdown', e => {
  if (e.target.closest('#mic')) hold(true);
  if (e.target.closest('#wh')) whisper(true);
});
for (const t of ['pointerup', 'pointercancel']) document.addEventListener(t, () => { hold(false); whisper(false); });
document.addEventListener('contextmenu', e => { if (!e.target.closest('input,textarea,.msg p,.wel p')) e.preventDefault(); });

// Appelées par Android : écran visible ou non, et bouton Retour (vrai : traité ici).
window.visible = on => {
  clearInterval(timer);
  shown = on;
  if (!on) {
    hold(false);
    whisper(false);
    if (state) call('regarder', ''); // écran éteint : ce qui arrive n'est pas lu
    return;
  }
  refresh();
  if (state && (view === 'chat' || view === 'dm')) call('regarder', place());
  if (view === 'srv') drawServers();
  timer = setInterval(refresh, 200);
};
// Depuis une notification de message privé.
window.ouvrirConversation = key => { refresh(); if (state) openPrivate(key); };
const home = () => view === 'dm' ? 'dms' : state ? 'tree' : 'srv';
window.retour = () => {
  if ($('dests')) { padSheet(); return true; }
  if (!$('sheet').hidden) { if (!pending?.busy) shut(); return true; }
  if (editing) { soundActions.editSounds(); return true; }
  if (view === home()) return false;
  go(home());
  return true;
};
readBoard();
apparence();
