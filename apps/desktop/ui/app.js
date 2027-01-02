// Interface Riftcom : affichage uniquement. Toute la logique (réseau, chiffrement, audio) est dans le moteur Rust ;
// cette page reçoit des événements « riftcom » et envoie des commandes.
(() => {
  'use strict';

  const T = window.__TAURI__;
  const invoke = (cmd, args) => T.core.invoke(cmd, args);
  const $ = (id) => document.getElementById(id);

  // Tout texte venant d'un autre utilisateur (pseudo, salon, message) passe par `esc` avant d'entrer dans le HTML.
  const ESC = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ESC[c]);

  const emptyState = () => ({
    connected: false, server: '', server_fingerprint: '', me: 0, current_channel: null,
    channels: [], users: [], muted: false, deafened: false, rtt_ms: 0, avg_loss_percent: 0, master_volume: 100,
    groups: [], my_groups: [], permissions: [], my_priority: 0,
  });

  const S = {
    state: emptyState(),
    settings: { nick: '', address: '', input_device: null, output_device: null, vad: 0.01, mic_gain: 100, noise_suppression: true, echo_cancel: false, master_volume: 100, ptt_enabled: false, ptt_key: null, mute_key: null, deafen_key: null, whisper_profiles: [] },
    draftKey: null,           // touche de push-to-talk choisie dans la fenêtre de réglages
    draftMute: null,          // raccourci « micro coupé / rétabli » choisi dans la fenêtre de réglages
    draftDeafen: null,        // raccourci « sourdine » idem
    draftTab: null,           // raccourci « changer d'onglet » idem
    capturing: false,
    status: { phase: 'disconnected', message: '' },
    chat: new Map(),          // salon -> [{kind:'chat'|'system', ...}]
    selected: null,           // session de l'utilisateur affiché dans l'inspecteur
    collapsed: new Set(),
    filter: '',
    mic: { level: 0, speaking: false },
    levels: [],
    trust: null,
    trustQueue: [],          // questions d'empreinte des autres onglets, posées l'une après l'autre
    pendingChannel: null,
    dragVol: false,
    dragMaster: false,
    capturing: false,
    treeSig: '',
    view: 'voice',          // 'voice' (client vocal), 'whisper' (chuchotements) ou 'admin' (Admin Node)
    adminTab: 'channels',
    adminSig: '',
    multi: new Set(),       // sessions sélectionnées (Ctrl + clic) pour une action de groupe
    moveTargets: [],        // sessions à déplacer, pendant le choix du salon
    chanEdit: null,         // salon en cours d'édition : { id (0 = nouveau), parent }
    roleEdit: null,         // rôle en cours d'édition : { name | null }
    whisperSig: '',
    whisperKind: {},        // profil -> type de destinataire choisi dans la ligne « ajouter »
    saveChain: Promise.resolve(), // les modifications de profils sont enregistrées l'une après l'autre
    ctx: null,              // menu contextuel ouvert : { type, id, whisperOnly }
    captureTarget: null,    // null = touche de push-to-talk ; nombre = profil de chuchotement ; 'mute' / 'deafen' = raccourcis
    rolesSig: '',
    prompt: null,
    chatSig: '',
    // Messages privés : uniquement en mémoire, le temps de la session (rien n'est enregistré, ni ici ni sur le serveur).
    dms: new Map(),          // identifiant de la personne -> { key, nick, items: [{ mine, text, at }], unread }
    tab: 'channel',          // 'channel' ou identifiant d'une conversation privée
    dmFp: '',                // serveur auquel ces conversations appartiennent
    lastFp: '',
  };

  // ------------------------------------------------------------------ utilitaires

  const PALETTE = [
    'from-emerald-500 to-teal-600', 'from-violet-500 to-purple-600', 'from-blue-500 to-indigo-600',
    'from-orange-500 to-amber-600', 'from-rose-500 to-pink-600', 'from-cyan-500 to-cyan-700',
    'from-fuchsia-500 to-purple-600', 'from-lime-500 to-green-600',
  ];
  function colorOf(nick) {
    let h = 0;
    for (const ch of String(nick)) h = (h * 31 + ch.codePointAt(0)) >>> 0;
    return PALETTE[h % PALETTE.length];
  }
  const initial = (nick) => (Array.from(String(nick))[0] || '?').toUpperCase();
  const fmtTime = (at) => new Date(at * 1000).toLocaleTimeString(OVi18n.locale(), { hour: '2-digit', minute: '2-digit' });
  const byNick = (a, b) => a.nick.toLowerCase().localeCompare(b.nick.toLowerCase());
  const me = () => S.state.users.find((u) => u.session === S.state.me);
  const selectedUser = () => S.state.users.find((u) => u.session === S.selected) || me();
  const channelById = (id) => S.state.channels.find((c) => c.id === id);
  // Couleurs et noms de rôles viennent du serveur : on n'accepte qu'une vraie couleur « #rrggbb ».
  const safeColor = (c) => (/^#[0-9a-fA-F]{6}$/.test(c) ? c : '#94a3b8');
  // Lisibilité : une couleur de rôle choisie par un admin peut être presque noire ou presque blanche, donc invisible sur le fond
  // du thème courant. Pour écrire du TEXTE on l'éclaircit (fond sombre) ou on l'assombrit (fond clair) jusqu'à un contraste
  // suffisant ; la teinte d'origine reste utilisée pour les pastilles et les fonds.
  const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const rgbHex = (a) => '#' + a.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');
  const relLum = (a) => {
    const [r, g, b] = a.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (a, b) => { const x = relLum(a); const y = relLum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const MIN_CONTRAST = 4.5;
  // Fonds sur lesquels les noms de rôle s'affichent : lus dans les variables du thème courant.
  function themeBackgrounds() {
    if (!S.themeBg) {
      const cs = getComputedStyle(document.documentElement);
      const list = ['bg-base', 'bg-surface', 'bg-elevated']
        .map((n) => cs.getPropertyValue('--' + n).trim().split(/\s+/).map(Number))
        .filter((a) => a.length === 3 && a.every((v) => Number.isFinite(v)));
      S.themeBg = list.length ? list : [[15, 17, 23], [22, 25, 34]];
    }
    return S.themeBg;
  }
  function readableColor(c) {
    const col = safeColor(c).toLowerCase();
    S.readable = S.readable || new Map();
    if (S.readable.has(col)) return S.readable.get(col);
    const rgb = hexRgb(col);
    const bgs = themeBackgrounds();
    const worst = (x) => Math.min(...bgs.map((b) => contrast(x, b)));
    let out = col;
    if (worst(rgb) < MIN_CONTRAST) {
      // Fond sombre : on tire la couleur vers le blanc ; fond clair : vers le noir.
      const dark = bgs.reduce((acc, b) => acc + relLum(b), 0) / bgs.length < 0.4;
      const target = dark ? [255, 255, 255] : [0, 0, 0];
      let best = rgb;
      for (let t = 0.05; t <= 1.001; t += 0.05) {
        best = rgb.map((v, i) => v + (target[i] - v) * t);
        if (worst(best) >= MIN_CONTRAST) break;
      }
      out = rgbHex(best);
    }
    S.readable.set(col, out);
    return out;
  }
  // Texte posé SUR un fond de la couleur du rôle (pastille pleine) : noir ou blanc, selon la clarté du fond.
  const inkOn = (c) => (relLum(hexRgb(safeColor(c))) > 0.4 ? '#0f1117' : '#ffffff');
  // Une couleur du thème courant (variable CSS « R G B ») en rgba(), pour le dessin sur canvas.
  function cssColor(name, alpha) {
    const v = getComputedStyle(document.documentElement).getPropertyValue('--' + name).trim().split(/\s+/).map(Number);
    return v.length === 3 && v.every((x) => Number.isFinite(x)) ? `rgba(${v[0]},${v[1]},${v[2]},${alpha})` : (name === 'err' ? `rgba(244,63,94,${alpha})` : `rgba(56,189,248,${alpha})`);
  }
  const groupByName = (name) => S.state.groups.find((g) => g.name === name);
  const userGroups = (u) => (u.groups || []).map(groupByName).filter(Boolean).sort((a, b) => b.priority - a.priority);
  const topRole = (u) => userGroups(u)[0] || null;
  const userPriority = (u) => (topRole(u) ? topRole(u).priority : 0);
  const can = (permission) => S.state.permissions.includes(permission);
  // ---- avatars : l'image est demandée au moteur une seule fois par empreinte, puis gardée ici
  const AVATAR_MAX = 48 * 1024;
  S.avatarVer = 0; // change à chaque image reçue : force le redessin des listes
  S.avatars = new Map(); // empreinte -> URL « data: » (null : pas encore là, on attend l'événement du moteur)
  function avatarUrl(hash) {
    if (!hash) return '';
    const v = S.avatars.get(hash);
    if (v) return v;
    if (v === undefined) {
      S.avatars.set(hash, null);
      invoke('avatar_data', { hash }).then((url) => { if (url) { S.avatars.set(hash, url); S.avatarVer++; render(); renderServerTabs(); } }).catch(() => {});
    }
    return '';
  }
  // Pastille d'un utilisateur : son avatar s'il en a un (et qu'il est arrivé), sinon l'initiale sur fond de couleur.
  function avatarBox(nick, hash, cls, textCls, style = '') {
    const url = avatarUrl(hash);
    if (style) style = ` style="${style}"`;
    if (url) return `<div${style} class="${cls} overflow-hidden bg-bg-base shrink-0"><img src="${url}" alt="" draggable="false" class="w-full h-full object-cover"></div>`;
    return `<div${style} class="${cls} bg-gradient-to-br ${colorOf(nick)} flex items-center justify-center ${textCls} text-on-accent shrink-0">${esc(initial(nick))}</div>`;
  }
  // Icône d'un serveur : son image, sinon l'initiale de son nom.
  const iconUrl = (st) => (st.server_profile ? avatarUrl(st.server_profile.icon) : '');
  const serverPic = (name, hash) => avatarBox(name, hash, 'srv-pic-box', 'text-sm');
  const avatarOf = (session) => { const u = S.state.users.find((x) => x.session === session); return u ? u.avatar : ''; };

  const roleBadge = (g, extra = '') => `<span class="text-[9px] font-semibold px-1.5 py-0.5 rounded ${extra}" style="color:${readableColor(g.color)};background:${safeColor(g.color)}22;border:1px solid ${readableColor(g.color)}66" translate="no">${esc(g.display)}</span>`;
  const errToast = (e) => toast('Erreur', String(e), 'error');

  const KEY_NAMES = {
    LControl: 'Ctrl gauche', RControl: 'Ctrl droit', LShift: 'Maj gauche', RShift: 'Maj droite', LAlt: 'Alt gauche', RAlt: 'Alt droit',
    Space: 'Espace', CapsLock: 'Verr. Maj', Tab: 'Tab', Enter: 'Entrée', Backspace: 'Retour arrière', Grave: '²',
    Mouse3: 'Souris 3 (molette)', Mouse4: 'Souris 4', Mouse5: 'Souris 5',
  };
  // Inscription réelle des touches sur le clavier de l'utilisateur (« Key1 » est « & » en AZERTY), fournie par le système.
  let layoutLabels = {};
  function oneKeyLabel(k) {
    if (KEY_NAMES[k] && !layoutLabels[k]) return KEY_NAMES[k];
    if (layoutLabels[k]) return layoutLabels[k];
    const m = /^Key(\d)$/.exec(k);
    return m ? m[1] : k;
  }
  // Une touche ou une combinaison (« LControl+V » s'affiche « Ctrl gauche + V »).
  function keyLabel(k) {
    if (!k) return 'Aucune touche';
    return String(k).split('+').map(oneKeyLabel).join(' + ');
  }

  function toast(title, message, type = 'info') {
    const colors = { info: 'border-sky-500/40 text-sky-300', success: 'border-emerald-500/40 text-emerald-300', error: 'border-rose-500/40 text-rose-300' };
    const el = document.createElement('div');
    el.className = `toast-enter pointer-events-auto max-w-sm bg-bg-elevated border ${colors[type] || colors.info} rounded-xl px-4 py-3 shadow-xl`;
    el.innerHTML = `<div class="text-xs font-semibold">${esc(title)}</div><div class="text-xs text-slate-300 mt-0.5">${esc(message)}</div>`;
    $('toasts').appendChild(el);
    setTimeout(() => {
      el.classList.remove('toast-enter');
      el.classList.add('toast-exit');
      setTimeout(() => el.remove(), 250);
    }, 4500);
  }

  // ------------------------------------------------------------------ onglets (un par connexion)
  // `S` porte l'onglet affiché ; les autres attendent dans `slots`. Changer d'onglet échange ces champs, le reste du code ne voit rien.

  const TAB_FIELDS = ['state', 'status', 'chat', 'selected', 'collapsed', 'dms', 'tab', 'dmFp', 'lastFp', 'multi', 'anchor'];
  const blankTab = () => ({
    state: emptyState(), status: { phase: 'disconnected', message: '' }, chat: new Map(), selected: null, collapsed: new Set(),
    dms: new Map(), tab: 'channel', dmFp: '', lastFp: '', multi: new Set(), anchor: null, draft: '', unread: false,
  });
  S.cur = 0;                       // onglet affiché
  S.active = 0;                    // onglet où parle le micro
  const MAX_TABS = 8;              // même limite que le moteur (`TABS`)
  S.order = [0];                   // onglets ouverts, dans l'ordre affiché
  S.slots = Array.from({ length: MAX_TABS }, (_, i) => (i ? blankTab() : null));
  const slot = (i) => (i === S.cur ? S : S.slots[i]);
  const others = () => S.order.filter((i) => i !== S.cur).map((i) => S.slots[i]);
  const isIdle = (t) => !t.state.connected && t.status.phase === 'disconnected';
  const isLive = (t) => t.state.connected || t.status.phase === 'reconnecting';

  function tabName(i) {
    const t = slot(i);
    if (!isLive(t)) return t.status.phase === 'connecting' ? OVi18n.t('Connexion…') : OVi18n.t('Nouvel onglet');
    return serverName(t.state.server, t.state.server_profile);
  }

  // Nom affiché : celui que la personne a choisi dans le Server Hub, sinon celui du serveur, sinon l'adresse.
  S.known = {}; // serveurs déjà visités : adresse en minuscules -> { name, icon }
  function serverName(address, profile) {
    const key = (address || '').toLowerCase();
    const saved = (S.settings.servers || []).find((v) => v.address.toLowerCase() === key);
    if (saved && saved.name.toLowerCase() !== key) return saved.name;
    return (profile || S.known[key] || {}).name || address;
  }
  async function loadKnown() {
    const known = (await invoke('known_servers').catch(() => null)) || {};
    if (JSON.stringify(known) === JSON.stringify(S.known)) return;
    S.known = known;
    renderServerTabs();
    renderHub();
  }

  /** `byEngine` : c'est le raccourci clavier, le micro est déjà passé à cet onglet. */
  function showTab(i, byEngine) {
    if (i === S.cur || !S.order.includes(i)) return;
    // Tout ce qui est ouvert vise l'ancien onglet : le fermer évite d'agir sur le mauvais serveur.
    closeCtx();
    for (const id of ['modal-chan', 'modal-role', 'modal-move', 'modal-prompt', 'modal-password', 'modal-welcome']) $(id).classList.add('hidden');
    endCrop(false);
    S.prompt = S.pendingChannel = S.chanEdit = S.roleEdit = null;
    S.moveTargets = [];
    const out = { draft: $('chat-input').value, unread: false };
    for (const f of TAB_FIELDS) out[f] = S[f];
    const t = S.slots[i];
    for (const f of TAB_FIELDS) S[f] = t[f];
    S.slots[S.cur] = out;
    S.slots[i] = null;
    S.cur = i;
    $('chat-input').value = t.draft;
    $('channel-search').value = S.filter = '';
    $('in-password').value = $('in-token').value = '';
    S.treeSig = S.chatSig = S.rolesSig = S.adminSig = S.whisperSig = S.hubSig = S.welcomeKey = '';
    S.welcomeDirty = false;
    S.welcomeSaving = null;
    resetServerDraft();
    S.dragVol = false;
    S.levels = [];
    S.mic = { level: 0, speaking: false };
    if (isLive(S)) S.active = i;
    if (S.view === 'hub' && !byEngine) S.view = 'voice';
    invoke('select_tab', { tab: i }).catch(errToast);
    renderConnect();
    renderReconnect();
    render();
    renderTabs();
    renderServerTabs();
  }

  /** Ouvre l'onglet libre ; `false` s'il n'y en a plus. */
  function openServerTab() {
    if (isIdle(S)) { S.view = 'voice'; render(); $('in-address').focus(); return true; } // celui-ci n'est pas connecté : autant s'en servir
    let i = S.order.find((x) => x !== S.cur && isIdle(S.slots[x]));
    if (i === undefined) {
      i = S.slots.findIndex((_, x) => !S.order.includes(x));
      if (i < 0) return false;
      S.order.push(i);
      S.slots[i] = blankTab();
    }
    S.view = 'voice';
    showTab(i);
    $('in-address').value = '';
    $('in-nick').value = S.settings.nick || '';
    $('in-address').focus();
    return true;
  }

  function closeServerTab(i) {
    const at = S.order.indexOf(i);
    if (at < 0 || S.order.length < 2) return;
    invoke('disconnect_tab', { tab: i }).catch(errToast);
    if (i === S.cur) showTab(S.order[at + 1] ?? S.order[at - 1]);
    S.order.splice(at, 1);
    S.slots[i] = blankTab();
    renderServerTabs();
    renderHub(true);
  }

  // Deux connexions au plus par serveur, et la deuxième seulement si un rôle l'autorise là-bas.
  const onServer = (fp) => S.order.filter((i) => slot(i).state.connected && slot(i).state.server_fingerprint === fp);
  const mayTwin = (i) => {
    const st = slot(i).state;
    return st.connected && st.permissions.includes('double_connection') && onServer(st.server_fingerprint).length === 1;
  };
  const tabFree = () => S.order.length < MAX_TABS || S.order.some((i) => isIdle(slot(i)));
  function connectTwin(source) {
    if (!isIdle(S) && !openServerTab()) return;
    S.view = 'voice';
    render();
    invoke('connect_twin', { source }).catch(errToast);
  }

  const MIC_ON = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M19 11a7 7 0 01-14 0m7 7v4m0 0H8m4 0h4m-4-8a3 3 0 01-3-3V5a3 3 0 116 0v6a3 3 0 01-3 3z"/></svg>';

  /** Cet onglet est dans le même salon que celui affiché : tout y est déjà vu et entendu. */
  const samePlace = (t) => S.state.connected && t.state.server_fingerprint === S.state.server_fingerprint && t.state.current_channel === S.state.current_channel;

  function renderServerTabs() {
    const many = S.order.length > 1;
    $('srv-tabs').classList.toggle('hidden', !many);
    $('srv-tabs').classList.toggle('many', S.order.length > 3);
    $('srv-tab-new').classList.toggle('hidden', many);
    $('srv-tab-add').disabled = !tabFree();
    $('srv-tab-add').title = tabFree() ? 'Ouvrir une autre connexion dans un nouvel onglet' : 'Nombre maximal d\'onglets atteint : ferme-en un pour en ouvrir un autre';
    // Écran de connexion : les serveurs déjà ouverts où une deuxième connexion est permise.
    const twins = S.state.connected ? [] : S.order.filter((i) => i !== S.cur && mayTwin(i));
    const twinHtml = twins.map((i) => `<button type="button" data-action="srv-twin" data-i="${i}" ${S.status.phase === 'connecting' ? 'disabled' : ''} class="w-full py-2 rounded-lg bg-bg-elevated hover:bg-bg-hover border border-border-subtle text-xs text-slate-200 transition-colors truncate" title="Ouvre une deuxième connexion à ce serveur, avec les mêmes informations" translate="no">${esc(OVi18n.t('Deuxième connexion à « {0} »').replace('{0}', tabName(i)))}</button>`).join('');
    $('twin-list').classList.toggle('hidden', !twins.length);
    if (twinHtml !== S.twinSig) { S.twinSig = twinHtml; $('twin-list').innerHTML = twinHtml; }
    if (!many) { S.srvSig = ''; return; }
    if (document.activeElement !== $('other-vol')) $('other-vol').value = S.settings.other_tab_volume ?? 60;
    const html = S.order.map((i) => {
      const t = slot(i), st = t.state, on = i === S.cur, live = isLive(t);
      const ch = st.connected ? st.channels.find((c) => c.id === st.current_channel) : null;
      // Onglets serrés et même serveur deux fois : le salon d'abord, sinon les deux noms coupés se ressemblent.
      const parts = ch ? [tabName(i), ch.name] : [tabName(i)];
      const label = (S.order.length > 3 && ch && onServer(st.server_fingerprint).length > 1 ? parts.reverse() : parts).join(' · ');
      // Témoins de l'onglet en retrait : on y parle, on m'y chuchote, on m'y a écrit.
      let sign = '';
      if (!on && st.connected) {
        const talk = st.users.filter((u) => u.speaking && u.session !== st.me && !u.local_muted);
        if (talk.some((u) => u.whisper)) sign = `<span class="inline-flex shrink-0 text-violet-300" title="On te chuchote dans cet onglet"><svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24">${SPEAKER}</svg></span>`;
        else if (talk.length && !samePlace(t)) sign = `<span class="inline-flex shrink-0 text-emerald-400" title="Quelqu'un parle dans cet onglet"><svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24">${SPEAKER}</svg></span>`;
      }
      const unread = !on && (t.unread || (t.dms !== S.dms && [...t.dms.values()].some((c) => c.unread)));
      // Micro et casque se coupent onglet par onglet : l'état se voit partout. Casque coupé, le micro l'est toujours aussi.
      const mic = !live ? '' : st.muted || st.deafened
        ? `<span class="srv-mic-off ${st.deafened ? 'deaf' : ''} inline-flex shrink-0" title="Micro coupé dans cet onglet">${MIC_OFF}</span>${st.deafened ? `<span class="inline-flex shrink-0" title="Casque coupé dans cet onglet : tu n'entends plus ce serveur">${HEADSET_OFF}</span>` : ''}`
        : i === S.active ? `<span class="inline-flex shrink-0 text-emerald-400" title="Ton micro parle dans cet onglet">${MIC_ON}</span>` : '';
      const dot = t.status.phase === 'reconnecting' || t.status.phase === 'connecting' ? 'bg-amber-400 animate-pulse' : st.connected ? 'bg-emerald-400' : 'bg-slate-500';
      return `<div data-sort="${i}" class="srv-tab ${on ? 'on bg-bg-elevated' : 'hover:bg-bg-elevated'}">
        <button type="button" role="tab" aria-selected="${on}" data-action="srv-tab" data-i="${i}" class="srv-tab-main text-xs font-medium ${on ? 'text-ink' : 'text-slate-400'}">
          <span class="w-1.5 h-1.5 rounded-full shrink-0 ${dot}"></span>${iconUrl(st) ? `<img src="${iconUrl(st)}" alt="" draggable="false" class="srv-pic">` : ''}${mic}
          <span class="truncate" translate="no" title="${esc(label)}">${esc(label)}</span>${sign}
          ${unread ? '<span class="w-2 h-2 rounded-full bg-sky-400 shrink-0" title="Nouveau message dans cet onglet"></span>' : ''}
        </button>
        <button type="button" data-action="srv-close" data-i="${i}" class="srv-tab-close text-slate-500 hover:text-rose-400" title="${live ? 'Se déconnecter et fermer cet onglet' : 'Fermer cet onglet'}">×</button>
      </div>`;
    }).join('');
    if (S.sorting || html === S.srvSig) return; // sinon un clic pourrait être perdu pendant une mise à jour
    S.srvSig = html;
    $('srv-tab-list').innerHTML = html;
  }

  /** Événement de l'onglet en retrait : on met à jour ses données sans toucher à l'affichage. Renvoie `false` s'il ne lui est pas propre. */
  function onBackTab(i, ev) {
    const t = S.slots[i], d = ev.data;
    const push = (channel, item) => {
      if (channel === null || channel === undefined) return;
      const list = t.chat.get(channel) || [];
      list.push(item);
      if (list.length > 500) list.shift();
      t.chat.set(channel, list);
    };
    switch (ev.type) {
      case 'state': adoptState(t, d); if (!d.connected) t.selected = null; break;
      case 'status':
        t.status = d;
        if (d.phase === 'connecting' || d.phase === 'disconnected') { t.chat = new Map(); t.dms = new Map(); t.dmFp = ''; t.tab = 'channel'; }
        if (d.phase === 'disconnected' && d.message !== 'Déconnecté.' && S.order.includes(i)) toast(tabName(i), d.message, 'error');
        break;
      case 'chat': push(d.channel, { kind: 'chat', ...d }); if (d.channel === t.state.current_channel && !samePlace(t)) t.unread = true; break;
      case 'system': push(d.channel, { kind: 'system', text: d.text, at: d.at }); break;
      case 'welcome': if (d.popup) return false; push(d.channel, { kind: 'welcome', text: d.text, at: d.at }); break;
      case 'private':
        if (t.dms === S.dms) return false; // même serveur : même conversation, déjà à l'écran
        receiveDm(t, d);
        t.dms.get(dmKey(d)).unread += 1;
        toastDm(d);
        break;
      case 'notice': toast(tabName(i), d, 'info'); break;
      case 'mic': warnClipping(d); break;
      default: return false;
    }
    renderServerTabs();
    return true;
  }

  // ------------------------------------------------------------------ événements du moteur

  function onEvent(ev) {
    const tab = ev.tab ?? S.cur;
    if (ev.type === 'tab_switched') { S.active = ev.data; showTab(ev.data, true); renderServerTabs(); return; }
    if (tab !== S.cur && onBackTab(tab, ev)) { if (ev.type === 'state') noteProfiles(); return; }
    onFrontEvent(ev, tab);
    if (ev.type === 'state' || ev.type === 'status') renderServerTabs();
    if (ev.type === 'state') noteProfiles();
  }

  /** Un serveur s'est présenté ou a changé : relire ce que l'application en retient. */
  function noteProfiles() {
    const sig = JSON.stringify(S.order.map((i) => slot(i).state.server_profile || null));
    if (sig !== S.profileSig) { S.profileSig = sig; loadKnown(); }
  }

  function onFrontEvent(ev, tab) {
    switch (ev.type) {
      case 'status': return onStatus(ev.data);
      case 'state': return onState(ev.data);
      case 'chat': return addItem(ev.data.channel, { kind: 'chat', ...ev.data });
      case 'system':
        if (ev.data.channel !== null && ev.data.channel !== undefined) addItem(ev.data.channel, { kind: 'system', text: ev.data.text, at: ev.data.at });
        return;
      case 'notice': return toast('Information', ev.data, 'info');
      case 'welcome': return onWelcome(ev.data);
      case 'sound': return onSound(ev.data);
      case 'token_created': return onTokenCreated(ev.data);
      case 'channels_exported': return onChannelsExported(ev.data);
      case 'channels_imported': return onChannelsImported(ev.data);
      case 'trust': return showTrust({ ...ev.data, tab });
      case 'mic': return onMic(ev.data);
      case 'key_captured': return onKeyCaptured(ev.data);
      case 'private': return onPrivate(ev.data);
      case 'avatar': S.avatars.delete(ev.data); S.avatarVer++; S.hubSig = ''; avatarUrl(ev.data); return;
      case 'settings_changed':
        // Le moteur a reconnu des destinataires ou mis à jour des noms : on relit les réglages (sauf si une modification est en cours).
        return S.saveChain.then(() => invoke('get_settings')).then((cfg) => { S.settings = cfg; S.whisperSig = ''; renderWhisper(); if (document.activeElement !== $('in-nick')) $('in-nick').value = cfg.nick || ''; }).catch(() => {});
    }
  }

  function onStatus(st) {
    S.status = st;
    // Pendant une reconnexion automatique on garde l'écran et l'historique tels quels.
    if (st.phase === 'connecting' || st.phase === 'disconnected') {
      S.chat = new Map();
      clearDms();
      S.chatSig = '';
    }
    if (st.phase === 'connected') S.active = S.cur;
    if (st.phase === 'connected') { $('in-password').value = ''; $('in-token').value = ''; }
    renderConnect();
    renderReconnect();
    render();
  }

  function renderReconnect() {
    const on = S.status.phase === 'reconnecting';
    $('reconnect-banner').classList.toggle('hidden', !on);
    $('reconnect-message').textContent = on ? S.status.message : '';
    renderInput();
  }

  /** Nouvel état d'un onglet, affiché ou non. */
  function adoptState(t, st) {
    t.state = st;
    if (!st.connected || !st.server_fingerprint) return;
    t.lastFp = st.server_fingerprint;
    if (t.dmFp !== st.server_fingerprint) {
      // Autre serveur : ces identifiants n'ont plus de sens. Même serveur qu'un autre onglet : les conversations sont communes.
      const twin = [S, ...others()].find((o) => o !== t && o.dmFp === st.server_fingerprint && o.state.connected);
      t.dms = twin ? twin.dms : new Map();
      t.tab = 'channel';
      t.dmFp = st.server_fingerprint;
    }
    if (t !== S && !st.users.some((u) => u.session === t.selected)) t.selected = st.me;
  }

  function onState(st) {
    const wasConnected = S.state.connected;
    adoptState(S, st);
    if (!st.connected) {
      S.selected = null;
      S.levels = [];
    } else if (!wasConnected || !S.state.users.some((u) => u.session === S.selected)) {
      S.selected = st.me;
    }
    render();
  }

  // ------------------------------------------------------------------ messages privés (session en cours seulement)

  const DM_MAX_ITEMS = 300;
  const dmPeer = (key) => S.state.users.find((u) => u.uid === key && u.session !== S.state.me);

  function clearDms() {
    S.dms = new Map(); // et non « clear » : l'autre onglet peut partager ces conversations
    S.dmFp = '';
    S.tab = 'channel';
    renderTabs();
  }

  function dmConversation(key, nick, t = S) {
    let c = t.dms.get(key);
    if (!c) { c = { key, nick, items: [], unread: 0 }; t.dms.set(key, c); }
    if (nick) c.nick = nick;
    return c;
  }

  const dmKey = (m) => m.uid || `s${m.session}`;
  function receiveDm(t, m) {
    const c = dmConversation(dmKey(m), m.nick, t);
    c.items.push({ mine: false, text: m.text, at: m.at });
    if (c.items.length > DM_MAX_ITEMS) c.items.shift();
    return c;
  }
  const toastDm = (m) => toast(`Message privé de ${m.nick}`, m.text.length > 90 ? `${m.text.slice(0, 90)}…` : m.text, 'info');

  function onPrivate(m) {
    const key = dmKey(m);
    const c = receiveDm(S, m);
    const looking = S.tab === key && S.view === 'voice';
    if (!looking) {
      c.unread += 1;
      toastDm(m);
    }
    renderTabs();
    renderChat();
  }

  function openDm(uid, nick) {
    if (!uid) return;
    dmConversation(uid, nick);
    S.tab = uid;
    S.dms.get(uid).unread = 0;
    if (S.view !== 'voice') S.view = 'voice';
    render();
    const input = $('chat-input');
    if (input && !input.disabled) input.focus();
  }

  function selectTab(tab) {
    if (tab !== 'channel' && !S.dms.has(tab)) tab = 'channel';
    S.tab = tab;
    if (tab !== 'channel') S.dms.get(tab).unread = 0;
    S.chatSig = '';
    renderTabs();
    renderChat();
    renderInput();
    const input = $('chat-input');
    if (input && !input.disabled) input.focus();
  }

  function closeTab(key) {
    S.dms.delete(key);
    if (S.tab === key) S.tab = 'channel';
    S.chatSig = '';
    renderTabs();
    renderChat();
    renderInput();
  }

  function renderTabs() {
    const bar = $('chat-tabs');
    if (!bar) return;
    // Les noms suivent les pseudos actuels des personnes encore connectées.
    for (const c of S.dms.values()) { const u = dmPeer(c.key); if (u) c.nick = u.nick; }
    const unreadTotal = [...S.dms.values()].reduce((n, c) => n + c.unread, 0);
    const badge = $('dm-badge');
    if (badge) {
      const show = unreadTotal > 0 && S.view !== 'voice';
      badge.classList.toggle('hidden', !show);
      badge.classList.toggle('flex', show);
      badge.textContent = String(unreadTotal);
    }
    bar.classList.toggle('hidden', S.dms.size === 0);
    bar.classList.toggle('flex', S.dms.size > 0);
    const TAB = 'px-3 py-1.5 rounded-t-lg text-xs font-medium border border-b-0 flex items-center gap-1.5 whitespace-nowrap';
    const ON = 'bg-bg-base text-sky-300 border-border-strong';
    const OFF = 'bg-bg-surface/60 text-slate-400 hover:text-slate-100 border-transparent';
    const tabs = [`<button type="button" role="tab" data-action="tab-select" data-tab="channel" class="${TAB} ${S.tab === 'channel' ? ON : OFF}">Salon</button>`];
    for (const c of S.dms.values()) {
      const online = !!dmPeer(c.key);
      const on = S.tab === c.key;
      tabs.push(`<span class="${TAB} ${on ? ON : OFF}"><button type="button" role="tab" data-action="tab-select" data-tab="${esc(c.key)}" class="flex items-center gap-1.5 ${online ? '' : 'opacity-60'}" title="${online ? 'Message privé' : 'Plus connecté'}"><span class="w-1.5 h-1.5 rounded-full ${online ? 'bg-emerald-400' : 'bg-slate-500'}"></span><span translate="no">${esc(c.nick)}</span>${c.unread ? `<span class="min-w-[16px] h-4 px-1 rounded-full bg-sky-500 text-on-accent text-[10px] font-bold flex items-center justify-center">${c.unread}</span>` : ''}</button><button type="button" data-action="tab-close" data-tab="${esc(c.key)}" class="text-slate-500 hover:text-rose-400" title="Fermer la conversation (elle sera effacée)">×</button></span>`);
    }
    bar.innerHTML = tabs.join('');
  }

  /** Zone de saisie : salon ou message privé (désactivée si la personne n'est plus là, ou pendant une reconnexion). */
  function renderInput() {
    const input = $('chat-input');
    if (!input) return;
    const reconnecting = S.status.phase === 'reconnecting';
    const dm = S.tab !== 'channel' ? S.dms.get(S.tab) : null;
    const offline = !!dm && !dmPeer(dm.key);
    input.disabled = reconnecting || offline;
    input.placeholder = reconnecting ? 'Reconnexion en cours…'
      : dm ? (offline ? `${dm.nick} n'est plus connecté` : `Message privé à ${dm.nick}…`)
        : 'Envoyer un message dans le salon...';
  }

  function sendChatText(text) {
    if (S.tab === 'channel') return invoke('say', { text }).catch(errToast);
    const c = S.dms.get(S.tab);
    if (!c) return Promise.resolve();
    return invoke('send_private', { uid: c.key, text })
      .then(() => {
        c.items.push({ mine: true, text, at: Math.floor(Date.now() / 1000) }); // le serveur ne renvoie pas d'écho : on garde notre propre copie
        if (c.items.length > DM_MAX_ITEMS) c.items.shift();
        S.chatSig = '';
        renderChat();
      })
      .catch(errToast);
  }

  function addItem(channel, item) {
    const list = S.chat.get(channel) || [];
    list.push(item);
    if (list.length > 500) list.shift();
    S.chat.set(channel, list);
    if (channel === S.state.current_channel) renderChat();
  }

  // Message d'arrivée du serveur : dans le chat du salon d'arrivée, ou dans une fenêtre si l'administrateur l'a choisi.
  function onWelcome(d) {
    if (d.popup) return showWelcome(d.text, d.server);
    if (d.channel !== null && d.channel !== undefined) addItem(d.channel, { kind: 'welcome', text: d.text, at: d.at });
  }

  function showWelcome(text, server) {
    $('welcome-server').textContent = server === S.state.server ? serverName(server, S.state.server_profile) : server;
    $('welcome-body').textContent = text;
    show('modal-welcome');
    $('welcome-close').focus();
  }

  /** Micro saturé : le bandeau reste jusqu'à un choix ; après une baisse, il montre le résultat puis s'en va si tout va bien. */
  function clipBanner(text, seconds) {
    clearTimeout(S.clipTimer);
    $('clip-text').textContent = $('set-clip-text').textContent = text;
    show('clip-banner');
    show('set-clip');
    S.clipQuiet = seconds ? Date.now() + 2000 : 0; // le temps de lire le résultat, et que la baisse prenne effet
    if (seconds) S.clipTimer = setTimeout(hideClip, seconds * 1000);
  }
  function hideClip() {
    clearTimeout(S.clipTimer);
    hide('clip-banner');
    hide('set-clip');
  }
  const warnClipping = (m) => {
    if (m.clipping && S.clipWarn && Date.now() > (S.clipQuiet || 0)) clipBanner('Ton micro sature : son volume est trop fort dans Linux. Le baisser vaut aussi pour tes autres logiciels.');
  };

  const settingsOpen = () => !$('modal-settings').classList.contains('hidden');
  /** Hors connexion, le micro n'est ouvert que le temps des Réglages, pour voir son niveau. */
  function startMicTest() {
    if (!settingsOpen() || S.state.connected) return;
    invoke('start_mic_test', { device: $('set-input').value || null, gain: Number($('set-gain').value), noise: $('set-denoise').checked })
      .then(() => { if (!settingsOpen()) invoke('stop_mic_test'); }) // fermés entre-temps
      .catch(errToast);
  }
  function closeSettings() {
    hide('modal-settings');
    invoke('stop_mic_test').catch(() => {});
    if (!S.state.connected) hideClip();
  }

  function onMic(m) {
    S.mic = m;
    warnClipping(m);
    if (!S.state.connected) { updateSettingsMeter(); return; }
    S.levels.push(m.level);
    if (S.levels.length > 120) S.levels.shift();
    renderVu();
    drawWave();
    renderMeStatus();
    updateSettingsMeter();
  }

  // ------------------------------------------------------------------ affichage

  function render() {
    renderScreens();
    renderWhisper();
    renderBoard();
    renderHub();
    renderAdminNode();
    if (!S.state.connected) { closeCtx(); return; }
    renderHeader();
    renderTree();
    renderAnnouncement();
    renderChannelHeader();
    renderTabs();
    renderChat();
    renderInput();
    renderInspector();
    renderBottom();
  }

  const canAdmin = () => S.state.connected && (can('manage_channels') || can('manage_groups') || can('ban') || can('edit_welcome') || can('edit_server'));

  const canBoard = () => S.state.connected && can('soundboard');

  function renderScreens() {
    const connected = S.state.connected;
    // Sans droit d'administration (ou déconnecté), on ne reste pas sur l'écran d'administration.
    if (S.view === 'admin' && !canAdmin()) S.view = 'voice';
    if (S.view === 'board' && !canBoard()) S.view = 'voice'; // droit retiré, ou déconnecté
    const whisper = S.view === 'whisper';
    const board = S.view === 'board';
    const admin = S.view === 'admin';
    const hub = S.view === 'hub';
    const other = whisper || board || admin || hub;
    $('screen-connect').classList.toggle('hidden', connected || other);
    $('view-client').classList.toggle('hidden', !connected || other);
    $('voice-bar').classList.toggle('hidden', !connected); // le bandeau audio reste sur toutes les pages
    $('view-whisper').classList.toggle('hidden', !whisper);
    $('view-board').classList.toggle('hidden', !board);
    $('view-admin').classList.toggle('hidden', !admin);
    $('view-hub').classList.toggle('hidden', !hub);
    // Classes écrites en entier (et non assemblées) pour que le compilateur CSS les repère.
    const NAV_BASE = 'w-full flex items-center gap-3 px-3 py-2.5 rounded-xl text-sm font-medium border';
    const NAV_SKY = 'bg-accent-blue/15 text-sky-400 border-sky-500/25';
    const NAV_VIOLET = 'bg-violet-500/15 text-violet-300 border-violet-500/30';
    const NAV_EMERALD = 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30';
    const NAV_ROSE = 'bg-rose-500/10 text-rose-300 border-rose-500/30';
    const NAV_AMBER = 'bg-amber-500/15 text-amber-300 border-amber-500/30';
    const NAV_OFF = 'text-slate-400 hover:text-slate-100 hover:bg-bg-elevated border-transparent';
    $('nav-voice').className = `${NAV_BASE} ${other ? NAV_OFF : NAV_SKY}`;
    $('nav-whisper').className = `${NAV_BASE} ${whisper ? NAV_VIOLET : NAV_OFF}`;
    $('nav-board').className = `${NAV_BASE} ${board ? NAV_ROSE : NAV_OFF} ${canBoard() ? '' : 'hidden'}`; // comme Admin Node : sans le droit, l'entrée n'existe pas
    $('nav-hub').className = `${NAV_BASE} ${hub ? NAV_EMERALD : NAV_OFF}`;
    $('nav-admin').className = `${NAV_BASE} ${admin ? NAV_AMBER : NAV_OFF} ${canAdmin() ? '' : 'hidden'}`; // sans droit d'administration, l'entrée n'existe pas
    $('engine-dot').className = `w-1.5 h-1.5 rounded-full ${S.status.phase === 'reconnecting' ? 'bg-amber-400 animate-pulse' : connected ? 'bg-emerald-500 animate-pulse' : S.status.phase === 'connecting' ? 'bg-amber-400 animate-pulse' : 'bg-slate-500'}`;
    $('engine-label').textContent = S.status.phase === 'reconnecting' ? 'Reconnexion…' : connected ? 'Connecté' : S.status.phase === 'connecting' ? 'Connexion…' : 'Hors ligne';
  }

  function renderConnect() {
    const connecting = S.status.phase === 'connecting';
    const btn = $('btn-connect');
    btn.disabled = connecting;
    btn.textContent = connecting ? 'Connexion en cours…' : 'Se connecter';
    const msg = $('connect-message');
    const neutral = S.status.phase === 'connecting' || S.status.message === 'Déconnecté.' || S.status.phase === 'connected';
    msg.className = `text-xs min-h-[1rem] ${neutral ? 'text-slate-400' : 'text-rose-400'}`;
    msg.textContent = S.status.phase === 'connected' ? '' : S.status.message;
  }

  function renderHeader() {
    const st = S.state;
    const name = serverName(st.server, st.server_profile);
    $('server-title').textContent = `Connecté : ${name}`;
    renderServerCard(name);
    $('server-meta').textContent = `${st.channels.length} salons • ${st.rtt_ms} ms • Opus 48 kHz${st.server_version ? ` • serveur v${st.server_version}` : ''}`;
    $('server-tab').innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-emerald-400"></span><span translate="no">${esc(name)}</span>`;
    $('server-tab').title = `${st.server} • ${$('server-meta').textContent}`; // quand la place manque, le bloc de gauche est masqué
    $('top-users').textContent = String(st.users.length);
    $('top-ping').textContent = `${st.rtt_ms} ms`;
    $('top-loss').textContent = `${st.avg_loss_percent.toFixed(1)}%`;
    $('foot-ping').textContent = `${st.rtt_ms} ms`;
    $('srv-fp').textContent = st.server_fingerprint.split('-').slice(0, 3).join('-') + '…';
    $('srv-fp').title = st.server_fingerprint;
  }

  /** En-tête des salons (icône, nom, places) et bannière au-dessus du chat. */
  function renderServerCard(name) {
    const p = S.state.server_profile;
    const shown = !!p && !!(p.name || p.icon);
    const url = p && S.settings.show_banner !== false ? avatarUrl(p.banner) : '';
    const sig = JSON.stringify([shown, name, p && p.icon, shown && !!avatarUrl(p.icon), url.length, p && p.banner, p && p.link, S.state.users.length, p && p.slots]);
    if (sig === S.cardSig) return;
    S.cardSig = sig;
    $('srv-card').classList.toggle('hidden', !shown);
    if (shown) {
      $('srv-card-pic').innerHTML = serverPic(name, p.icon);
      $('srv-card-name').textContent = $('srv-card-name').title = name;
      $('srv-card-count').textContent = `${S.state.users.length} / ${p.slots} connectés`;
    }
    $('srv-banner').classList.toggle('hidden', !url);
    const img = url ? `<img src="${url}" alt="" draggable="false">` : '';
    $('srv-banner').innerHTML = img && p.link ? `<button type="button" data-action="srv-link" translate="no" title="${esc(p.link)}">${img}</button>` : img;
  }

  function openServerLink() {
    const url = S.state.server_profile && S.state.server_profile.link;
    if (!url) return;
    openPrompt({ title: 'Ouvrir cette page web ?', intro: `Ce serveur propose d'ouvrir cette adresse dans ton navigateur : ${url}`, ok: 'Ouvrir', confirmOnly: true, run: () => invoke('open_server_link', { shown: url }) });
  }

  // ---- arborescence des salons

  const CHEVRON = '<svg class="w-3.5 h-3.5 shrink-0 text-slate-500 transition-transform CLS" fill="none" stroke="currentColor" stroke-width="2.5" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7"/></svg>';
  const LOCK = '<svg class="w-3 h-3 shrink-0 text-amber-400" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4"/></svg>';
  const SHIELD = '<svg class="w-3 h-3 shrink-0 text-sky-400" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><title>Réservé à certains rôles</title><path stroke-linecap="round" stroke-linejoin="round" d="M9 12l2 2 4-4m5.618-4.016A11.955 11.955 0 0112 2.944a11.955 11.955 0 01-8.618 3.04A12.02 12.02 0 003 9c0 5.591 3.824 10.29 9 11.622 5.176-1.332 9-6.03 9-11.622 0-1.042-.133-2.052-.382-3.016z"/></svg>';
  const MIC_OFF = '<svg class="w-3.5 h-3.5 text-rose-400" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M19 11a7 7 0 01-7 7m0 0a7 7 0 01-7-7m7 7v4m0 0H8m4 0h4m-4-8a3 3 0 01-3-3V5a3 3 0 116 0v6a3 3 0 01-3 3z"/><path stroke-linecap="round" stroke-linejoin="round" d="M3 3l18 18"/></svg>';
  const HEADSET_OFF = '<svg class="w-3.5 h-3.5 text-rose-400" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M5.586 15H4a1 1 0 01-1-1v-4a1 1 0 011-1h1.586l4.707-4.707C10.923 3.663 12 4.109 12 5v14c0 .891-1.077 1.337-1.707.707L5.586 15z"/><path stroke-linecap="round" stroke-linejoin="round" d="M17 14l2-2m0 0l2-2m-2 2l-2-2m2 2l2 2"/></svg>';

  // Réduit au silence par un administrateur : micro barré rouge (même famille que le micro coupé, avec une infobulle qui dit pourquoi).
  const SILENCED = '<svg class="w-3.5 h-3.5 text-rose-500" fill="none" stroke="currentColor" stroke-width="2.4" viewBox="0 0 24 24"><title>Réduit au silence par un administrateur</title><path stroke-linecap="round" stroke-linejoin="round" d="M19 11a7 7 0 01-7 7m0 0a7 7 0 01-7-7m7 7v4m0 0H8m4 0h4m-4-8a3 3 0 01-3-3V5a3 3 0 116 0v6a3 3 0 01-3 3z"/><path stroke-linecap="round" stroke-linejoin="round" d="M3 3l18 18"/></svg>';
  // Cette personne a coupé mon son chez elle : haut-parleur barré (le texte de l'infobulle est complété avec son pseudo).
  const MUTED_YOU = '<svg class="w-3.5 h-3.5 text-slate-400" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M5.586 15H4a1 1 0 01-1-1v-4a1 1 0 011-1h1.586l4.707-4.707C10.923 3.663 12 4.109 12 5v14c0 .891-1.077 1.337-1.707.707L5.586 15z"/><path stroke-linecap="round" stroke-linejoin="round" d="M16 9.5a4 4 0 010 5M19 7a8 8 0 010 10"/><path stroke-linecap="round" stroke-linejoin="round" d="M3 3l18 18"/></svg>';

  // Chuchotement en cours : haut-parleur ; annonce forcée : mégaphone. Le serveur n'indique le chuchotement qu'à ses destinataires.
  const SPEAKER = '<path stroke-linecap="round" stroke-linejoin="round" d="M15.536 8.464a5 5 0 010 7.072m2.828-9.9a9 9 0 010 12.728M5.586 15H4a1 1 0 01-1-1v-4a1 1 0 011-1h1.586l4.707-4.707C10.923 3.663 12 4.109 12 5v14c0 .891-1.077 1.337-1.707.707L5.586 15z"/>';
  const MEGAPHONE = '<path stroke-linecap="round" stroke-linejoin="round" d="M11 5.882V19.24a1.76 1.76 0 01-3.417.592l-2.147-6.15M18 13a3 3 0 100-6M5.436 13.683A4.001 4.001 0 017 6h1.832c4.1 0 7.625-1.234 9.168-3v14c-1.543-1.766-5.067-3-9.168-3H7a3.988 3.988 0 01-1.564-.317z"/>';
  function whisperIcon(u, color) {
    const isMe = u.session === S.state.me;
    const forced = u.whisper === 'announce';
    const label = forced ? (isMe ? 'Tu fais une annonce' : 'Te fait une annonce') : (isMe ? 'Tu chuchotes' : 'Te chuchote');
    return `<span class="inline-flex shrink-0 text-violet-300" title="${label}"${color ? ` style="color:${color}"` : ''}><svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24">${forced ? MEGAPHONE : SPEAKER}</svg></span>`;
  }

  // Tri : poids du rôle le plus haut (décroissant), puis pseudo.
  const usersIn = (id) => S.state.users.filter((u) => u.channel === id).sort((a, b) => userPriority(b) - userPriority(a) || byNick(a, b));
  const childrenOf = (parent) => S.state.channels.filter((c) => c.parent === parent).sort((a, b) => (a.position - b.position) || (a.id - b.id));

  function matchesFilter(ch) {
    if (!S.filter) return true;
    const f = S.filter.toLowerCase();
    return ch.name.toLowerCase().includes(f)
      || usersIn(ch.id).some((u) => u.nick.toLowerCase().includes(f))
      || childrenOf(ch.id).some(matchesFilter);
  }

  // Une personne connectée deux fois : sa deuxième ligne porte un « 2 » (le même pour tout le monde).
  const isMine = (u) => u.session === S.state.me || (!!u.uid && u.uid === (S.state.users.find((x) => x.session === S.state.me) || {}).uid);
  const isSecond = (u) => !!u.uid && S.state.users.some((x) => x.uid === u.uid && x.session < u.session);

  function userRow(u) {
    const isMe = u.session === S.state.me;
    const sel = u.session === S.selected;
    const picked = S.multi.has(u.session);
    const draggable = can('move_users') && (isMe || S.state.my_priority > userPriority(u));
    const role = topRole(u);
    const roleColor = role ? readableColor(role.color) : '';
    const ring = u.whisper ? 'whisper-ring' : u.speaking && !u.muted ? 'speaking-ring' : '';
    const flags = (u.silenced ? SILENCED : '') + (u.muted_you ? `<span class="inline-flex" title="Cette personne a coupé votre son chez elle : elle ne vous entend plus">${MUTED_YOU}</span>` : '') + (u.deafened ? HEADSET_OFF : u.muted ? MIC_OFF : '') + (u.local_muted ? '<span class="text-[9px] text-amber-400 font-mono" title="Coupé chez vous">local</span>' : u.volume === 0 ? '<span class="text-[9px] text-amber-400 font-mono" title="Volume à 0 chez vous">0%</span>' : '');
    return `
      <button data-action="user" data-session="${u.session}"${isMine(u) ? '' : ' title="Double-clic : message privé"'}${draggable ? ' draggable="true"' : ''} class="w-full flex items-center justify-between px-2 py-1.5 rounded-lg hover:bg-bg-elevated transition-colors ${picked ? 'bg-sky-500/15 ring-1 ring-sky-500/50' : sel ? 'bg-bg-elevated/80 ring-1 ring-border-strong' : ''}">
        <div class="flex items-center gap-2 min-w-0">
          ${avatarBox(u.nick, u.avatar, `w-6 h-6 rounded-full ${ring}`, 'text-[10px] font-bold', u.whisper && roleColor ? `--ring:${roleColor}` : '')}
          <span translate="no" class="text-xs truncate ${isMe ? 'font-semibold text-ink' : 'text-slate-200'}"${role ? ` style="color:${roleColor}"` : ''}>${esc(u.nick)}</span>
          ${isSecond(u) ? '<span class="shrink-0 text-[9px] font-mono font-semibold text-slate-400 border border-border-strong rounded px-1" title="Deuxième connexion de cette personne">2</span>' : ''}
          ${u.whisper ? whisperIcon(u, roleColor) : ''}
          ${role ? `<span class="text-[8px] font-bold uppercase tracking-wide role-tag max-w-[110px] truncate" style="color:${roleColor}" title="${esc(role.display)}">${esc(role.display)}</span>` : ''}
        </div>
        <div class="flex items-center gap-1 shrink-0">${flags}</div>
      </button>`;
  }

  function channelBlock(ch) {
    if (!matchesFilter(ch)) return '';
    const active = ch.id === S.state.current_channel;
    const collapsed = S.collapsed.has(ch.id) && !S.filter;
    const users = usersIn(ch.id);
    const count = ch.max_users > 0 ? `${users.length}/${ch.max_users}` : String(users.length);
    const kids = childrenOf(ch.id).map(channelBlock).join('');
    return `
      <div class="rounded-xl overflow-hidden">
        <button data-action="channel" data-id="${ch.id}" class="w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-left transition-colors ${active ? 'bg-sky-500/15 text-sky-300 border border-sky-500/25' : 'text-slate-300 hover:bg-bg-elevated border border-transparent'}">
          <div class="flex items-center gap-2 min-w-0">
            <span data-action="toggle-collapse" data-id="${ch.id}" class="shrink-0">${CHEVRON.replace('CLS', collapsed ? '-rotate-90' : '')}</span>
            <span translate="no" class="text-xs font-medium truncate">${esc(ch.name)}</span>
            ${ch.has_password ? LOCK : ''}${ch.restricted ? SHIELD : ''}
          </div>
          <span class="text-[10px] font-mono text-slate-500 ml-1">${count}</span>
        </button>
        <div class="${collapsed ? 'hidden' : 'pl-4 pr-1 py-1 space-y-1'}">
          ${users.map(userRow).join('')}
          ${kids}
        </div>
      </div>`;
  }

  function renderMultiBar() {
    const st = S.state;
    for (const id of [...S.multi]) if (!st.users.some((u) => u.session === id)) S.multi.delete(id);
    const n = S.multi.size;
    const mayMove = can('move_users'), maySilence = can('mute_users');
    $('multi-prof').classList.toggle('hidden', !can('whisper'));
    $('multi-role').classList.toggle('hidden', !(can('manage_groups') && assignableRoles().length));
    $('multi-bar').classList.toggle('hidden', n === 0);
    $('multi-bar').classList.toggle('flex', n > 0);
    $('multi-hint').classList.toggle('hidden', !(n === 0 && canSelectMany()));
    $('multi-count').textContent = `${n} sélectionné${n > 1 ? 's' : ''}`;
    $('multi-move').classList.toggle('hidden', !mayMove);
    $('multi-silence').classList.toggle('hidden', !maySilence);
    $('multi-unsilence').classList.toggle('hidden', !maySilence);
  }

  function renderTree() {
    const st = S.state;
    renderMultiBar();
    // On ne reconstruit l'arbre que s'il a changé : sinon un clic pourrait être perdu pendant une mise à jour.
    const sig = JSON.stringify([
      st.channels, st.me, st.current_channel, S.selected, S.filter, [...S.collapsed],
      st.users.map((u) => [u.session, u.nick, u.channel, u.muted, u.deafened, u.speaking, u.whisper, u.local_muted, u.volume === 0, u.groups, u.silenced, u.muted_you, u.avatar]),
      S.avatarVer, [...S.multi], st.permissions, st.my_priority,
      st.groups,
    ]);
    if (sig === S.treeSig) return;
    S.treeSig = sig;
    $('channel-tree').innerHTML = childrenOf(null).map(channelBlock).join('')
      || '<div class="text-xs text-slate-500 px-1 py-2">Aucun résultat.</div>';
  }

  function renderChannelHeader() {
    const ch = channelById(S.state.current_channel);
    $('channel-name').textContent = ch ? ch.name : '—';
    $('channel-meta').textContent = ch
      ? `${ch.bitrate_kbps} kbps Opus Voice • Latence : ${S.state.rtt_ms} ms • Chiffré (ChaCha20-Poly1305)${ch.has_password ? ' • Protégé' : ''}`
      : '';
    $('channel-meta').title = $('channel-meta').textContent; // la ligne est coupée quand la place manque
  }

  function renderChat() {
    const id = S.state.current_channel;
    const dm = S.tab !== 'channel' ? S.dms.get(S.tab) : null;
    if (S.tab !== 'channel' && !dm) S.tab = 'channel'; // conversation fermée entre-temps
    const items = dm ? dm.items : (S.chat.get(id) || []);
    const sig = (dm ? `dm:${dm.key}:${items.length}:${dm.nick}` : `${id}:${items.length}`) + `|${S.avatarVer}|${S.state.users.map((u) => u.avatar).join(',')}`;
    if (sig === S.chatSig) return;
    S.chatSig = sig;
    const box = $('chat-messages');
    const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 80;
    if (dm) {
      const me = S.state.users.find((u) => u.session === S.state.me);
      const note = '<div class="text-[11px] text-slate-500 text-center pb-1">Conversation privée : le serveur ne garde rien, et celle-ci disparaît à la fermeture de l\'onglet ou à la déconnexion.</div>';
      box.innerHTML = note + items.map((m) => {
        const nick = m.mine ? (me ? me.nick : 'Moi') : dm.nick;
        const peer = dmPeer(dm.key);
        return `
        <div class="flex items-start gap-3">
          ${avatarBox(nick, m.mine ? (me && me.avatar) : (peer && peer.avatar), 'w-8 h-8 rounded-lg', 'text-xs font-bold')}
          <div class="min-w-0">
            <div class="flex items-baseline gap-2"><span class="text-xs font-semibold ${m.mine ? 'text-sky-400' : 'text-amber-400'}">${esc(nick)}</span><span class="text-[10px] font-mono text-slate-500">${fmtTime(m.at)}</span></div>
            <div translate="no" class="text-sm text-slate-200 break-words whitespace-pre-wrap">${esc(m.text)}</div>
          </div>
        </div>`;
      }).join('');
      if (nearBottom || items.length <= 1) box.scrollTop = box.scrollHeight;
      return;
    }
    box.innerHTML = items.map((m) => {
      if (m.kind === 'system') {
        return `<div class="flex items-start gap-2 text-[11px] font-mono text-slate-500"><span>${fmtTime(m.at)}</span><span class="text-sky-500">●</span><span>${esc(m.text)}</span></div>`;
      }
      if (m.kind === 'welcome') {
        return `<div class="welcome-item"><div class="flex items-baseline gap-2"><span class="text-xs font-semibold text-sky-400">Message du serveur</span><span class="text-[10px] font-mono text-slate-500">${fmtTime(m.at)}</span></div><div translate="no" class="text-sm text-slate-200 break-words whitespace-pre-wrap">${esc(m.text)}</div></div>`;
      }
      const mine = m.session === S.state.me;
      const author = S.state.users.find((x) => x.session === m.session);
      const role = author ? topRole(author) : null;
      return `
        <div class="flex items-start gap-3">
          ${avatarBox(m.nick, author && author.avatar, 'w-8 h-8 rounded-lg', 'text-xs font-bold')}
          <div class="min-w-0">
            <div class="flex items-baseline gap-2"><span translate="no" class="text-xs font-semibold ${role ? '' : mine ? 'text-sky-400' : 'text-amber-400'}"${role ? ` style="color:${readableColor(role.color)}"` : ''}>${esc(m.nick)}</span><span class="text-[10px] font-mono text-slate-500">${fmtTime(m.at)}</span></div>
            <div translate="no" class="text-sm text-slate-200 break-words whitespace-pre-wrap">${esc(m.text)}</div>
          </div>
        </div>`;
    }).join('');
    if (nearBottom || items.length <= 1) box.scrollTop = box.scrollHeight;
  }

  // ---- annonces forcées et chuchotements : l'indication reste DANS l'application (jamais de fenêtre par-dessus un jeu)
  function renderAnnouncement() {
    const st = S.state;
    const a = st.announcement;
    const banner = $('announce-banner');
    banner.classList.toggle('hidden', !a);
    if (a) {
      const c = a.role ? safeColor(a.role.color) : '#f59e0b';
      banner.style.background = `${c}22`;
      banner.style.borderColor = `${readableColor(c)}88`;
      banner.style.color = readableColor(c);
      $('announce-dot').style.background = c;
      $('announce-text').textContent = a.role ? `${a.role.display} ${a.nick}` : a.nick;
    }
    const pill = $('whisper-pill');
    pill.classList.toggle('hidden', !st.whispering);
    pill.classList.toggle('flex', !!st.whispering);
    if (st.whispering) {
      const w = (st.whispers || []).find((x) => x.name === st.whispering);
      $('whisper-pill-text').textContent = `${w && w.forced ? 'Annonce' : 'Chuchotement'} → ${st.whispering}`;
    }
  }

  // ---- inspecteur

  function renderInspector() {
    const u = selectedUser();
    if (!u) return;
    const isMe = u.session === S.state.me;
    const iurl = avatarUrl(u.avatar);
    $('insp-avatar').className = `w-12 h-12 rounded-xl ${iurl ? 'bg-bg-base' : `bg-gradient-to-br ${colorOf(u.nick)}`} flex items-center justify-center text-on-accent font-bold text-lg shadow-lg shrink-0 overflow-hidden`;
    $('insp-avatar').innerHTML = iurl ? `<img src="${iurl}" alt="" class="w-full h-full object-cover">` : esc(initial(u.nick));
    $('insp-edit-nick').classList.toggle('hidden', !isMe);
    $('insp-profile').classList.toggle('hidden', !isMe);
    $('insp-avatar-clear').disabled = !u.avatar;
    $('insp-name').textContent = u.nick + (isMe ? ' (vous)' : '');
    const [dot, text, color] = u.deafened ? ['bg-rose-400', 'Casque coupé', 'text-rose-400']
      : u.muted ? ['bg-rose-400', 'Micro coupé', 'text-rose-400']
      : u.speaking ? ['bg-emerald-400', 'Parle', 'text-emerald-400']
      : ['bg-emerald-400', 'En ligne', 'text-emerald-400'];
    $('insp-status').className = `text-xs flex items-center gap-1.5 ${color}`;
    $('insp-status').innerHTML = `<span class="w-1.5 h-1.5 rounded-full ${dot}"></span>${esc(text)}` + (u.muted_you && !isMe ? ` <span class="text-slate-400" title="Cette personne a coupé votre son chez elle : elle ne vous entend plus">• ne vous entend plus</span>` : '');
    $('insp-badges').innerHTML = userGroups(u).map((g) => roleBadge(g)).join('');
    renderAdmin(u, isMe);
    $('insp-ping').textContent = isMe ? `${S.state.rtt_ms} ms` : '—';
    $('insp-loss').textContent = u.loss_percent === null || u.loss_percent === undefined ? '—' : `${u.loss_percent.toFixed(1)}%`;
    const slider = $('insp-vol');
    slider.disabled = isMe;
    if (!S.dragVol) slider.value = isMe ? 100 : u.volume;
    $('insp-vol-label').textContent = `${isMe ? 100 : u.volume}%`;
    $('insp-vol-hint').classList.toggle('hidden', !isMe);
    $('insp-mute').disabled = isMe;
    $('insp-whisper').disabled = $('insp-dm').disabled = isMine(u); // rien à se dire à soi-même, même depuis l'autre onglet
    $('insp-mute-label').textContent = u.local_muted ? 'Rétablir' : 'Couper';
  }

  function renderAdmin(u, isMe) {
    const st = S.state;
    const above = st.my_priority > userPriority(u); // on n'agit que sur un rôle strictement inférieur au sien
    const showKick = !isMe && above && can('kick');
    const showBan = !isMe && above && can('ban');
    const showRename = !isMe && above && can('rename_users'); // son propre pseudo se change avec le crayon, sans permission
    const showAvatarRemove = !isMe && above && can('rename_users') && !!u.avatar;
    // Ajouter un rôle (plus bas que le sien) est permis sur n'importe qui ; en retirer un demande d'être strictement au-dessus de la personne.
    const roles = can('manage_groups') ? st.groups.filter((g) => g.priority < st.my_priority) : []; // y compris pour soi : un admin peut faire partie du groupe pilotes, équipe A…
    const showMove = !isMe && above && can('move_users');
    const showSilence = !isMe && above && can('mute_users');
    $('insp-admin').classList.toggle('hidden', !(showKick || showBan || showRename || roles.length || showMove || showSilence || showAvatarRemove));
    $('adm-avatar-remove').classList.toggle('hidden', !showAvatarRemove);
    $('adm-move').classList.toggle('hidden', !showMove);
    $('adm-silence').classList.toggle('hidden', !showSilence);
    $('adm-silence').textContent = u.silenced ? 'Rendre la parole' : 'Réduire au silence';
    $('adm-kick').classList.toggle('hidden', !showKick);
    $('adm-ban').classList.toggle('hidden', !showBan);
    $('adm-rename').classList.toggle('hidden', !showRename);
    $('adm-roles-wrap').classList.toggle('hidden', !roles.length);
    const html = roles.map((g) => {
      const has = (u.groups || []).includes(g.name);
      const c = safeColor(g.color);
      const locked = has && !above && !isMe; // on ne retire pas un rôle à quelqu'un de même niveau ou plus haut (soi-même : permis)
      return `<button data-action="toggle-role" data-group="${esc(g.name)}" ${locked ? 'disabled' : ''} class="text-[10px] font-semibold px-2 py-1 rounded-md border transition-colors ${locked ? 'opacity-60 cursor-not-allowed' : ''}" style="color:${has ? inkOn(c) : readableColor(c)};background:${has ? c : c + '22'};border-color:${readableColor(c)}88" title="${locked ? 'Tu ne peux pas retirer un rôle à quelqu\'un de ton niveau ou au-dessus' : (has ? 'Retirer' : 'Donner') + ' ce rôle'}">${has ? '✓ ' : ''}<span translate="no">${esc(g.display)}</span></button>`;
    }).join('');
    const sig = `${u.session}|${above}|${html}`;
    if (sig !== S.rolesSig) {
      S.rolesSig = sig;
      $('adm-roles').innerHTML = html;
    }
  }

  // ---- fenêtre de saisie (motif d'exclusion, nouveau pseudo…)
  function openPrompt({ title, intro, value = '', placeholder = '', ok, danger = false, run, confirmOnly = false }) {
    S.prompt = { run };
    $('prompt-input').classList.toggle('hidden', confirmOnly);
    $('prompt-title').textContent = title;
    $('prompt-intro').textContent = intro;
    $('prompt-input').value = value;
    $('prompt-input').placeholder = placeholder;
    $('prompt-ok').textContent = ok;
    $('prompt-ok').className = `px-4 py-2 rounded-lg text-on-accent text-xs font-semibold ${danger ? 'bg-rose-600 hover:brightness-110' : 'bg-accent-blue hover:brightness-110'}`;
    show('modal-prompt');
    if (!confirmOnly) { $('prompt-input').focus(); $('prompt-input').select(); }
  }

  // ---- barre du bas

  const VU_BARS = 12;
  function buildVu() {
    $('vu-meter').innerHTML = Array.from({ length: VU_BARS }, (_, i) => `<div class="w-1 rounded-sm bg-slate-700" style="height:${6 + Math.round(i * 1.6)}px"></div>`).join('');
  }

  function renderVu() {
    const lit = Math.round(Math.min(1, Math.sqrt(S.mic.level) * 1.8) * VU_BARS);
    [...$('vu-meter').children].forEach((bar, i) => {
      const on = i < lit && !S.state.muted;
      const color = i < 7 ? 'bg-emerald-400' : i < 10 ? 'bg-amber-400' : 'bg-rose-400';
      bar.className = `w-1 rounded-sm ${on ? color : 'bg-slate-700'}`;
    });
  }

  function renderMeStatus() {
    const st = S.state;
    const meUser = st.users.find((u) => u.session === st.me);
    const [text, color] = meUser && meUser.silenced ? ['Réduit au silence par un admin', 'text-rose-400']
      : st.deafened ? ['Casque coupé', 'text-rose-400']
      : st.muted ? ['Micro coupé', 'text-rose-400']
      : S.mic.cut ? ['Micro coupé par le son', 'text-rose-400']
      : S.mic.speaking ? ['Vous parlez', 'text-emerald-300']
      : S.settings.ptt_enabled && S.settings.ptt_key ? ['Push-to-talk prêt', 'text-emerald-400']
      : ['Micro actif', 'text-emerald-400'];
    $('me-status').className = `text-[11px] font-mono ${color}`;
    $('me-status').textContent = text;
    $('me-avatar').classList.toggle('speaking-ring', S.mic.speaking && !st.muted);
    const off = st.muted || !!S.mic.cut; // coupé par moi, ou le temps d'un son du soundboard
    $('icon-mic-on').classList.toggle('hidden', off);
    $('icon-mic-off').classList.toggle('hidden', !off);
    $('wave-live').textContent = off ? 'coupé' : 'Live';
    $('wave-live').className = `font-mono ${off ? 'text-rose-400' : 'text-emerald-400'}`;
  }

  function renderBottom() {
    const st = S.state;
    const m = me();
    const nick = m ? m.nick : '';
    const murl = avatarUrl(m && m.avatar);
    $('me-avatar').className = `w-9 h-9 rounded-xl ${murl ? 'bg-bg-base' : `bg-gradient-to-br ${colorOf(nick)}`} flex items-center justify-center text-on-accent font-bold text-sm shrink-0 ring-2 ring-emerald-500/40 overflow-hidden ${S.mic.speaking && !st.muted ? 'speaking-ring' : ''}`;
    $('me-avatar').innerHTML = murl ? `<img src="${murl}" alt="" class="w-full h-full object-cover">` : esc(initial(nick));
    $('me-name').textContent = nick;
    $('icon-deaf-off').classList.toggle('hidden', st.deafened);
    $('icon-deaf-on').classList.toggle('hidden', !st.deafened);
    $('vad-chip').textContent = S.settings.ptt_enabled && S.settings.ptt_key
      ? `PTT · ${keyLabel(S.settings.ptt_key)}`
      : S.settings.vad === 0 ? 'Micro ouvert' : `Seuil ${S.settings.vad.toFixed(3)}`;
    if (!S.dragMaster) $('master-vol').value = st.master_volume;
    renderMeStatus();
    renderVu();
  }

  function drawWave() {
    const c = $('waveform');
    const ctx = c.getContext && c.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = c.clientWidth, h = c.clientHeight;
    if (!w || !h) return;
    if (c.width !== Math.round(w * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const MAX = 120, bw = w / MAX;
    ctx.fillStyle = S.state.muted || S.mic.cut ? cssColor('err', 0.5) : cssColor('accent-text', 0.85);
    S.levels.forEach((lvl, i) => {
      const v = Math.max(0.03, Math.min(1, Math.sqrt(lvl) * 1.8));
      const bh = v * (h - 4);
      ctx.fillRect((MAX - S.levels.length + i) * bw, (h - bh) / 2, Math.max(1, bw - 0.5), bh);
    });
  }

  // ------------------------------------------------------------------ fenêtres modales

  const show = (id) => $(id).classList.remove('hidden');
  const hide = (id) => $(id).classList.add('hidden');

  function showTrust(p) {
    if (S.trust && S.trust.tab !== p.tab) { S.trustQueue.push(p); return; } // un autre onglet attend déjà une réponse
    S.trust = p;
    const mismatch = p.kind === 'mismatch';
    $('trust-banner').innerHTML = mismatch
      ? '<div class="flex items-start gap-2 bg-rose-500/10 border border-rose-500/40 text-rose-300 rounded-lg px-3 py-2 text-xs"><span class="font-bold">ATTENTION</span><span>L\'identité de ce serveur a changé.</span></div>'
      : '';
    $('trust-title').textContent = mismatch ? `L'empreinte de ${p.host} a changé` : `Première connexion à ${p.host}`;
    $('trust-intro').textContent = mismatch
      ? 'Cela arrive si le serveur a été réinstallé, mais aussi si quelqu\'un se fait passer pour lui. Ne continue que si son administrateur t\'a confirmé la NOUVELLE empreinte, par un autre moyen que ce serveur.'
      : 'Compare cette empreinte à celle affichée par le serveur (demande-la à son administrateur). Elle sera mémorisée : si elle change un jour, tu seras prévenu.';
    $('trust-fp-label').textContent = mismatch ? 'Nouvelle empreinte présentée' : 'Empreinte du serveur';
    $('trust-fp').textContent = p.fingerprint;
    $('trust-old-wrap').classList.toggle('hidden', !mismatch);
    $('trust-old').textContent = p.expected || '';
    $('trust-confirm-wrap').classList.toggle('hidden', !mismatch);
    $('trust-confirm').value = '';
    const yes = $('trust-yes');
    yes.textContent = mismatch ? 'Remplacer l\'empreinte' : 'Faire confiance et continuer';
    yes.className = `px-4 py-2 rounded-lg text-on-accent text-xs font-semibold disabled:opacity-40 disabled:cursor-not-allowed ${mismatch ? 'bg-rose-600 hover:brightness-110' : 'bg-accent-blue hover:brightness-110'}`;
    yes.disabled = mismatch;
    show('modal-trust');
    (mismatch ? $('trust-confirm') : yes).focus();
  }

  function answerTrust(accept) {
    hide('modal-trust');
    const { tab } = S.trust || { tab: S.cur };
    const next = S.trustQueue.shift();
    S.trust = null;
    invoke('trust_decision', { tab, accept }).catch(errToast);
    if (next) showTrust(next);
  }

  function askChannelPassword(ch) {
    S.pendingChannel = ch;
    $('password-intro').textContent = `Le salon « ${ch.name} » est protégé par un mot de passe.`;
    $('password-input').value = '';
    show('modal-password');
    $('password-input').focus();
  }

  async function openSettings() {
    let devices = { inputs: [], outputs: [], default_input: null, default_output: null };
    try { devices = await invoke('list_devices'); } catch (e) { errToast(e); }
    S.settings = await invoke('get_settings').catch(() => S.settings);
    const fill = (sel, names, current, def) => {
      const opts = [`<option value="">Par défaut du système${def ? ` (${esc(def)})` : ''}</option>`]
        .concat(names.map((n) => `<option value="${esc(n)}">${esc(n)}</option>`));
      sel.innerHTML = opts.join('');
      sel.value = names.includes(current) ? current : '';
    };
    fill($('set-input'), devices.inputs, S.settings.input_device, devices.default_input);
    fill($('set-output'), devices.outputs, S.settings.output_device, devices.default_output);
    $('set-vad').value = Math.round(S.settings.vad * 1000);
    $('set-gain').value = S.settings.mic_gain ?? 100;
    $('set-denoise').checked = !!S.settings.noise_suppression;
    $('set-echo').checked = !!S.settings.echo_cancel;
    updateGainLabel();
    $('set-close-tray').checked = !!S.settings.close_to_tray;
    $('set-check-updates').checked = S.settings.check_updates !== false;
    $('set-show-banner').checked = S.settings.show_banner !== false;
    $('set-update-result').textContent = '';
    fillLanguages();
    renderOwnAvatar();
    fillSounds();
    await loadUserThemes();
    fillThemes();
    updateVadLabel();
    S.draftKey = S.settings.ptt_key || null;
    S.draftMute = S.settings.mute_key || null;
    S.draftDeafen = S.settings.deafen_key || null;
    S.draftTab = S.settings.tab_key || null;
    S.captureTarget = null;
    S.capturing = false;
    document.querySelector(`input[name="set-mode"][value="${S.settings.ptt_enabled && S.settings.ptt_key ? 'ptt' : 'vad'}"]`).checked = true;
    renderMode();
    $('settings-note').textContent = S.state.connected
      ? 'Les changements de périphérique sont appliqués tout de suite.'
      : 'Les changements seront appliqués à la prochaine connexion.';
    show('modal-settings');
    startMicTest();
  }

  // ---- sons d'événements (joués par le moteur, sur la sortie choisie dans ces réglages)
  const SOUND_EVENTS = [['enter', 'J\'entre dans un salon'], ['join', 'Quelqu\'un arrive dans mon salon'], ['leave', 'Quelqu\'un quitte mon salon'], ['disconnect', 'Je suis déconnecté'], ['private', 'Message privé reçu']];
  const SOUND_MAX_S = 5;

  function fillSounds() {
    S.draftSounds = JSON.parse(JSON.stringify(S.settings.sounds || { style: 'soft', volume: 60 }));
    S.draftSoundData = {}; // fichiers choisis mais pas encore enregistrés
    for (const [k] of SOUND_EVENTS) S.draftSounds[k] = S.draftSounds[k] || { on: k !== 'private', file: '' };
    $('set-sound-style').value = S.draftSounds.style;
    $('set-sound-volume').value = S.draftSounds.volume;
    renderSounds();
  }

  function renderSounds() {
    const d = S.draftSounds;
    $('set-sound-volume-label').textContent = `${d.volume} %`;
    const btn = 'px-2 py-1 rounded-md bg-bg-elevated hover:bg-bg-hover border border-border-subtle text-[11px] text-slate-200';
    $('set-sound-list').innerHTML = SOUND_EVENTS.map(([k, label]) => `
      <div class="sound-row">
        <label class="flex items-center gap-2 text-xs text-slate-300 cursor-pointer"><input type="checkbox" data-sound="${k}" class="accent-sky-500 shrink-0" ${d[k].on ? 'checked' : ''}><span class="truncate" title="${esc(label)}">${esc(label)}</span></label>
        ${d[k].file ? `<span class="sound-file truncate text-[11px] text-slate-400" translate="no" title="${esc(d[k].file)}">${esc(d[k].file)}</span>` : ''}
        <button type="button" data-action="sound-play" data-kind="${k}" class="${btn}">Écouter</button>
        ${d[k].file
          ? `<button type="button" data-action="sound-reset" data-kind="${k}" class="${btn}" title="Revenir au son du style choisi">Retirer</button>`
          : `<button type="button" data-action="sound-pick" data-kind="${k}" class="${btn}" title="Utiliser ton propre fichier à la place de ce son">Fichier…</button>`}
      </div>`).join('');
  }

  function playSound(kind) {
    invoke('preview_sound', { kind, sounds: S.draftSounds, device: $('set-output').value || null, custom: S.draftSoundData[kind] || null }).catch(errToast);
  }

  // Le navigateur intégré sait lire WAV, MP3, OGG… : il convertit le fichier en 48 kHz mono, le moteur n'a plus qu'à le jouer.
  async function readSoundFile(file, maxSeconds = SOUND_MAX_S, check = null) {
    const bad = 'Ce fichier ne contient pas de son lisible.';
    const tooLong = () => new Error(maxSeconds < 60 ? `Ce son est trop long (${maxSeconds} secondes au plus).` : `Ce son est trop long (${maxSeconds / 60} minutes au plus).`);
    // Taille limitée avant de décoder : un fichier compressé de 20 Mo dure déjà bien plus que 5 minutes, un WAV beaucoup moins.
    if (file.size > (maxSeconds > 60 && /\.(wav|flac|aiff?)$/i.test(file.name) ? 100 : 20) * 1024 * 1024) throw tooLong();
    let buf;
    try { buf = await new OfflineAudioContext(1, 1, 48000).decodeAudioData(await file.arrayBuffer()); } catch { throw new Error(bad); }
    if (buf.duration > maxSeconds) throw tooLong();
    if (check) check(buf.duration);
    const ctx = new OfflineAudioContext(1, Math.max(1, Math.min(maxSeconds * 48000, Math.ceil(buf.duration * 48000))), 48000);
    const src = ctx.createBufferSource();
    src.buffer = buf;
    src.connect(ctx.destination);
    src.start();
    const mono = (await ctx.startRendering()).getChannelData(0);
    const pcm = new DataView(new ArrayBuffer(mono.length * 2));
    mono.forEach((v, i) => pcm.setInt16(i * 2, Math.max(-1, Math.min(1, v)) * 32767, true));
    const blob = new Blob([pcm.buffer]);
    return new Promise((res, rej) => { const fr = new FileReader(); fr.onload = () => res(String(fr.result).split(',')[1]); fr.onerror = rej; fr.readAsDataURL(blob); });
  }

  const currentMode = () => {
    const r = document.querySelector('input[name="set-mode"]:checked');
    return r ? r.value : 'vad';
  };

  const NEWP_TEXT = 'Appuie sur ta touche ou ta combinaison… (Échap : annuler)';

  function renderMode() {
    const ptt = currentMode() === 'ptt';
    $('ptt-row').classList.toggle('hidden', !ptt);
    $('vad-block').classList.toggle('hidden', ptt);
    $('ptt-key-label').textContent = S.capturing ? 'Appuie sur ta touche ou ta combinaison… (Échap : annuler)' : keyLabel(S.draftKey);
    $('btn-capture').disabled = S.capturing;
    for (const [id, target, draft] of [['mute', 'mute', S.draftMute], ['deafen', 'deafen', S.draftDeafen], ['tab', 'tab', S.draftTab]]) {
      $(`sc-${id}-label`).textContent = S.capturing && S.captureTarget === target ? NEWP_TEXT : keyLabel(draft);
      $(`sc-${id}-pick`).disabled = S.capturing;
      $(`sc-${id}-clear`).classList.toggle('hidden', !draft);
    }
  }

  const SHORTCUT_DRAFTS = { mute: 'draftMute', deafen: 'draftDeafen', tab: 'draftTab' };

  function onKeyCaptured(r) {
    S.capturing = false;
    const target = S.captureTarget;
    S.captureTarget = null;
    if (r.key) {
      if (target === 'pad') setPadKey(r.key);
      else if (typeof target === 'number') {
        editProfiles((ps) => { if (!ps[target]) return false; ps[target].key = r.key; }).then(() => {
          const p = profiles()[target];
          if (p && p.key !== r.key) toast('Touche déjà utilisée', 'Cette touche sert déjà au push-to-talk ou à un autre profil : choisis-en une autre.', 'error');
        });
      } else if (SHORTCUT_DRAFTS[target]) {
        const mine = SHORTCUT_DRAFTS[target];
        if (r.key === S.draftKey || Object.values(SHORTCUT_DRAFTS).some((f) => f !== mine && S[f] === r.key)) toast('Touche déjà utilisée', 'Cette touche sert déjà au push-to-talk ou à un autre profil : choisis-en une autre.', 'error');
        else S[mine] = r.key;
      } else {
        S.draftKey = r.key;
      }
    } else if (r.message) toast('Touche', r.message, 'info');
    if (!$('modal-settings').classList.contains('hidden')) renderMode();
    S.whisperSig = '';
    renderWhisper();
    renderBoard();
  }

  // ---- profils de chuchotement : menu « Whisper » de la barre latérale. Chaque modification est enregistrée tout de suite.
  const KIND_LABEL = { user: 'Utilisateur', channel: 'Salon', role: 'Rôle' };
  const MAX_PROFILES = 8;
  const MAX_TARGETS = 16;
  const profiles = () => S.settings.whisper_profiles || [];
  // Les destinataires sont retenus par identifiant (pseudo, salon et rôle peuvent être renommés sans rien casser) et rangés
  // par serveur (empreinte). `id` vide : destinataire d'un ancien profil, pas encore reconnu (retrouvé par son nom).
  const currentFp = () => S.state.server_fingerprint || S.lastFp || '';
  const targetsOf = (p) => (p.servers && p.servers[currentFp()]) || [];
  /** Liste modifiable des destinataires du profil pour le serveur courant (la crée si besoin). */
  const targetsFor = (p) => {
    p.servers = p.servers || {};
    const fp = currentFp();
    if (!p.servers[fp]) p.servers[fp] = [];
    return p.servers[fp];
  };
  const sameTarget = (t, kind, id, label) => t.kind === kind && (t.id ? t.id === id : String(t.label).toLowerCase() === String(label || '').toLowerCase());
  const hasTarget = (p, kind, id, label) => targetsOf(p).some((t) => sameTarget(t, kind, id, label));
  /** Ce que le serveur connaît actuellement pour ce destinataire : { label, online }. */
  function liveTarget(t) {
    const st = S.state;
    let found = null;
    if (t.id && t.kind === 'user') found = st.users.find((u) => u.uid === t.id && u.session !== st.me);
    else if (t.id && t.kind === 'channel') found = st.channels.find((c) => String(c.id) === t.id);
    else if (t.id && t.kind === 'role') found = st.groups.find((g) => g.name === t.id);
    if (!found) return { label: t.label, online: !st.connected };
    return { label: t.kind === 'user' ? found.nick : t.kind === 'channel' ? found.name : found.display, online: true };
  }

  /** Modifie une copie des profils (`fn` peut renvoyer `false` pour annuler), l'enregistre, puis relit le résultat normalisé. */
  function editProfiles(fn) {
    S.saveChain = S.saveChain.then(async () => {
      const copy = JSON.parse(JSON.stringify(profiles()));
      if (fn(copy) === false) return;
      const settings = {
        ...S.settings,
        whisper_profiles: copy.map(({ name, key, forced, servers, targets }) => ({ name, key: key || null, forced: !!forced, servers: servers || {}, targets: targets || [] })),
      };
      try {
        await invoke('save_settings', { settings });
      } catch (err) {
        errToast(err);
      }
      S.settings = await invoke('get_settings').catch(() => S.settings);
      S.whisperSig = '';
      renderWhisper();
    }).catch(errToast);
    return S.saveChain;
  }

  function suggestions(kind) {
    const st = S.state;
    if (kind === 'user') return st.users.filter((u) => u.session !== st.me).map((u) => u.nick);
    if (kind === 'channel') return st.channels.map((c) => c.name);
    return st.groups.map((g) => g.display);
  }

  /** Retrouve, parmi ce que le serveur annonce, le destinataire que l'utilisateur a tapé (nom, sans tenir compte de la casse). */
  function resolveTyped(kind, text) {
    const st = S.state;
    const eq = (a) => String(a).toLowerCase() === text.toLowerCase();
    if (kind === 'user') { const u = st.users.find((x) => x.session !== st.me && eq(x.nick)); return u && { kind, id: u.uid, label: u.nick }; }
    if (kind === 'channel') { const c = st.channels.find((x) => eq(x.name)); return c && { kind, id: String(c.id), label: c.name }; }
    const g = st.groups.find((x) => eq(x.display) || eq(x.name));
    return g && { kind, id: g.name, label: g.display };
  }

  function profileStatus(p, i) {
    const st = S.state;
    if (!st.connected) return { text: 'hors ligne', cls: 'text-slate-500' };
    const w = (st.whispers || []).find((x) => x.slot === i + 1);
    if (w && w.active) return { text: 'actif', cls: 'text-emerald-400' };
    if (!can('whisper')) return { text: 'droit manquant', cls: 'text-amber-400' };
    if (!targetsOf(p).length) return { text: 'aucun destinataire', cls: 'text-slate-500' };
    return { text: 'aucun destinataire en ligne', cls: 'text-slate-500' };
  }

  // ---- partage de profils : export / import JSON (sans les touches), destinataires du serveur courant seulement
  const SHARE_FORMAT = 'riftcom-whisper';
  const SHARE_MAX_BYTES = 64 * 1024;
  const SHARE_KINDS = ['user', 'channel', 'role'];
  S.shareOff = new Set(); // noms décochés (tout est coché par défaut)

  function renderShareList() {
    const box = $('whisper-share-list');
    if (!box) return;
    box.innerHTML = profiles().map((p, i) => `<label class="flex items-center gap-1.5 text-xs text-slate-300"><input type="checkbox" data-share="${i}" ${S.shareOff.has(p.name) ? '' : 'checked'} class="accent-sky-500"><span translate="no">${esc(p.name || '(sans nom)')}</span></label>`).join('')
      || '<span class="text-[11px] text-slate-500">Aucun profil à exporter.</span>';
  }

  function buildShare() {
    const fp = currentFp();
    if (!fp) throw new Error('Connecte-toi d\'abord à un serveur : les destinataires sont propres à chaque serveur.');
    const picked = profiles().filter((p) => !S.shareOff.has(p.name));
    if (!picked.length) throw new Error('Coche au moins un profil à exporter.');
    return JSON.stringify({
      format: SHARE_FORMAT,
      version: 1,
      server: fp,
      profiles: picked.map((p) => ({
        name: p.name,
        forced: !!p.forced,
        targets: ((p.servers && p.servers[fp]) || []).map((t) => ({ kind: t.kind, id: t.id || '', label: t.label || '' })),
      })),
    }, null, 2);
  }

  /** Lit et vérifie un fichier de partage. Renvoie { fp, profiles } ou lève une erreur lisible. Rien n'est exécuté ni interprété. */
  function parseShare(text) {
    if (!text.trim()) throw new Error('Rien à importer : colle le contenu d\'un fichier ou ouvre-le.');
    if (text.length > SHARE_MAX_BYTES) throw new Error('Fichier trop gros pour un fichier de profils.');
    let d;
    try { d = JSON.parse(text); } catch (_) { throw new Error('Ce n\'est pas un fichier JSON valide.'); }
    if (!d || typeof d !== 'object' || d.format !== SHARE_FORMAT) throw new Error('Ce n\'est pas un fichier de profils Riftcom.');
    if (d.version !== 1) throw new Error('Version de fichier non gérée.');
    if (typeof d.server !== 'string' || !/^[0-9A-Fa-f-]{8,80}$/.test(d.server)) throw new Error('Fichier invalide : serveur manquant.');
    if (!Array.isArray(d.profiles) || !d.profiles.length) throw new Error('Le fichier ne contient aucun profil.');
    if (d.profiles.length > MAX_PROFILES) throw new Error(`Trop de profils dans le fichier (maximum ${MAX_PROFILES}).`);
    const profs = d.profiles.map((p, i) => {
      const name = String((p && p.name) || '').trim().slice(0, 24);
      if (!name) throw new Error(`Profil ${i + 1} : nom manquant.`);
      const raw = Array.isArray(p.targets) ? p.targets : [];
      if (raw.length > 16) throw new Error(`Profil « ${name} » : trop de destinataires (maximum 16).`);
      const targets = raw.map((t) => {
        if (!t || !SHARE_KINDS.includes(t.kind)) throw new Error(`Profil « ${name} » : type de destinataire invalide.`);
        const id = typeof t.id === 'string' ? t.id.slice(0, 64) : '';
        const label = typeof t.label === 'string' ? t.label.slice(0, 64) : '';
        if (!id && !label) throw new Error(`Profil « ${name} » : destinataire vide.`);
        if (t.kind === 'user' && id && !/^[0-9a-f]{16}$/.test(id)) throw new Error(`Profil « ${name} » : identifiant d'utilisateur invalide.`);
        return { kind: t.kind, id, label };
      });
      return { name, forced: p.forced === true, targets };
    });
    return { fp: d.server, profiles: profs };
  }

  function shareResult(ok, text) {
    const el = $('whisper-import-result');
    el.textContent = text;
    el.className = `text-xs ${ok ? 'text-emerald-300' : 'text-rose-300'}`;
  }

  async function importShare() {
    let parsed;
    try { parsed = parseShare($('whisper-json').value); } catch (e) { shareResult(false, e.message); return; }
    const canForce = !S.state.connected || can('whisper_forced');
    const out = { added: 0, renamed: 0, skipped: 0, unforced: 0 };
    await editProfiles((ps) => {
      const taken = new Set(ps.map((p) => p.name.toLowerCase()));
      for (const imp of parsed.profiles) {
        if (ps.length >= MAX_PROFILES) { out.skipped += 1; continue; }
        let name = imp.name;
        for (let n = 2; taken.has(name.toLowerCase()); n += 1) {
          const suffix = ` (${n})`;
          name = imp.name.slice(0, 24 - suffix.length) + suffix;
        }
        if (name !== imp.name) out.renamed += 1;
        taken.add(name.toLowerCase());
        const forced = imp.forced && canForce;
        if (imp.forced && !forced) out.unforced += 1;
        ps.push({ name, key: null, forced, servers: { [parsed.fp]: imp.targets }, targets: [] });
        out.added += 1;
      }
      if (!out.added) return false;
    });
    const same = parsed.fp === currentFp();
    const parts = [`${out.added} profil(s) importé(s)${out.added ? ' sans touche : choisis-en une pour chacun' : ''}.`];
    if (out.renamed) parts.push(`${out.renamed} renommé(s) pour éviter un doublon.`);
    if (out.skipped) parts.push(`${out.skipped} ignoré(s) : maximum ${MAX_PROFILES} profils.`);
    if (out.unforced) parts.push(`${out.unforced} sans annonce forcée : tu n'as pas ce droit.`);
    if (out.added && !same) parts.push('Les destinataires sont ceux d\'un autre serveur : ils servent quand tu te connectes à celui-ci.');
    shareResult(out.added > 0, parts.join(' '));
    S.shareOff = new Set();
    renderShareList();
  }

  function renderWhisper() {
    if (S.view !== 'whisper') return;
    const st = S.state;
    const list = profiles();
    const sig = JSON.stringify([list, st.connected, st.whispers, st.whispering, st.permissions, S.capturing, S.captureTarget, S.whisperKind,
      st.users.map((u) => u.nick + u.uid), st.channels.map((c) => c.name), st.groups.map((g) => g.display), currentFp()]);
    if (sig === S.whisperSig) return;
    // On ne reconstruit pas la liste pendant qu'on y tape (ce serait perdre le curseur) : ce sera fait à la fin de la saisie.
    const a = document.activeElement;
    if (a && a.tagName === 'INPUT' && $('whisper-list').contains(a)) return;
    S.whisperSig = sig;
    const canForce = !st.connected || can('whisper_forced');
    $('whisper-list').innerHTML = list.map((p, i) => {
      const status = profileStatus(p, i);
      const holding = st.whispering === p.name;
      const kind = S.whisperKind[i] || 'user';
      const list_ = targetsOf(p);
      const chips = list_.map((t, j) => {
        const { label, online } = liveTarget(t);
        return `<span class="inline-flex items-center gap-1.5 text-[11px] px-2 py-1 rounded-md bg-bg-elevated border border-border-subtle text-slate-200 ${online ? '' : 'opacity-60'}" ${online ? '' : 'title="Pas en ligne pour le moment sur ce serveur : le profil le retrouvera tout seul à son retour"'}><span class="text-[9px] uppercase tracking-wide text-slate-500">${esc(KIND_LABEL[t.kind])}</span>${esc(label)}<button type="button" data-action="whisper-del-target" data-i="${i}" data-j="${j}" class="text-slate-400 hover:text-rose-400" title="Retirer">×</button></span>`;
      }).join('') || `<span class="text-[11px] text-slate-500">${st.connected ? '' : 'Connecte-toi à un serveur pour voir et modifier les destinataires de ce profil. '}Aucun destinataire : ajoutes-en un ci-dessous, ou fais un clic droit sur un utilisateur ou un salon.</span>`;
      const capturing = S.capturing && S.captureTarget === i;
      return `
        <div class="rounded-xl border ${holding ? 'border-violet-500/60 bg-violet-500/5' : 'border-border-subtle bg-bg-surface'} p-4 space-y-3" data-profile="${i}">
          <div class="flex items-center gap-3">
            <span class="w-6 h-6 rounded-md bg-violet-500/15 border border-violet-500/30 text-violet-300 text-[11px] font-bold flex items-center justify-center shrink-0">${i + 1}</span>
            <input data-field="name" data-i="${i}" value="${esc(p.name)}" maxlength="24" placeholder="Nom du profil" class="flex-1 min-w-0 bg-bg-base border border-border-strong rounded-lg px-2.5 py-1.5 text-sm text-slate-100 focus:outline-none focus:border-sky-500/60">
            <span class="text-[11px] font-mono ${status.cls}" title="Un profil est actif quand le serveur l'a enregistré : il faut le droit et au moins un destinataire en ligne">${holding ? 'en cours…' : status.text}</span>
            <button type="button" data-action="whisper-del" data-i="${i}" class="text-[11px] text-rose-400 hover:text-rose-300 shrink-0">Supprimer</button>
          </div>
          <div class="flex items-center gap-2">
            <span class="text-[11px] text-slate-400 w-14 shrink-0">Touche</span>
            <span class="flex-1 font-mono text-xs bg-bg-base border ${p.key ? 'border-border-strong' : 'border-amber-500/40'} rounded-lg px-2.5 py-1.5 text-slate-100">${capturing ? 'Appuie sur ta touche ou ta combinaison… (Échap : annuler)' : esc(keyLabel(p.key))}</span>
            <button type="button" data-action="whisper-key" data-i="${i}" ${S.capturing ? 'disabled' : ''} class="px-2.5 py-1.5 rounded-lg bg-bg-elevated hover:bg-bg-hover border border-border-subtle text-[11px] font-medium text-slate-200 disabled:opacity-60">Choisir…</button>
            ${p.key ? `<button type="button" data-action="whisper-key-clear" data-i="${i}" class="px-2.5 py-1.5 rounded-lg bg-bg-elevated hover:bg-bg-hover border border-border-subtle text-[11px] font-medium text-slate-300">Effacer</button>` : ''}
          </div>
          ${p.key ? '' : '<p class="text-[11px] text-amber-400/90 -mt-1">Sans touche, ce profil ne peut pas être utilisé.</p>'}
          <label class="flex items-center gap-2 text-xs ${canForce ? 'text-slate-300' : 'text-slate-600'}">
            <input type="checkbox" data-field="forced" data-i="${i}" ${p.forced ? 'checked' : ''} ${canForce ? '' : 'disabled'} class="accent-sky-500">
            Annonce forcée (audible même casque coupé)${canForce ? '' : ' — droit manquant'}
          </label>
          <div class="flex flex-wrap gap-1.5">${chips}</div>
          <div class="flex items-center gap-2">
            <select data-field="kind" data-i="${i}" class="bg-bg-base border border-border-strong rounded-lg px-2 py-1.5 text-xs text-slate-200">
              ${Object.entries(KIND_LABEL).map(([k, l]) => `<option value="${k}" ${k === kind ? 'selected' : ''}>${l}</option>`).join('')}
            </select>
            <input data-field="target" data-i="${i}" list="dl-${i}" maxlength="48" placeholder="${kind === 'user' ? 'Pseudo' : kind === 'channel' ? 'Nom du salon' : 'Nom du rôle'}" class="flex-1 min-w-0 bg-bg-base border border-border-strong rounded-lg px-2.5 py-1.5 text-xs text-slate-100 focus:outline-none focus:border-sky-500/60">
            <datalist id="dl-${i}">${suggestions(kind).map((x) => `<option value="${esc(x)}"></option>`).join('')}</datalist>
            <button type="button" data-action="whisper-add-target" data-i="${i}" class="px-3 py-1.5 rounded-lg bg-bg-elevated hover:bg-bg-hover border border-border-subtle text-[11px] font-medium text-slate-200">Ajouter</button>
          </div>
        </div>`;
    }).join('') || '<div class="rounded-xl border border-dashed border-border-strong p-8 text-center text-xs text-slate-400">Aucun profil pour le moment.<br>Crée-en un avec « + Nouveau profil », ou fais un clic droit sur un utilisateur ou un salon.</div>';
    renderShareList();
    $('whisper-note').textContent = `${list.length}/${MAX_PROFILES} profils. Chaque touche doit être différente, et différente de celle du push-to-talk.`;
  }

  function addWhisperTarget(i) {
    const input = document.querySelector(`[data-field="target"][data-i="${i}"]`);
    const value = input ? input.value.trim() : '';
    const kind = S.whisperKind[i] || 'user';
    if (!value) return;
    if (!S.state.connected) { toast('Chuchotements', 'Connecte-toi à un serveur pour ajouter un destinataire.', 'error'); return; }
    const target = resolveTyped(kind, value);
    if (!target) { toast('Chuchotements', `« ${value} » est introuvable sur ce serveur : choisis un nom dans la liste.`, 'error'); return; }
    editProfiles((ps) => {
      const p = ps[i];
      if (!p) return false;
      const list = targetsFor(p);
      if (list.length >= MAX_TARGETS) { toast('Chuchotements', `${MAX_TARGETS} destinataires au plus par profil.`, 'error'); return false; }
      if (hasTarget(p, target.kind, target.id, target.label)) return false;
      list.push(target);
    });
  }

  function addProfile(initial = {}) {
    if (profiles().length >= MAX_PROFILES) { toast('Chuchotements', `${MAX_PROFILES} profils au plus.`, 'error'); return Promise.resolve(false); }
    return editProfiles((ps) => {
      if (ps.length >= MAX_PROFILES) return false;
      const { targets: first, ...rest } = initial;
      const p = { name: `Profil ${ps.length + 1}`, key: null, forced: false, servers: {}, targets: [], ...rest };
      if (first && first.length) p.servers[currentFp()] = first;
      ps.push(p);
    }).then(() => true);
  }

  // ---- menu contextuel (clic droit sur un utilisateur ou un salon)

  /** Destinataires de chuchotement que ce clic droit propose. */
  function whisperSections(t) {
    const st = S.state;
    const out = [];
    if (!can('whisper')) return out;
    if (t.type === 'user') {
      const u = st.users.find((x) => x.session === t.id);
      if (!u || u.session === st.me) return out;
      out.push({ kind: 'user', id: u.uid, name: u.nick, label: `Chuchoter à ${u.nick}` });
      const r = topRole(u);
      if (r) out.push({ kind: 'role', id: r.name, name: r.display, label: `Chuchoter au rôle ${r.display}` });
    } else {
      const ch = channelById(t.id);
      if (ch) out.push({ kind: 'channel', id: String(ch.id), name: ch.name, label: `Chuchoter au salon ${ch.name}` });
    }
    return out;
  }

  const CTX_ITEM = 'w-full flex items-center gap-2 px-3 py-1.5 hover:bg-bg-elevated text-left';

  // ---- actions groupées : profils de chuchotement et rôles, sur une sélection, un salon ou une personne

  /** Rôles que je peux donner ou retirer : de rang strictement inférieur au mien. */
  const assignableRoles = () => (S.state.groups || []).filter((g) => g.priority < S.state.my_priority).sort((a, b) => (a.display || a.name).localeCompare(b.display || b.name, 'fr'));

  /** Personnes visées par ce clic droit : la sélection (si on clique dedans), la personne, ou celles présentes dans le salon. */
  function bulkUsers(t) {
    const st = S.state;
    if (t.type === 'selection') return multiUsers();
    if (t.type === 'channel') return st.users.filter((u) => u.channel === t.id);
    const u = st.users.find((x) => x.session === t.id);
    if (!u) return [];
    return S.multi.size > 1 && S.multi.has(u.session) ? multiUsers() : [u];
  }

  function bulkRows(t, flip) {
    const users = bulkUsers(t);
    if (!users.length) return [];
    const st = S.state, ps = profiles();
    const sub = (label, items) => `<div class="relative group">
        <button type="button" role="menuitem" aria-haspopup="true" data-action="ctx-noop" class="${CTX_ITEM} justify-between"><span class="truncate">${label}</span><span class="text-slate-500 shrink-0">▸</span></button>
        <div class="hidden group-hover:block group-focus-within:block absolute top-0 ${flip ? 'right-full' : 'left-full'} min-w-[210px] max-w-[280px] bg-bg-surface border border-border-strong rounded-xl shadow-2xl py-1.5">${items}</div>
      </div>`;
    const out = [];
    const others = users.filter((u) => u.session !== st.me);
    // un clic droit sur une seule personne garde son menu de chuchotement habituel
    if ((t.only || 'prof') === 'prof' && can('whisper') && others.length && (t.type !== 'user' || others.length > 1)) {
      const items = ps.map((p, i) => `<button type="button" role="menuitem" data-action="ctx-bulk-prof" data-i="${i}" class="${CTX_ITEM}"><span class="truncate">${esc(p.name)}</span></button>`).join('')
        + (ps.length < MAX_PROFILES ? `${ps.length ? '<div class="my-1 border-t border-border-subtle"></div>' : ''}<button type="button" role="menuitem" data-action="ctx-bulk-new" class="${CTX_ITEM} text-sky-300"><span class="truncate">Nouveau profil avec ces personnes</span></button>` : '');
      out.push(sub(`<span class="text-violet-400">◉</span> Ajouter à un profil de chuchotement (${others.length})`, items));
    }
    const roles = assignableRoles();
    if ((t.only || 'role') === 'role' && can('manage_groups') && roles.length) {
      const dot = (g) => `<span class="role-dot w-2 h-2 rounded-full shrink-0" style="background:${safeColor(g.color)}"></span>`;
      const mk = (act) => roles.map((g) => `<button type="button" role="menuitem" data-action="${act}" data-role="${esc(g.name)}" class="${CTX_ITEM}">${dot(g)}<span translate="no" class="truncate">${esc(g.display || g.name)}</span></button>`).join('');
      out.push(sub(`Donner un rôle (${users.length})`, mk('ctx-role-add')), sub(`Retirer un rôle (${users.length})`, mk('ctx-role-del')));
    }
    return out;
  }

  function ctxHtml(t, flip) {
    const st = S.state;
    const ps = profiles();
    const rows = [];
    if (t.type === 'selection') return bulkRows(t, flip).join('');
    const newChannel = (parent, label) => `<button type="button" role="menuitem" data-action="ctx-chan-new" data-parent="${parent}" class="${CTX_ITEM} text-sky-300"><span class="w-3 shrink-0">+</span><span>${label}</span></button>`;
    if (t.type === 'tree') return can('manage_channels') ? newChannel('', 'Nouveau salon…') : '';
    for (const sec of whisperSections(t)) {
      const items = ps.map((p, i) => {
        const on = hasTarget(p, sec.kind, sec.id, sec.name);
        return `<button type="button" role="menuitem" data-action="ctx-toggle" data-i="${i}" data-kind="${sec.kind}" data-id="${esc(sec.id)}" data-name="${esc(sec.name)}" class="${CTX_ITEM}"><span class="w-3 text-emerald-400 shrink-0">${on ? '✓' : ''}</span><span class="truncate flex-1">${esc(p.name)}</span><span class="font-mono text-[10px] text-slate-500 shrink-0">${esc(p.key ? keyLabel(p.key) : '')}</span></button>`;
      }).join('');
      const create = ps.length < MAX_PROFILES
        ? `<button type="button" role="menuitem" data-action="ctx-new" data-kind="${sec.kind}" data-id="${esc(sec.id)}" data-name="${esc(sec.name)}" class="${CTX_ITEM} text-sky-300"><span class="w-3 shrink-0">+</span><span>Nouveau profil avec ce destinataire</span></button>` : '';
      rows.push(`<div class="relative group">
        <button type="button" role="menuitem" aria-haspopup="true" data-action="ctx-noop" class="${CTX_ITEM} justify-between"><span class="truncate"><span class="text-violet-400">◉</span> ${esc(sec.label)}</span><span class="text-slate-500 shrink-0">▸</span></button>
        <div class="hidden group-hover:block group-focus-within:block absolute top-0 ${flip ? 'right-full' : 'left-full'} min-w-[210px] max-w-[280px] bg-bg-surface border border-border-strong rounded-xl shadow-2xl py-1.5">${items}${items && create ? '<div class="my-1 border-t border-border-subtle"></div>' : ''}${create}</div>
      </div>`);
    }
    if (!t.whisperOnly) {
      if (t.type === 'user') {
        const u = st.users.find((x) => x.session === t.id);
        if (u && u.session === st.me) {
          if (rows.length) rows.push('<div class="my-1 border-t border-border-subtle"></div>');
          rows.push(`<button type="button" role="menuitem" data-action="ctx-edit-nick" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Changer mon pseudo…</button>`);
          rows.push(`<button type="button" role="menuitem" data-action="ctx-avatar-set" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Changer mon avatar…</button>`);
          if (u.avatar) rows.push(`<button type="button" role="menuitem" data-action="ctx-avatar-clear" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Retirer mon avatar</button>`);
        }
        if (u && u.session !== st.me) {
          if (rows.length) rows.push('<div class="my-1 border-t border-border-subtle"></div>');
          if (!isMine(u)) rows.push(`<button type="button" role="menuitem" data-action="ctx-dm" class="${CTX_ITEM}"><span class="w-3 text-sky-400 shrink-0">✉</span>Envoyer un message privé…</button>`);
          rows.push(`<button type="button" role="menuitem" data-action="ctx-mute" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>${u.local_muted ? 'Rétablir le son chez moi' : 'Couper chez moi'}</button>`);
          const above = st.my_priority > userPriority(u);
          const admin = [];
          const group = actionTargets(u);
          const many = group.length > 1 ? ` (${group.length} sélectionnés)` : '';
          if (can('move_users') && above) admin.push(`<button type="button" role="menuitem" data-action="ctx-move" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Déplacer vers…${many}</button>`);
          if (can('mute_users') && above) admin.push(`<button type="button" role="menuitem" data-action="ctx-silence" class="${CTX_ITEM} text-amber-300"><span class="w-3 shrink-0"></span>${u.silenced ? 'Rendre la parole' : 'Réduire au silence'}${many}</button>`);
          if (can('rename_users') && above) admin.push(`<button type="button" role="menuitem" data-action="ctx-rename" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Renommer…</button>`);
          if (can('kick') && above) admin.push(`<button type="button" role="menuitem" data-action="ctx-kick" class="${CTX_ITEM} text-amber-300"><span class="w-3 shrink-0"></span>Exclure…</button>`);
          if (can('ban') && above) admin.push(`<button type="button" role="menuitem" data-action="ctx-ban" class="${CTX_ITEM} text-rose-300"><span class="w-3 shrink-0"></span>Bannir…</button>`);
          if (admin.length) rows.push('<div class="my-1 border-t border-border-subtle"></div>', ...admin);
        }
      } else {
        const ch = channelById(t.id);
        if (ch && ch.id !== st.current_channel) rows.push(`<button type="button" role="menuitem" data-action="ctx-join" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Rejoindre ce salon</button>`);
        const adminRows = [];
        if (ch && can('manage_channels')) adminRows.push(newChannel('', 'Nouveau salon…'), newChannel(ch.id, 'Ajouter un sous-salon…'));
        const picked = movableSelection();
        if (ch && can('move_users') && picked.length) adminRows.push(`<button type="button" role="menuitem" data-action="ctx-move-here" class="${CTX_ITEM}"><span class="w-3 shrink-0"></span>Déplacer ici : ${picked.length} sélectionné${picked.length > 1 ? 's' : ''}</button>`);
        if (ch && can('move_users')) {
          const roles = movableRoles(ch.id);
          if (roles.length) {
            const items = roles.map((r) => `<button type="button" role="menuitem" data-action="ctx-move-group" data-group="${esc(r.name)}" class="${CTX_ITEM} justify-between"><span class="truncate" style="color:${readableColor(r.color)}">${esc(r.display)}</span><span class="text-slate-500 shrink-0 text-[10px]">${r.count} personne${r.count > 1 ? 's' : ''}</span></button>`).join('');
            adminRows.push(`<div class="relative group">
              <button type="button" role="menuitem" aria-haspopup="true" data-action="ctx-noop" class="${CTX_ITEM} justify-between"><span class="flex items-center gap-2 truncate"><span class="w-3 shrink-0"></span>Déplacer un rôle ici</span><span class="text-slate-500 shrink-0">▸</span></button>
              <div class="hidden group-hover:block group-focus-within:block absolute top-0 ${flip ? 'right-full' : 'left-full'} min-w-[210px] max-w-[280px] bg-bg-surface border border-border-strong rounded-xl shadow-2xl py-1.5">${items}</div>
            </div>`);
          }
        }
        if (ch && can('mute_users')) {
          adminRows.push(`<button type="button" role="menuitem" data-action="ctx-chan-silence" data-on="1" class="${CTX_ITEM} text-amber-300"><span class="w-3 shrink-0"></span>Réduire au silence les occupants</button>`);
          adminRows.push(`<button type="button" role="menuitem" data-action="ctx-chan-silence" data-on="0" class="${CTX_ITEM} text-emerald-300"><span class="w-3 shrink-0"></span>Rendre la parole aux occupants</button>`);
        }
        if (adminRows.length) rows.push('<div class="my-1 border-t border-border-subtle"></div>', ...adminRows);
      }
      const bulk = bulkRows(t, flip);
      if (bulk.length) rows.push('<div class="my-1 border-t border-border-subtle"></div>', ...bulk);
    }
    return rows.join('');
  }

  function openCtx(t, x, y) {
    const menu = $('ctx-menu');
    const width = 240;
    const flip = x + width + 230 > window.innerWidth; // pas de place à droite : les sous-menus s'ouvrent à gauche
    const html = ctxHtml(t, flip);
    if (!html) { closeCtx(); return false; }
    S.ctx = t;
    menu.innerHTML = html;
    menu.classList.remove('hidden');
    const r = menu.getBoundingClientRect();
    const w = r.width || width;
    const h = r.height || 0;
    menu.style.left = `${Math.max(8, Math.min(x, window.innerWidth - w - 8))}px`;
    menu.style.top = `${Math.max(8, Math.min(y, window.innerHeight - h - 8))}px`;
    return true;
  }

  function closeCtx() {
    if (!S.ctx && $('ctx-menu').classList.contains('hidden')) return;
    S.ctx = null;
    $('ctx-menu').classList.add('hidden');
    $('ctx-menu').innerHTML = '';
  }

  function ctxTargetUser() {
    return S.ctx && S.ctx.type === 'user' ? S.state.users.find((u) => u.session === S.ctx.id) : null;
  }

  /** Ajoute les personnes visées (sauf soi) aux destinataires d'un profil de chuchotement, dans la limite de MAX_TARGETS. */
  function bulkToProfile(t, i) {
    const users = bulkUsers(t).filter((u) => u.session !== S.state.me && u.uid);
    if (!users.length) return;
    const mine = users.map((u) => ({ kind: 'user', id: u.uid, label: u.nick }));
    if (i < 0) {
      const first = mine.slice(0, MAX_TARGETS);
      const ch = t.type === 'channel' ? channelById(t.id) : null;
      const name = (ch ? ch.name : 'Sélection').slice(0, 24);
      addProfile({ name, targets: first }).then((ok) => {
        if (!ok) return;
        const cut = mine.length - first.length;
        toast('Profil créé', cut
          ? `« ${name} » créé avec ${first.length} destinataires (${cut} ignorés : ${MAX_TARGETS} destinataires au plus). Choisis-lui une touche dans le menu Whisper.`
          : `« ${name} » créé avec ${first.length} destinataires. Choisis-lui une touche dans le menu Whisper.`, 'success');
      });
      return;
    }
    let added = 0, skipped = 0, already = 0, pname = '';
    editProfiles((ps) => {
      const p = ps[i];
      if (!p) return false;
      pname = p.name;
      const list = targetsFor(p);
      for (const tg of mine) {
        if (hasTarget(p, tg.kind, tg.id, tg.label)) { already++; continue; }
        if (list.length >= MAX_TARGETS) { skipped++; continue; }
        list.push(tg); added++;
      }
      if (!added) return false;
    }).then(() => {
      if (!pname) return;
      if (!added) toast('Chuchotements', `Rien à ajouter à « ${pname} » : tous y sont déjà, ou la limite de ${MAX_TARGETS} destinataires est atteinte.`, 'error');
      else if (already || skipped) toast('Chuchotements', `Ajoutés à « ${pname} » : ${added}. Déjà présents : ${already}. Ignorés (limite de ${MAX_TARGETS} destinataires par profil) : ${skipped}.`, skipped ? 'info' : 'success');
      else toast('Chuchotements', `Ajoutés à « ${pname} » : ${added}.`, 'success');
    });
  }

  /** Donne ou retire un rôle à toutes les personnes visées ; le serveur revérifie chaque demande (refus : message du serveur). */
  async function bulkRole(t, group, member) {
    const g = groupByName(group);
    if (!g) return;
    const all = bulkUsers(t);
    const todo = all.filter((u) => (u.groups || []).includes(group) !== member);
    const same = all.length - todo.length;
    const name = g.display || g.name;
    if (!todo.length) { toast('Rôles', member ? `Rien à faire : tout le monde a déjà le rôle « ${name} ».` : `Rien à faire : personne n'a le rôle « ${name} ».`, 'info'); return; }
    let failed = 0;
    await Promise.all(todo.map((u) => invoke('set_group', { session: u.session, group, member }).catch((e) => { failed++; errToast(e); })));
    const done = todo.length - failed;
    if (!done) return;
    if (member) toast('Rôles', same ? `Rôle « ${name} » donné. Personnes concernées : ${done} ; ${same} l'avaient déjà.` : `Rôle « ${name} » donné. Personnes concernées : ${done}.`, 'success');
    else toast('Rôles', same ? `Rôle « ${name} » retiré. Personnes concernées : ${done} ; ${same} ne l'avaient pas.` : `Rôle « ${name} » retiré. Personnes concernées : ${done}.`, 'success');
  }

  function onCtxAction(action, el) {
    const t = S.ctx;
    const u = ctxTargetUser();
    closeCtx();
    switch (action) {
      case 'ctx-toggle': {
        const i = Number(el.dataset.i);
        const { kind, id, name } = el.dataset;
        let added = false;
        editProfiles((ps) => {
          const p = ps[i];
          if (!p) return false;
          const list = targetsFor(p);
          const at = list.findIndex((x) => sameTarget(x, kind, id, name));
          if (at >= 0) { list.splice(at, 1); return; }
          if (list.length >= MAX_TARGETS) { toast('Chuchotements', `${MAX_TARGETS} destinataires au plus par profil.`, 'error'); return false; }
          list.push({ kind, id, label: name });
          added = true;
        }).then(() => {
          const p = profiles()[i];
          if (p) toast('Chuchotements', added ? `${name} ajouté à « ${p.name} ».` : `${name} retiré de « ${p.name} ».`, added ? 'success' : 'info');
        });
        break;
      }
      case 'ctx-new': {
        const { kind, id, name } = el.dataset;
        addProfile({ name: name.slice(0, 24), targets: [{ kind, id, label: name }] }).then((ok) => {
          if (ok) toast('Profil créé', `« ${name.slice(0, 24)} » : choisis-lui une touche dans le menu Whisper.`, 'success');
        });
        break;
      }
      case 'ctx-dm': if (u) openDm(u.uid, u.nick); break;
      case 'ctx-mute': if (u) invoke('set_user_muted', { session: u.session, muted: !u.local_muted }).catch(errToast); break;
      case 'ctx-chan-new': openChannelEditor(0, el.dataset.parent === '' ? null : Number(el.dataset.parent)); break;
      case 'ctx-rename': if (u) adminRename(u); break;
      case 'ctx-kick': if (u) adminKick(u); break;
      case 'ctx-ban': if (u) adminBan(u); break;
      case 'ctx-join': if (t && t.type === 'channel') onChannelClick(t.id); break;
      case 'ctx-move': if (u) openMovePicker(actionTargets(u)); break;
      case 'ctx-silence': if (u) silenceUsers(actionTargets(u), !u.silenced); break;
      case 'ctx-move-here': if (t && t.type === 'channel') moveUsersTo(movableSelection(), t.id); break;
      case 'ctx-edit-nick': editNick(); break;
      case 'ctx-avatar-set': pickAvatar(); break;
      case 'ctx-avatar-clear': clearAvatar(); break;
      case 'ctx-move-group': if (t && t.type === 'channel') moveGroupTo(el.dataset.group, t.id); break;
      case 'ctx-chan-silence': if (t && t.type === 'channel') silenceChannel(t.id, el.dataset.on === '1'); break;
      case 'ctx-bulk-prof': case 'ctx-bulk-new': if (t) bulkToProfile(t, action === 'ctx-bulk-new' ? -1 : Number(el.dataset.i)); break;
      case 'ctx-role-add': case 'ctx-role-del': if (t) bulkRole(t, el.dataset.role, action === 'ctx-role-add'); break;
    }
  }

  // ---- soundboard. La grille est dans le moteur (soundboard.json) ; chaque modification est enregistrée tout de suite.
  const BOARD_MAX_S = 30; // sans le droit « Sons longs »
  const BOARD_LONG_S = 300;
  /** Au-delà de 30 secondes, il faut un droit que les serveurs trop anciens ne connaissent pas. */
  function checkLongSound(seconds) {
    if (seconds <= BOARD_MAX_S || can('long_sounds')) return;
    throw new Error(isNewerVersion(PERM_SINCE.long_sounds, S.state.server_version || '0')
      ? `Ce son dépasse 30 secondes : ce serveur doit d'abord passer à la version ${PERM_SINCE.long_sounds}.`
      : 'Ce son dépasse 30 secondes : ton rôle sur ce serveur n\'a pas le droit « Sons longs ».');
  }
  const DEST_NONE = 255;
  const padAt = (row, col) => S.board && S.board.pads.find((p) => p.row === row && p.col === col);
  const selectedPad = () => S.boardSel && padAt(S.boardSel.row, S.boardSel.col);
  /** Touches déjà prises par la parole, les raccourcis et les profils : elles l'emportent sur celles du soundboard. */
  const takenKeys = () => [S.settings.ptt_enabled && S.settings.ptt_key, S.settings.mute_key, S.settings.deafen_key, S.settings.tab_key, ...profiles().map((p) => p.key)].filter(Boolean);

  function editBoard(change) {
    if (!S.board) return Promise.resolve();
    change(S.board);
    const wanted = JSON.parse(JSON.stringify(S.board));
    const n = S.boardVer = (S.boardVer || 0) + 1;
    renderBoard();
    S.boardChain = (S.boardChain || Promise.resolve()).then(() => invoke('save_board', { board: wanted })).then((b) => {
      if (n === S.boardVer) { S.board = b; renderBoard(); } // une modification plus récente est en route : ne pas l'écraser
    }).catch(errToast);
    return S.boardChain;
  }
  function editPad(change) {
    const sel = S.boardSel;
    if (!sel || !S.board) return Promise.resolve();
    return editBoard((b) => {
      let p = padAt(sel.row, sel.col);
      if (!p) { p = { row: sel.row, col: sel.col, name: '', color: '#38bdf8', file: '', sound: '', dest: 0, key: null, volume: 80, cut_mic: true }; b.pads.push(p); }
      change(p);
    });
  }
  async function setPadFile(file) {
    const sel = S.boardSel;
    try {
      const sound = await invoke('add_board_sound', { data: await readSoundFile(file, BOARD_LONG_S, checkLongSound) });
      if (S.boardSel !== sel) return; // une autre case a été choisie pendant la lecture du fichier
      await editPad((p) => { p.sound = sound; p.file = file.name; if (!p.name) p.name = file.name.replace(/\.[^.]+$/, '').slice(0, 30); });
      S.boardFormSig = '';
      renderBoard();
    } catch (err) { toast('Soundboard', err.message || String(err), 'error'); }
  }
  function setPadKey(key) {
    const cur = selectedPad();
    if (takenKeys().includes(key) || S.board.pads.some((p) => p !== cur && p.key === key)) {
      toast('Touche déjà utilisée', 'Cette touche sert déjà ailleurs : choisis-en une autre.', 'error');
    } else editPad((p) => { p.key = key; });
  }
  function clickPad(row, col) {
    if (S.boardEdit) { S.boardSel = { row, col }; renderBoard(); return; }
    const p = padAt(row, col);
    if (p && p.sound) invoke('play_pad', { row, col, solo: !!S.boardSolo }).catch(errToast);
    else toast('Soundboard', 'Cette case n\'a pas encore de son : clique sur « Modifier » pour lui en donner un.', 'info');
  }
  /** Depuis les réglages d'une case, une fois sa dernière modification enregistrée. */
  function playSelected(solo) {
    const sel = S.boardSel;
    if (sel) (S.boardChain || Promise.resolve()).then(() => invoke('play_pad', { row: sel.row, col: sel.col, solo })).catch(errToast);
  }
  function clearPad() {
    const sel = S.boardSel;
    if (sel) editBoard((b) => { b.pads = b.pads.filter((p) => p.row !== sel.row || p.col !== sel.col); });
  }
  async function importBoard(file) {
    const run = async () => {
      S.board = await invoke('import_board', { text: await file.text() });
      S.boardVer = (S.boardVer || 0) + 1;
      S.boardSel = null;
      renderBoard();
      const todo = S.board.pads.filter((p) => p.dest === DEST_NONE).length;
      toast('Soundboard', todo ? `Grille importée. Cases dont la destination est à choisir : ${todo}.` : 'Grille importée.', 'success');
    };
    if (!S.board || !S.board.pads.length) { run().catch(errToast); return; }
    openPrompt({ title: 'Importer une grille', intro: 'Ta grille actuelle sera remplacée. Exporte-la d\'abord si tu veux la garder (les touches n\'y figurent pas).', ok: 'Remplacer', danger: true, confirmOnly: true, run });
  }
  function onSound(d) {
    S.playing = d ? { ...d, t0: performance.now() } : null;
    renderBoard();
  }

  function destLabel(p) {
    if (p.dest === 0) return '<span class="truncate">Mon salon</span>';
    const w = profiles()[p.dest - 1];
    return w ? `<span translate="no" class="truncate">${esc(w.name)}</span>` : '<span class="truncate text-amber-300">Destination à choisir</span>';
  }

  function renderBoard() {
    if (S.view !== 'board') return;
    if (!S.board) {
      if (!S.boardLoading) {
        S.boardLoading = true;
        invoke('get_board').then((b) => { S.board = b; renderBoard(); }).catch(errToast).finally(() => { S.boardLoading = false; });
      }
      return;
    }
    const b = S.board;
    const taken = takenKeys();
    // L'état arrive chaque seconde : on ne redessine que ce qui a changé (sinon un clic en cours serait perdu).
    const sig = JSON.stringify([b, S.boardEdit, S.boardSel, S.boardSolo, S.playing, profiles().map((p) => p.name), taken]);
    if (sig !== S.boardSig) {
      S.boardSig = sig;
      for (const [id, on] of [['board-edit', S.boardEdit], ['board-solo', S.boardSolo]]) $(id).setAttribute('aria-pressed', String(!!on));
      $('board-edit').textContent = S.boardEdit ? 'Terminer' : 'Modifier';
      $('board-tools').classList.toggle('hidden', !S.boardEdit);
      $('board-cols').value = b.cols;
      $('board-rows').value = b.rows;
      const cells = [];
      for (let row = 0; row < b.rows; row++) for (let col = 0; col < b.cols; col++) cells.push(padCell(row, col, taken));
      const focus = document.activeElement && document.activeElement.closest('.pad');
      $('board-grid').style.setProperty('--cols', b.cols);
      $('board-grid').innerHTML = cells.join('');
      if (focus) { const again = document.querySelector(`.pad[data-row="${focus.dataset.row}"][data-col="${focus.dataset.col}"]`); if (again) again.focus(); }
      const cur = S.playing && padAt(S.playing.row, S.playing.col);
      $('board-status').innerHTML = cur ? `<span translate="no" class="text-slate-200 font-semibold">${esc(cur.name)}</span> <span>${S.playing.solo ? 'Toi seul l\'entends' : cur.cut_mic ? 'En cours, ton micro est coupé' : 'En cours, ton micro reste ouvert'}</span>` : '';
      $('board-hint').textContent = S.boardEdit ? (S.boardSel ? '' : 'Clique sur une case pour la régler.')
        : S.boardSolo ? 'Écoute seule : un clic sur une case ne l\'envoie à personne.'
        : b.pads.length ? 'Clique sur une case pour envoyer le son à sa destination. La touche est facultative ; elle fonctionne aussi quand un jeu est au premier plan.' : 'Ta grille est vide : clique sur « Modifier », puis sur une case.';
    }
    renderPadForm();
  }

  function padCell(row, col, taken) {
    const p = padAt(row, col);
    const at = `type="button" data-action="pad" data-row="${row}" data-col="${col}"`;
    const sel = S.boardEdit && S.boardSel && S.boardSel.row === row && S.boardSel.col === col ? ' selected' : '';
    if (!p) return `<button ${at} class="pad pad-empty text-slate-500${sel}" aria-label="Case vide">${S.boardEdit ? '+' : ''}</button>`;
    const pl = S.playing && S.playing.row === row && S.playing.col === col ? S.playing : null;
    const off = p.key && taken.includes(p.key);
    const key = p.key ? `<span class="pad-key font-mono${off ? ' off' : ''}"${off ? ` title="${esc(window.OVi18n.t('Cette touche sert déjà ailleurs : choisis-en une autre.'))}"` : ''}>${esc(keyLabel(p.key))}</span>` : '';
    const bar = pl ? `<span class="pad-bar" style="animation-duration:${pl.seconds}s;animation-delay:-${((performance.now() - pl.t0) / 1000).toFixed(2)}s"></span>` : '';
    return `<button ${at} class="pad text-ink${sel}${pl ? ' playing' : ''}" style="--pad:${safeColor(p.color)}">
      <span translate="no" class="pad-name" title="${esc(p.name || p.file)}">${esc(p.name || p.file || '…')}</span>
      <span class="pad-info text-slate-300">${key}${p.sound ? destLabel(p) : '<span class="truncate text-amber-300">Aucun son</span>'}</span>${bar}</button>`;
  }

  function renderPadForm() {
    const on = !!(S.boardEdit && S.boardSel);
    $('board-form').classList.toggle('hidden', !on);
    if (!on) { S.boardFormSig = ''; return; }
    const p = selectedPad() || { name: '', color: '#38bdf8', file: '', sound: '', dest: 0, key: null, volume: 80, cut_mic: true };
    const capturing = S.capturing && S.captureTarget === 'pad';
    const sig = JSON.stringify([S.boardSel, p, profiles().map((w) => w.name), capturing]);
    if (sig === S.boardFormSig) return;
    S.boardFormSig = sig;
    const put = (id, v) => { if (document.activeElement !== $(id)) $(id).value = v; }; // ne pas toucher au champ en cours de saisie
    put('pad-name', p.name);
    put('pad-color', safeColor(p.color));
    put('pad-volume', p.volume);
    $('pad-volume-label').textContent = `${p.volume} %`;
    $('pad-cut').checked = p.cut_mic;
    $('pad-file-name').textContent = p.file || p.name;
    $('pad-file-name').classList.toggle('hidden', !p.sound);
    $('pad-file-none').classList.toggle('hidden', !!p.sound);
    $('pad-dest').innerHTML = '<option value="0">Mon salon</option>'
      + profiles().map((w, i) => `<option value="${i + 1}" translate="no">Whisper : ${esc(w.name)}</option>`).join('')
      + (p.dest > profiles().length ? '<option value="255">Destination à choisir</option>' : '');
    $('pad-dest').value = String(p.dest > profiles().length ? DEST_NONE : p.dest);
    $('pad-key').textContent = capturing ? 'Appuie sur ta touche…' : keyLabel(p.key);
  }

  function setView(v) {
    closeCtx();
    if (v === 'board' && !canBoard()) return;
    if (v === 'admin' && !canAdmin()) { toast('Admin Node', 'Réservé aux administrateurs du serveur.', 'info'); return; }
    S.view = v;
    S.adminSig = '';
    S.whisperSig = '';
    if (v === 'admin' && can('ban') && !can('manage_channels') && !can('manage_groups')) requestBans();
    if (v === 'voice' && S.tab !== 'channel' && S.dms.has(S.tab)) S.dms.get(S.tab).unread = 0;
    render();
    renderTabs();
  }

  // ------------------------------------------------------------------ nouvelles versions

  const RELEASES_REPO = 'caterkiller2006/riftcom'; // dépôt GitHub (propriétaire/nom) où sont publiées les versions
  const versionParts = (v) => String(v).replace(/^v/i, '').split('-')[0].split('.').map((n) => parseInt(n, 10) || 0);
  function isNewerVersion(a, b) {
    const x = versionParts(a), y = versionParts(b);
    for (let i = 0; i < Math.max(x.length, y.length); i++) {
      const d = (x[i] || 0) - (y[i] || 0);
      if (d !== 0) return d > 0;
    }
    return false;
  }

  /** Interroge GitHub pour la dernière version publiée. À l'ouverture : une fois par heure au plus ; ensuite une fois par jour ; manuel : toujours. */
  async function checkUpdates(manual, hours = 23) {
    const out = $('set-update-result');
    const say = (m) => { if (manual) out.textContent = m; };
    if (!manual) {
      if (S.settings.check_updates === false) return;
      try {
        const last = Number(localStorage.getItem('riftcom.updateCheck') || 0);
        if (Date.now() - last < hours * 3600 * 1000) return;
      } catch (_) { /* pas de stockage : on vérifie à chaque lancement */ }
    }
    say('Vérification…');
    try {
      const ctl = new AbortController();
      const timer = setTimeout(() => ctl.abort(), 8000);
      const r = await fetch(`https://api.github.com/repos/${RELEASES_REPO}/releases/latest`, { headers: { Accept: 'application/vnd.github+json' }, signal: ctl.signal });
      clearTimeout(timer);
      if (r.status === 404) { say('Aucune version publiée pour le moment.'); return; }
      if (!r.ok) throw new Error(String(r.status));
      try { localStorage.setItem('riftcom.updateCheck', String(Date.now())); } catch (_) { /* tant pis */ } // « fait aujourd'hui » seulement après une vraie réponse
      const rel = await r.json();
      const version = String(rel.tag_name || '').replace(/^v/i, '');
      const current = $('app-version').textContent.replace(/^v/i, '');
      if (!/^\d+(\.\d+)*$/.test(version)) throw new Error('version');
      const prefix = `https://github.com/${RELEASES_REPO}/`;
      const url = typeof rel.html_url === 'string' && rel.html_url.startsWith(prefix) ? rel.html_url : `${prefix}releases/latest`;
      if (!isNewerVersion(version, current)) { say(`Tu as la dernière version (${current}).`); return; }
      if (!S.update || !S.update.step) S.update = { version, url }; // téléchargement en cours ou prêt : on garde son état
      say(`La version ${version} est disponible.`);
      if (manual || S.settings.skipped_version !== version) {
        renderUpdate();
        if (manual) { // réponse à un clic dans les réglages, qui cachent le bandeau
          $('update-banner').classList.add('hidden');
          show('modal-update');
          $('update-win-go').focus();
        } else showUpdateBanner();
      }
    } catch (_) {
      say('Impossible de vérifier (pas de connexion ?).');
    }
  }

  const updateWindow = () => !$('modal-update').classList.contains('hidden');
  const showUpdateBanner = () => { if (!updateWindow()) $('update-banner').classList.remove('hidden'); };
  /** « Plus tard » ; pendant un téléchargement, la fenêtre laisse la place au bandeau, qui montre la suite. */
  function closeUpdate() {
    hide('modal-update');
    $('update-banner').classList.toggle('hidden', !(S.update && S.update.step === 'download'));
  }

  /** Bandeau et fenêtre selon l'étape : rien (proposée), « download », « ready » (attend l'accord) ou « install ». */
  function renderUpdate() {
    const u = S.update;
    if (!u) return;
    const current = $('app-version').textContent.replace(/^v/i, '');
    const busy = u.step === 'download' || u.step === 'install';
    const text =
      u.step === 'download' ? `Téléchargement de Riftcom ${u.version} : ${u.percent || 0} %`
      : u.step === 'ready' ? `Riftcom ${u.version} est prêt. L'installation te déconnecte et relance l'application.`
      : u.step === 'install' ? `Installation de Riftcom ${u.version}…`
      : `Riftcom ${u.version} est disponible (tu as la ${current}).`;
    for (const id of ['update', 'update-win']) {
      $(`${id}-message`).textContent = text;
      const go = $(`${id}-go`);
      go.textContent = u.step === 'ready' ? 'Installer et redémarrer' : S.autoUpdate && !u.failed ? 'Mettre à jour' : 'Télécharger';
      go.classList.toggle('hidden', busy);
      $(`${id}-skip`).classList.toggle('hidden', !!u.step);
      $(`${id}-later`).classList.toggle('hidden', busy);
    }
    const later = $('update-win-later');
    later.textContent = u.step === 'download' ? 'Continuer en arrière-plan' : 'Plus tard';
    later.classList.toggle('hidden', u.step === 'install');
  }

  /** Bouton principal du bandeau et de la fenêtre : télécharge puis installe ; si on est connecté à un serveur, on demande avant de couper. */
  async function runUpdate() {
    const u = S.update;
    if (u && (u.step === 'download' || u.step === 'install')) return;
    if (!u || !S.autoUpdate || u.failed) {
      invoke('open_url', { url: u ? u.url : `https://github.com/${RELEASES_REPO}/releases/latest` }).catch(errToast);
      return;
    }
    try {
      if (u.step !== 'ready') {
        u.step = 'download';
        u.percent = 0;
        renderUpdate();
        u.version = await invoke('update_download');
        u.step = 'ready';
        renderUpdate();
        showUpdateBanner();
        if (S.state.connected) return;
      }
      u.step = 'install';
      renderUpdate();
      const installed = await invoke('update_install'); // l'application se ferme ici
      if (installed === false) { // Linux : mot de passe administrateur refusé, on peut recommencer
        u.step = 'ready';
        renderUpdate();
        showUpdateBanner();
      }
    } catch (e) {
      u.step = '';
      u.failed = true; // repli : le bouton ouvre la page de téléchargement
      renderUpdate();
      errToast(e);
    }
  }

  function updateGainLabel() {
    $('set-gain-label').textContent = `${Number($('set-gain').value)} %`;
  }

  function updateVadLabel() {
    const v = Number($('set-vad').value) / 1000;
    $('set-vad-label').textContent = v === 0 ? 'toujours ouvert' : v.toFixed(3);
    $('set-threshold').style.left = `${Math.min(100, Number($('set-vad').value))}%`;
  }

  function updateSettingsMeter() {
    if ($('modal-settings').classList.contains('hidden')) return;
    const v = Math.min(1, Math.sqrt(S.mic.level) * 1.8);
    $('set-level').style.width = `${Math.round(v * 100)}%`;
    $('set-gain-level').style.width = `${Math.round(v * 100)}%`;
  }

  // ------------------------------------------------------------------ actions

  function onChannelClick(id) {
    const ch = channelById(id);
    if (!ch) return;
    if (id === S.state.current_channel) {
      S.collapsed.has(id) ? S.collapsed.delete(id) : S.collapsed.add(id);
      renderTree();
    } else if (ch.has_password) {
      askChannelPassword(ch);
    } else {
      invoke('join_channel', { channel: id, password: '' }).catch(errToast);
    }
  }

  // Actions d'administration, partagées par l'inspecteur et le menu contextuel.
  function adminKick(u) {
    openPrompt({ title: `Exclure ${u.nick}`, intro: 'Le motif sera montré à la personne exclue. Elle pourra se reconnecter.', placeholder: 'Motif (facultatif)', ok: 'Exclure', danger: true, run: (reason) => invoke('kick', { session: u.session, reason }) });
  }
  function adminBan(u) {
    openPrompt({ title: `Bannir ${u.nick}`, intro: 'Son identité sera bannie de ce serveur : changer de pseudo ou d\'adresse n\'y changera rien.', placeholder: 'Motif (facultatif)', ok: 'Bannir', danger: true, run: (reason) => invoke('ban', { session: u.session, reason }) });
  }
  // ---- profil : mon pseudo et mon avatar
  function editNick() {
    const m = me();
    if (!m) return;
    openPrompt({
      title: 'Changer mon pseudo',
      intro: 'Ce pseudo sera aussi proposé à ta prochaine connexion. Un administrateur peut t\'en imposer un autre.',
      value: m.nick, placeholder: 'Nouveau pseudo', ok: 'Changer',
      run: (nick) => (!nick || nick === m.nick ? Promise.resolve() : invoke('set_nick', { nick })),
    });
  }

  /** Ouvre la fenêtre de cadrage, puis réduit la partie choisie jusqu'à `max` octets. Renvoie du base64, null si on annule. */
  async function cropped(file, { title, shape, ratio, widths, max }) {
    const bmp = await createImageBitmap(file);
    try {
      endCrop(false);
      const view = $('crop-view');
      $('crop-title').textContent = title;
      view.className = `border border-border-strong ${shape}`;
      view.width = ratio === 1 ? 480 : 1200;
      view.height = view.width / ratio;
      show('modal-crop');
      const crop = window.RiftcomCrop(view, $('crop-zoom'), bmp, ratio);
      const ok = await new Promise((done) => { S.crop = { ...crop, done }; view.focus(); });
      return ok ? await crop.save(widths(crop.width()), max) : null;
    } finally { bmp.close(); }
  }
  const SQUARE = { ratio: 1, widths: () => [256, 192, 128, 96], max: AVATAR_MAX };
  const cropAvatar = (file) => cropped(file, { ...SQUARE, title: 'Cadrer l\'avatar', shape: 'crop-round' });
  const cropIcon = (file) => cropped(file, { ...SQUARE, title: 'Cadrer l\'icône', shape: 'crop-square' });
  const cropBanner = (file) => cropped(file, {
    title: 'Cadrer la bannière', shape: 'rounded-lg', ratio: 5, max: 96 * 1024,
    widths: (shown) => { // une petite image est agrandie à 600 px : la bannière garde la même place à l'écran
      const best = Math.round(Math.min(1200, Math.max(600, shown)));
      return [best, 1000, 800, 600, 400].filter((w, i) => !i || w < best);
    },
  });
  function endCrop(ok) {
    hide('modal-crop');
    const c = S.crop;
    S.crop = null;
    if (c) c.done(ok);
  }

  function pickAvatar() { const f = $('avatar-file'); f.value = ''; f.click(); }
  async function onAvatarFile(file) {
    if (!file) return;
    try {
      const data = await (window.__riftcomCompress || cropAvatar)(file);
      if (!data) return; // cadrage annulé
      await invoke('set_avatar', { data });
      renderOwnAvatar();
      toast('Avatar', S.state.connected ? 'Ton avatar est envoyé aux autres membres.' : 'Il sera envoyé à ta prochaine connexion.', 'success');
    } catch (e) { errToast(e && e.message ? e.message : e); }
  }
  function clearAvatar() { invoke('clear_avatar').then(renderOwnAvatar).catch(errToast); }
  /** Dans les réglages : mon avatar, même sans être connecté. */
  async function renderOwnAvatar() {
    const url = await invoke('own_avatar').catch(() => null);
    $('set-avatar').innerHTML = url ? `<img src="${esc(url)}" alt="" class="w-full h-full object-cover">` : esc(initial(S.settings.nick || '?'));
    $('set-avatar-clear').disabled = !url;
  }

  function adminRename(u) {
    openPrompt({ title: `Renommer ${u.nick}`, intro: 'Ce pseudo sera imposé, même si la personne se reconnecte. Laisse vide pour le lui rendre.', value: u.nick, ok: 'Renommer', run: (nick) => (nick === u.nick ? Promise.resolve() : invoke('rename_user', { session: u.session, nick })) });
  }

  document.addEventListener('click', (e) => {
    if (S.ctx && !e.target.closest('#ctx-menu')) closeCtx();
    const el = e.target.closest('[data-action]');
    if (!el || el.disabled) return;
    switch (el.dataset.action) {
      case 'toggle-collapse': {
        e.stopPropagation();
        const id = Number(el.dataset.id);
        S.collapsed.has(id) ? S.collapsed.delete(id) : S.collapsed.add(id);
        renderTree();
        break;
      }
      case 'channel': onChannelClick(Number(el.dataset.id)); break;
      case 'user': {
        const session = Number(el.dataset.session);
        // Double-clic : messages privés. Compté ici, car le premier clic redessine la liste (l'événement « dblclick » se perdrait).
        const plain = e.detail > 0 && !e.shiftKey && !e.ctrlKey && !e.metaKey;
        const twice = plain && S.userClick && S.userClick.session === session && S.userClick.tab === S.cur && e.timeStamp - S.userClick.at < 500;
        S.userClick = plain && !twice ? { session, tab: S.cur, at: e.timeStamp } : null;
        if (e.shiftKey && S.anchor && S.anchor !== session && rangeSelect(S.anchor, session)) { S.selected = session; }
        else if (e.ctrlKey || e.metaKey) { if (!toggleMulti(session)) S.selected = session; S.anchor = session; }
        else { S.multi.clear(); S.selected = session; S.anchor = session; }
        renderTree();
        renderInspector();
        const u = twice ? S.state.users.find((x) => x.session === session) : null;
        if (u && !isMine(u)) openDm(u.uid, u.nick);
        break;
      }
      case 'multi-clear': S.multi.clear(); renderTree(); break;
      case 'multi-move': openMovePicker(multiUsers().filter(rankOk)); break;
      case 'multi-silence': silenceUsers(multiUsers().filter(rankOk), true); break;
      case 'multi-unsilence': silenceUsers(multiUsers().filter(rankOk), false); break;
      case 'multi-prof': case 'multi-role': {
        const r = el.getBoundingClientRect();
        openCtx({ type: 'selection', only: el.dataset.action === 'multi-prof' ? 'prof' : 'role' }, r.left, r.bottom + 4);
        break;
      }
      case 'admin-move': { const u = selectedUser(); if (u) openMovePicker(actionTargets(u)); break; }
      case 'admin-silence': { const u = selectedUser(); if (u) silenceUsers(actionTargets(u), !u.silenced); break; }
      case 'move-pick': {
        const channel = Number(el.dataset.id);
        const sessions = S.moveTargets;
        hide('modal-move');
        S.moveTargets = [];
        if (sessions.length) invoke('move_users', { sessions, channel }).catch(errToast);
        break;
      }
      case 'move-cancel': hide('modal-move'); S.moveTargets = []; break;
      case 'role-silence': silenceRole(el.dataset.name, el.dataset.on === '1'); break;
      case 'toggle-mic': invoke('set_muted', { muted: !S.state.muted }).catch(errToast); break;
      case 'toggle-deaf': invoke('set_deafened', { deafened: !S.state.deafened }).catch(errToast); break;
      case 'user-mute': {
        const u = selectedUser();
        if (u && u.session !== S.state.me) invoke('set_user_muted', { session: u.session, muted: !u.local_muted }).catch(errToast);
        break;
      }
      case 'disconnect': invoke('disconnect').catch(errToast); break;
      case 'admin-kick': { const u = selectedUser(); if (u) adminKick(u); break; }
      case 'admin-ban': { const u = selectedUser(); if (u) adminBan(u); break; }
      case 'hide-tray': invoke('hide_to_tray').catch(errToast); break;
      case 'hub-new': openServerEditor(-1); break;
      case 'connect-save-server': saveFromConnectForm(); break;
      case 'hub-save-current': saveCurrentServer(); break;
      case 'hub-edit': openServerEditor(Number(el.dataset.i)); break;
      case 'hub-del': deleteServer(Number(el.dataset.i)); break;
      case 'hub-connect': hubConnect(Number(el.dataset.i)); break;
      case 'hub-fav': toggleFavorite(Number(el.dataset.i)); break;
      case 'server-cancel': hide('modal-server'); S.serverEdit = null; break;
      case 'bans-refresh': requestBans(); break;
      case 'unban': unbanUser(el.dataset.uid, el.dataset.nick); break;
      case 'edit-nick': editNick(); break;
      case 'avatar-set': pickAvatar(); break;
      case 'avatar-clear': clearAvatar(); break;
      case 'admin-avatar-remove': { const u = selectedUser(); if (u && u.session !== S.state.me) invoke('remove_avatar', { session: u.session }).catch(errToast); break; }
      case 'admin-rename': { const u = selectedUser(); if (u) adminRename(u); break; }
      case 'toggle-role': {
        const u = selectedUser();
        const group = el.dataset.group;
        if (u) invoke('set_group', { session: u.session, group, member: !(u.groups || []).includes(group) }).catch(errToast);
        break;
      }
      case 'prompt-cancel': hide('modal-prompt'); S.prompt = null; break;
      case 'crop-cancel': endCrop(false); break;
      case 'crop-whole': if (S.crop) S.crop.showWhole(); break;
      case 'crop-ok': endCrop(true); break;
      case 'invite':
        if (navigator.clipboard) {
          navigator.clipboard.writeText(S.state.server).then(
            () => toast('Adresse copiée', `${S.state.server} est dans le presse-papiers.`, 'success'),
            () => toast('Adresse du serveur', S.state.server, 'info'));
        } else {
          toast('Adresse du serveur', S.state.server, 'info');
        }
        break;
      case 'open-settings': openSettings(); break;
      case 'nav-toggle': toggleNav(); break;
      case 'insp-toggle': toggleInspector(); break;
      case 'update-open': runUpdate(); break;
      case 'update-later': closeUpdate(); break;
      case 'clip-lower':
        invoke('lower_system_mic', { device: settingsOpen() ? $('set-input').value || null : S.settings.input_device || null })
          .then(([from, to]) => clipBanner(`Volume du micro dans Linux : ${from} % → ${to} %. Continue à parler : Riftcom te préviendra si ça sature encore.`, 10))
          .catch(errToast);
        break;
      case 'clip-ignore': S.clipWarn = false; hideClip(); break;
      case 'update-skip':
        if (S.update) invoke('save_settings', { settings: { ...S.settings, skipped_version: S.update.version } }).then(() => invoke('get_settings')).then((cfg) => { S.settings = cfg; }).catch(() => {});
        closeUpdate();
        break;
      case 'update-check-now': checkUpdates(true); break;
      case 'themes-open': invoke('open_themes_dir').then((dir) => toast('Dossier des thèmes', `Dépose un dossier de thème dans : ${dir}`, 'info')).catch(errToast); break;
      case 'nav': setView(el.dataset.view); break;
      case 'whisper-export':
        try {
          $('whisper-json').value = buildShare();
          $('whisper-export-save').classList.remove('hidden');
          $('whisper-export-copy').classList.remove('hidden');
          $('whisper-import-result').className = 'hidden';
        } catch (e) { toast('Export', e.message, 'error'); }
        break;
      case 'whisper-export-save': downloadText('riftcom_whisper.json', $('whisper-json').value); break;
      case 'whisper-export-copy': copyText($('whisper-json').value); break;
      case 'whisper-import': importShare().catch(errToast); break;
      case 'tools-key-create': { const role = $('tools-key-role').value; if (role) invoke('create_token', { group: role }).catch(errToast); break; }
      case 'sound-play': playSound(el.dataset.kind); break;
      case 'sound-pick': S.soundPick = el.dataset.kind; $('sound-file').click(); break;
      case 'sound-reset': S.draftSounds[el.dataset.kind].file = ''; delete S.draftSoundData[el.dataset.kind]; renderSounds(); break;
      case 'srv-link': openServerLink(); break;
      case 'sp-pick': S.spKind = el.dataset.kind; $('sp-file').value = ''; $('sp-file').click(); break;
      case 'sp-clear': S.srvImg[el.dataset.kind] = ''; S.srvDirty = true; renderServerImages(); break;
      case 'sp-save': saveServerProfile(); break;
      case 'welcome-close': hide('modal-welcome'); break;
      case 'welcome-preview': previewWelcome(); break;
      case 'welcome-save': saveWelcome(); break;
      case 'tools-key-copy': copyText($('tools-key-value').textContent); break;
      case 'tools-export': invoke('export_channels', { passwords: $('tools-export-pw').checked }).catch(errToast); break;
      case 'tools-export-save': downloadText('riftcom_channels.json', $('tools-json').value); break;
      case 'tools-import': startImport(); break;
      case 'admin-tab': S.adminTab = el.dataset.tab; S.adminSig = ''; if (S.adminTab === 'bans') requestBans(); renderAdminNode(); break;
      case 'chan-new': openChannelEditor(0, el.dataset.parent === '' ? null : Number(el.dataset.parent)); break;
      case 'chan-up': case 'chan-down': case 'chan-in': case 'chan-out': case 'chan-del': case 'chan-edit':
        adminChannelAction(el.dataset.action, Number(el.dataset.id));
        break;
      case 'chan-cancel': hide('modal-chan'); S.chanEdit = null; break;
      case 'role-new': openRoleEditor(null); break;
      case 'role-edit': openRoleEditor(el.dataset.name); break;
      case 'role-del': deleteRole(el.dataset.name); break;
      case 'role-cancel': hide('modal-role'); S.roleEdit = null; break;
      case 'whisper-add': addProfile(); break;
      case 'whisper-del': {
        const i = Number(el.dataset.i);
        const p = profiles()[i];
        if (!p) break;
        S.whisperKind = {};
        editProfiles((ps) => { ps.splice(i, 1); });
        break;
      }
      case 'board-edit': S.boardEdit = !S.boardEdit; S.boardSel = null; renderBoard(); break;
      case 'board-solo': S.boardSolo = !S.boardSolo; renderBoard(); break;
      case 'board-stop': invoke('stop_sound').catch(errToast); break;
      case 'board-export': invoke('export_board').then((text) => downloadText('riftcom_soundboard.json', text)).catch(errToast); break;
      case 'pad': clickPad(Number(el.dataset.row), Number(el.dataset.col)); break;
      case 'pad-listen': playSelected(true); break;
      case 'pad-send': playSelected(false); break;
      case 'pad-clear': clearPad(); break;
      case 'pad-key-clear': editPad((p) => { p.key = null; }); break;
      case 'pad-key':
        S.capturing = true;
        S.captureTarget = 'pad';
        renderBoard();
        invoke('capture_key').catch((err) => { S.capturing = false; S.captureTarget = null; renderBoard(); errToast(err); });
        break;
      case 'whisper-key':
        S.capturing = true;
        S.captureTarget = Number(el.dataset.i);
        S.whisperSig = '';
        renderWhisper();
        invoke('capture_key').catch((err) => { S.capturing = false; S.captureTarget = null; S.whisperSig = ''; renderWhisper(); errToast(err); });
        break;
      case 'whisper-key-clear': {
        const i = Number(el.dataset.i);
        editProfiles((ps) => { if (!ps[i]) return false; ps[i].key = null; });
        break;
      }
      case 'whisper-add-target': addWhisperTarget(Number(el.dataset.i)); break;
      case 'whisper-del-target': {
        const i = Number(el.dataset.i);
        const j = Number(el.dataset.j);
        editProfiles((ps) => { if (!ps[i] || !targetsFor(ps[i])[j]) return false; targetsFor(ps[i]).splice(j, 1); });
        break;
      }
      case 'insp-dm': {
        const u = selectedUser();
        if (u && u.session !== S.state.me) openDm(u.uid, u.nick);
        break;
      }
      case 'tab-select': selectTab(el.dataset.tab); break;
      case 'tab-close': closeTab(el.dataset.tab); break;
      case 'srv-tab': showTab(Number(el.dataset.i)); break;
      case 'srv-close': closeServerTab(Number(el.dataset.i)); break;
      case 'srv-new': openServerTab(); break;
      case 'srv-twin': connectTwin(Number(el.dataset.i)); break;
      case 'insp-whisper': {
        const u = selectedUser();
        if (!u || u.session === S.state.me) break;
        if (!can('whisper')) { toast('Chuchotements', 'Ton rôle ne permet pas de chuchoter sur ce serveur.', 'info'); break; }
        const r = el.getBoundingClientRect();
        openCtx({ type: 'user', id: u.session, whisperOnly: true }, r.left, r.bottom + 4);
        break;
      }
      case 'ctx-noop': break;
      case 'ctx-toggle': case 'ctx-new': case 'ctx-dm': case 'ctx-mute': case 'ctx-rename': case 'ctx-kick': case 'ctx-ban': case 'ctx-join': case 'ctx-move': case 'ctx-silence': case 'ctx-move-here': case 'ctx-edit-nick': case 'ctx-avatar-set': case 'ctx-avatar-clear': case 'ctx-move-group': case 'ctx-chan-silence': case 'ctx-bulk-prof': case 'ctx-bulk-new': case 'ctx-chan-new': case 'ctx-role-add': case 'ctx-role-del':
        onCtxAction(el.dataset.action, el);
        break;
      case 'settings-cancel': applyTheme(S.settings.theme); closeSettings(); invoke('preview_mic_gain', { percent: S.settings.mic_gain ?? 100 }).catch(() => {}); invoke('preview_noise_suppression', { on: !!S.settings.noise_suppression }).catch(() => {}); invoke('preview_echo_cancel', { on: !!S.settings.echo_cancel }).catch(() => {}); break;
      case 'shortcut-pick':
        S.capturing = true;
        S.captureTarget = el.dataset.target;
        renderMode();
        invoke('capture_key').catch((err) => { S.capturing = false; S.captureTarget = null; renderMode(); errToast(err); });
        break;
      case 'shortcut-clear':
        S[SHORTCUT_DRAFTS[el.dataset.target]] = null;
        renderMode();
        break;
      case 'capture-key':
        S.capturing = true;
        S.captureTarget = null;
        renderMode();
        invoke('capture_key').catch((err) => { S.capturing = false; renderMode(); errToast(err); });
        break;
      case 'password-cancel': hide('modal-password'); S.pendingChannel = null; break;
      case 'trust-yes': answerTrust(true); break;
      case 'trust-no': answerTrust(false); break;
    }
  });

  // Listes triables à la souris (onglets, Server Hub) : l'élément suit le pointeur, un trait montre où il va se poser.
  // L'affichage de ces listes est figé pendant le geste (S.sorting), sinon une mise à jour remplacerait l'élément tenu.
  function sortable(list, { skip, across, drop }) {
    let d = null;
    const items = () => [...list.querySelectorAll('[data-sort]')];
    const unmark = () => list.querySelectorAll('.sort-before, .sort-after').forEach((x) => x.classList.remove('sort-before', 'sort-after'));
    const end = (commit) => {
      const was = d;
      d = null;
      if (!was || !was.el) return;
      unmark();
      was.el.classList.remove('sorting');
      was.el.style.transform = '';
      list.classList.remove('sort-on');
      S.sorting = false;
      // Le relâchement produit aussi un clic : il ne doit pas ouvrir l'onglet.
      const swallow = (e) => { e.stopPropagation(); e.preventDefault(); };
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      if (commit && was.to) drop(was.key, was.to.dataset.sort, was.after);
      S.srvSig = '';
      renderServerTabs();
      renderHub(true);
    };
    list.addEventListener('pointerdown', (e) => {
      const el = e.target.closest('[data-sort]');
      if (e.button !== 0 || e.pointerType === 'touch' || !el || e.target.closest(skip)) return;
      d = { key: el.dataset.sort, id: e.pointerId, x: e.clientX, y: e.clientY };
    });
    window.addEventListener('pointermove', (e) => {
      if (!d || e.pointerId !== d.id) return;
      if (!(e.buttons & 1)) { end(false); return; }
      if (!d.el) {
        if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < 6) return; // simple clic un peu tremblé
        d.el = items().find((x) => x.dataset.sort === d.key);
        if (!d.el || items().length < 2) { d = null; return; }
        const r = d.el.getBoundingClientRect();
        Object.assign(d, { gx: d.x - r.left, gy: d.y - r.top, dx: 0, dy: 0 });
        S.sorting = true;
        d.el.classList.add('sorting');
        list.classList.add('sort-on');
        list.setPointerCapture(d.id);
      }
      const r = d.el.getBoundingClientRect(), left = r.left - d.dx, top = r.top - d.dy; // sa place d'origine
      d.dx = e.clientX - d.gx - left; d.dy = e.clientY - d.gy - top;
      d.el.style.transform = `translate(${d.dx}px, ${d.dy}px)`;
      // L'élément le plus proche du pointeur ; si c'est sa propre place, rien ne bouge.
      let best = null;
      const all = items();
      for (const x of all) {
        const b = x === d.el ? { left, top, right: left + r.width, bottom: top + r.height } : x.getBoundingClientRect();
        const far = Math.hypot(Math.max(b.left - e.clientX, 0, e.clientX - b.right), Math.max(b.top - e.clientY, 0, e.clientY - b.bottom));
        if (!best || far < best.far) best = { x, far, after: across ? e.clientX > (b.left + b.right) / 2 : e.clientY > (b.top + b.bottom) / 2 };
      }
      unmark();
      const at = all.indexOf(d.el), to = all.indexOf(best.x) + (best.after ? 1 : 0);
      d.to = to === at || to === at + 1 ? null : best.x;
      d.after = best.after;
      if (d.to) d.to.classList.add(d.after ? 'sort-after' : 'sort-before');
    });
    window.addEventListener('pointerup', (e) => { if (d && e.pointerId === d.id) end(true); });
    window.addEventListener('pointercancel', (e) => { if (d && e.pointerId === d.id) end(false); });
    window.addEventListener('blur', () => end(false));
    window.addEventListener('keydown', (e) => { if (e.key === 'Escape' && S.sorting && d) { e.stopPropagation(); end(false); } }, true);
  }
  /** Copie de la liste où l'élément `from` est placé juste avant ou après `to`. */
  function moved(list, from, to, after) {
    const out = list.filter((x) => x !== from);
    out.splice(out.indexOf(to) + (after ? 1 : 0), 0, from);
    return out;
  }
  sortable($('srv-tab-list'), {
    skip: '.srv-tab-close', across: true,
    drop: (from, to, after) => {
      if (![from, to].every((k) => S.order.includes(Number(k)))) return;
      S.order = moved(S.order, Number(from), Number(to), after);
      invoke('set_tab_order', { order: S.order }).catch(errToast); // le raccourci « onglet suivant » suit cet ordre
    },
  });
  sortable($('hub-list'), {
    skip: 'button', across: false,
    drop: (from, to, after) => {
      const list = hubServers(), a = list.find((v) => v.address === from), b = list.find((v) => v.address === to);
      if (!a || !b) return;
      const servers = moved(list, a, b, after);
      S.settings = { ...S.settings, servers }; // affiché tout de suite, sans attendre l'enregistrement
      saveServers(servers);
    },
  });

  // Glisser-déposer : on tire des personnes (la sélection, ou celle qu'on saisit) sur un salon pour les y envoyer.
  let dragSessions = [];
  document.addEventListener('dragstart', (e) => {
    const row = e.target.closest && e.target.closest('[data-action="user"][draggable="true"]');
    if (!row) return;
    const session = Number(row.dataset.session);
    const picked = S.multi.has(session) ? [...S.multi].sort((a, b) => a - b) : [session];
    dragSessions = picked.map(userBySession).filter((u) => u && (u.session === S.state.me || S.state.my_priority > userPriority(u))).map((u) => u.session);
    if (!dragSessions.length) { e.preventDefault(); return; }
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', `riftcom:${dragSessions.join(',')}`);
  });
  const dropChannelEl = (e) => (dragSessions.length && e.target.closest ? e.target.closest('[data-action="channel"]') : null);
  const DROP_CLS = ['ring-2', 'ring-sky-400'];
  document.addEventListener('dragover', (e) => {
    const el = dropChannelEl(e);
    if (!el) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    document.querySelectorAll('#channel-tree .ring-sky-400').forEach((x) => x.classList.remove(...DROP_CLS));
    el.classList.add(...DROP_CLS);
  });
  document.addEventListener('dragleave', (e) => {
    const el = e.target.closest && e.target.closest('[data-action="channel"]');
    if (el && !el.contains(e.relatedTarget)) el.classList.remove(...DROP_CLS);
  });
  document.addEventListener('drop', (e) => {
    const el = dropChannelEl(e);
    if (!el) return;
    e.preventDefault();
    el.classList.remove(...DROP_CLS);
    const sessions = dragSessions;
    dragSessions = [];
    if (sessions.length) invoke('move_users', { sessions, channel: Number(el.dataset.id) }).catch(errToast);
  });
  document.addEventListener('dragend', () => {
    dragSessions = [];
    document.querySelectorAll('#channel-tree .ring-sky-400').forEach((x) => x.classList.remove(...DROP_CLS));
  });

  $('connect-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const req = { address: $('in-address').value.trim(), nick: $('in-nick').value.trim(), password: $('in-password').value, token: $('in-token').value.trim() };
    invoke('connect', { req }).catch(errToast);
  });

  $('chat-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const input = $('chat-input');
    const text = input.value.trim();
    if (!text) return;
    input.value = '';
    sendChatText(text);
  });

  $('prompt-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const p = S.prompt;
    const value = $('prompt-input').value.trim();
    hide('modal-prompt');
    hide('modal-server');
    S.serverEdit = null;
    S.prompt = null;
    if (p) p.run(value).catch(errToast);
  });

  $('chan-form').addEventListener('submit', (e) => { e.preventDefault(); submitChannel(); });
  $('role-form').addEventListener('submit', (e) => { e.preventDefault(); submitRole(); });
  document.querySelectorAll('input[name="chan-pw-mode"]').forEach((r) => r.addEventListener('change', syncPwField));

  $('password-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const ch = S.pendingChannel;
    if (!ch) return;
    const password = $('password-input').value;
    hide('modal-password');
    S.pendingChannel = null;
    invoke('join_channel', { channel: ch.id, password }).catch(errToast);
  });

  $('whisper-share-list').addEventListener('change', (e) => {
    const i = Number(e.target.dataset.share);
    const p = profiles()[i];
    if (!p) return;
    if (e.target.checked) S.shareOff.delete(p.name); else S.shareOff.add(p.name);
  });

  $('whisper-file').addEventListener('change', async (e) => {
    const f = e.target.files && e.target.files[0];
    e.target.value = '';
    if (!f) return;
    if (f.size > SHARE_MAX_BYTES) { shareResult(false, 'Fichier trop gros pour un fichier de profils.'); return; }
    try { $('whisper-json').value = await f.text(); } catch (err) { errToast(err); }
  });

  $('tools-file').addEventListener('change', async (e) => {
    const f = e.target.files && e.target.files[0];
    e.target.value = '';
    if (!f) return;
    if (f.size > 96 * 1024) { toast('Fichier trop gros', 'Maximum 96 Ko.', 'error'); return; }
    try { $('tools-json').value = await f.text(); } catch (err) { errToast(err); }
  });

  $('settings-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const ptt = currentMode() === 'ptt';
    if (ptt && !S.draftKey) {
      toast('Push-to-talk', 'Choisis d\'abord une touche.', 'error');
      return;
    }
    const settings = {
      ...S.settings,
      input_device: $('set-input').value || null,
      output_device: $('set-output').value || null,
      vad: Number($('set-vad').value) / 1000,
      mic_gain: Number($('set-gain').value),
      noise_suppression: $('set-denoise').checked,
      echo_cancel: $('set-echo').checked,
      sounds: S.draftSounds,
      ptt_enabled: ptt,
      ptt_key: S.draftKey,
      mute_key: S.draftMute,
      deafen_key: S.draftDeafen,
      tab_key: S.draftTab,
      close_to_tray: $('set-close-tray').checked,
      check_updates: $('set-check-updates').checked,
      show_banner: $('set-show-banner').checked,
      language: $('set-lang').value,
      theme: $('set-theme').value || DEFAULT_THEME,
    };
    try {
      for (const [kind, data] of Object.entries(S.draftSoundData)) await invoke('set_sound_file', { kind, data });
      await invoke('save_settings', { settings });
      S.settings = await invoke('get_settings');
      applyLanguage(S.settings.language);
      applyTheme(S.settings.theme);
      closeSettings();
      if ((S.draftMute && !S.settings.mute_key) || (S.draftDeafen && !S.settings.deafen_key) || (S.draftTab && !S.settings.tab_key)) {
        toast('Raccourci non enregistré', 'Cette touche sert déjà au push-to-talk ou à un autre profil : choisis-en une autre.', 'error');
      }
      toast('Réglages enregistrés', 'Tes réglages sont à jour.', 'success');
      if (S.state.connected) renderBottom();
    } catch (err) {
      errToast(err);
    }
  });

  $('set-sound-style').addEventListener('change', (e) => { S.draftSounds.style = e.target.value; });
  $('set-sound-volume').addEventListener('input', (e) => { S.draftSounds.volume = Number(e.target.value); $('set-sound-volume-label').textContent = `${S.draftSounds.volume} %`; });
  $('set-sound-list').addEventListener('change', (e) => { if (e.target.dataset.sound) S.draftSounds[e.target.dataset.sound].on = e.target.checked; });
  $('sound-file').addEventListener('change', async (e) => {
    const file = e.target.files[0];
    const kind = S.soundPick;
    e.target.value = ''; // pour pouvoir choisir deux fois de suite le même fichier
    if (!file || !kind) return;
    try {
      S.draftSoundData[kind] = await readSoundFile(file);
      S.draftSounds[kind] = { on: true, file: file.name };
      renderSounds();
      playSound(kind);
    } catch (err) { toast('Son', err.message || String(err), 'error'); }
  });

  for (const id of ['board-cols', 'board-rows']) {
    $(id).innerHTML = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `<option value="${n}">${n}</option>`).join('');
    $(id).addEventListener('change', (e) => editBoard((b) => { b[id === 'board-cols' ? 'cols' : 'rows'] = Number(e.target.value); }));
  }
  $('board-form').addEventListener('input', (e) => {
    if (e.target.id === 'pad-volume') $('pad-volume-label').textContent = `${e.target.value} %`;
  });
  $('board-form').addEventListener('change', (e) => {
    const f = e.target.dataset.pad;
    if (!f) return;
    const v = f === 'cut_mic' ? e.target.checked : f === 'dest' || f === 'volume' ? Number(e.target.value) : e.target.value;
    editPad((p) => { p[f] = v; });
  });
  $('pad-file').addEventListener('change', (e) => { const file = e.target.files[0]; e.target.value = ''; if (file) setPadFile(file); });
  $('board-import').addEventListener('change', (e) => { const file = e.target.files[0]; e.target.value = ''; if (file) importBoard(file); });

  $('admin-server-tab').addEventListener('input', () => { S.srvDirty = true; });
  $('sp-file').addEventListener('change', async (e) => {
    const file = e.target.files[0], kind = S.spKind, fp = S.state.server_fingerprint;
    if (!file) return;
    try {
      const data = await (window.__riftcomCompress || (kind === 'icon' ? cropIcon : cropBanner))(file);
      if (!data || fp !== S.state.server_fingerprint) return; // cadrage annulé, ou onglet changé entre-temps
      S.srvImg[kind] = data;
      S.srvDirty = true;
      renderServerImages();
    } catch (err) { errToast(err && err.message ? err.message : err); }
  });

  $('admin-welcome').addEventListener('change', () => { S.welcomeDirty = true; });
  $('welcome-text').addEventListener('input', () => { S.welcomeDirty = true; renderWelcomeCount(); });

  // Les champs du menu Whisper s'enregistrent à la fin de la saisie (évènement « change »), jamais à chaque lettre.
  $('whisper-list').addEventListener('change', (e) => {
    const f = e.target.dataset.field;
    const i = Number(e.target.dataset.i);
    if (f === 'name') editProfiles((ps) => { if (!ps[i]) return false; ps[i].name = e.target.value; });
    else if (f === 'forced') editProfiles((ps) => { if (!ps[i]) return false; ps[i].forced = e.target.checked; });
    else if (f === 'kind') { S.whisperKind[i] = e.target.value; S.whisperSig = ''; renderWhisper(); }
  });
  $('whisper-list').addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target.dataset.field === 'target') { e.preventDefault(); addWhisperTarget(Number(e.target.dataset.i)); }
    if (e.key === 'Enter' && e.target.dataset.field === 'name') { e.preventDefault(); e.target.blur(); }
  });
  $('whisper-list').addEventListener('focusout', () => setTimeout(() => renderWhisper(), 0)); // met à jour ce qui a changé pendant la saisie

  // Clic droit : sur un utilisateur ou un salon de la liste, on propose les chuchotements ; ailleurs, le menu du navigateur
  // est supprimé (il ne proposerait que « Recharger »), sauf dans les champs de saisie et le texte du chat.
  document.addEventListener('contextmenu', (e) => {
    const row = S.state.connected && S.view === 'voice' ? e.target.closest('[data-action="user"],[data-action="channel"]') : null;
    if (row && $('channel-tree').contains(row)) {
      e.preventDefault();
      const isUser = row.dataset.action === 'user';
      const t = isUser ? { type: 'user', id: Number(row.dataset.session) } : { type: 'channel', id: Number(row.dataset.id) };
      if (isUser) { S.selected = t.id; if (!S.multi.has(t.id)) S.multi.clear(); renderTree(); renderInspector(); }
      openCtx(t, e.clientX, e.clientY);
      return;
    }
    if (!e.target.closest('input, textarea, select, .select-text')) e.preventDefault();
    if (S.state.connected && S.view === 'voice' && e.target.closest('#list-pane') && openCtx({ type: 'tree' }, e.clientX, e.clientY)) return; // zone vide de la liste
    closeCtx();
  });
  window.addEventListener('blur', closeCtx);
  window.addEventListener('resize', closeCtx);
  $('avatar-file').addEventListener('change', (e) => onAvatarFile(e.target.files && e.target.files[0]));
  $('set-vad').addEventListener('input', updateVadLabel);
  $('set-input').addEventListener('change', startMicTest);
  window.addEventListener('focus', startMicTest); // la fenêtre revient de la zone de notification
  $('set-theme').addEventListener('change', () => applyTheme($('set-theme').value)); // aperçu immédiat ; annulé si on ferme sans enregistrer
  // Essai en direct : agit tout de suite sur le micro ; « Annuler » rétablit le niveau enregistré.
  $('set-denoise').addEventListener('change', () => invoke('preview_noise_suppression', { on: $('set-denoise').checked }).catch(() => {}));
  $('set-echo').addEventListener('change', () => invoke('preview_echo_cancel', { on: $('set-echo').checked }).catch(() => {}));
  $('set-gain').addEventListener('input', () => { updateGainLabel(); invoke('preview_mic_gain', { percent: Number($('set-gain').value) }).catch(() => {}); });
  document.querySelectorAll('input[name="set-mode"]').forEach((r) => r.addEventListener('change', renderMode));
  $('trust-confirm').addEventListener('input', () => {
    // Le mot demandé est affiché traduit (REMPLACER / REPLACE / REEMPLAZAR / SOSTITUISCI / ERSETZEN) : on accepte le mot affiché et le français ou l'anglais.
    const typed = $('trust-confirm').value.trim().toUpperCase();
    const shown = String(window.OVi18n ? window.OVi18n.t('REMPLACER') : 'REMPLACER').toUpperCase();
    $('trust-yes').disabled = typed !== 'REMPLACER' && typed !== 'REPLACE' && typed !== shown;
  });
  $('channel-search').addEventListener('input', (e) => { S.filter = e.target.value.trim(); renderTree(); });

  // Curseurs : on n'écrase pas la valeur pendant que l'utilisateur la déplace.
  function debounced(fn, ms) {
    let t;
    return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
  }
  const sendUserVolume = debounced((session, percent) => invoke('set_user_volume', { session, percent }).catch(errToast), 40);
  const sendMaster = debounced((percent) => invoke('set_master_volume', { percent }).catch(errToast), 40);

  $('insp-vol').addEventListener('pointerdown', () => { S.dragVol = true; });
  $('insp-vol').addEventListener('input', (e) => {
    S.dragVol = true;
    const u = selectedUser();
    $('insp-vol-label').textContent = `${e.target.value}%`;
    if (u && u.session !== S.state.me) sendUserVolume(u.session, Number(e.target.value));
  });
  $('insp-vol').addEventListener('change', () => { S.dragVol = false; });
  window.addEventListener('pointerup', () => { S.dragVol = false; S.dragMaster = false; });

  const sendOtherVol = debounced((percent) => invoke('set_other_tab_volume', { percent }).catch(errToast), 40);
  $('other-vol').addEventListener('input', (e) => { S.settings.other_tab_volume = Number(e.target.value); sendOtherVol(S.settings.other_tab_volume); });
  $('other-vol').addEventListener('change', (e) => e.target.blur());

  $('master-vol').addEventListener('pointerdown', () => { S.dragMaster = true; });
  $('master-vol').addEventListener('input', (e) => { S.dragMaster = true; sendMaster(Number(e.target.value)); });
  $('master-vol').addEventListener('change', () => { S.dragMaster = false; });

  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    if (updateWindow()) { closeUpdate(); return; } // les réglages restent ouverts dessous
    if (S.crop) { endCrop(false); return; } // les réglages restent ouverts dessous
    closeCtx();
    if (!$('modal-settings').classList.contains('hidden')) { applyTheme(S.settings.theme); invoke('preview_mic_gain', { percent: S.settings.mic_gain ?? 100 }).catch(() => {}); invoke('preview_noise_suppression', { on: !!S.settings.noise_suppression }).catch(() => {}); invoke('preview_echo_cancel', { on: !!S.settings.echo_cancel }).catch(() => {}); closeSettings(); }
    hide('modal-password');
    hide('modal-welcome');
    hide('modal-prompt');
    S.prompt = null;
    S.pendingChannel = null;
  });

  // ------------------------------------------------------------------ démarrage

  // ------------------------------------------------------------------ Admin Node (salons, rôles et permissions)
  // L'interface ne décide de rien : elle envoie la demande, le serveur vérifie les droits et renvoie l'état à jour.
  // Les garde-fous affichés ici (boutons grisés) ne servent qu'à éviter des refus évidents.

  const PERM_LABELS = {
    kick: ['Exclure', 'Exclure un utilisateur du serveur.'],
    ban: ['Bannir', 'Bannir une identité du serveur.'],
    rename_users: ['Modérer les profils (pseudo, avatar)', 'Imposer un pseudo à quelqu\'un, retirer son avatar.'],
    manage_groups: ['Gérer les rôles', 'Créer et modifier les rôles, les attribuer.'],
    manage_channels: ['Gérer les salons', 'Créer, déplacer et supprimer les salons.'],
    whisper: ['Chuchoter', 'Parler à une sélection d\'utilisateurs, de salons ou de rôles.'],
    whisper_forced: ['Annonces forcées', 'Chuchoter même à ceux qui ont coupé le son.'],
    bypass_channel_access: ['Salons réservés', 'Entrer dans les salons réservés à certains rôles.'],
    move_users: ['Déplacer des utilisateurs', 'Envoyer des gens dans un salon, même fermé.'],
    mute_users: ['Réduire au silence', 'Couper la parole à une personne, un salon ou un rôle.'],
    edit_welcome: ['Message d\'arrivée', 'Modifier le message montré à la connexion.'],
    soundboard: ['Soundboard', 'Afficher le menu Soundboard et envoyer des sons.'],
    long_sounds: ['Sons longs', 'Envoyer avec le Soundboard des sons de plus de 30 secondes (5 minutes au plus).'],
    double_connection: ['Connexion en double', 'Ouvrir une deuxième connexion à ce serveur, dans un autre onglet.'],
    edit_server: ['Personnaliser le serveur', 'Modifier son nom, son icône, sa bannière et son nombre de places.'],
    reserved_slot: ['Places réservées', 'Entrer quand il ne reste que des places réservées.'],
  };
  // Un serveur plus ancien ne connaît pas les droits récents : ne pas les proposer, ni les exiger pour « Tous les droits ».
  const PERM_SINCE = { edit_welcome: '0.30.0', soundboard: '0.31.0', double_connection: '0.32.0', edit_server: '0.33.0', reserved_slot: '0.33.0', long_sounds: '0.35.0' };
  const permOrder = () => Object.keys(PERM_LABELS).filter((p) => !PERM_SINCE[p] || !isNewerVersion(PERM_SINCE[p], S.state.server_version || '0'));
  const ALL_PERMS = '*';

  const ICON_BTN = 'w-7 h-7 flex items-center justify-center rounded-md text-slate-400 hover:text-ink hover:bg-bg-hover border border-transparent disabled:opacity-30 disabled:hover:bg-transparent disabled:cursor-not-allowed';
  const holdsAll = () => permOrder().every((p) => can(p));

  function adminRoleTag(g) {
    return `<span class="inline-flex items-center gap-1.5 text-[11px]"><span class="role-dot w-2 h-2 rounded-full" style="background:${safeColor(g.color)}"></span><span translate="no" style="color:${readableColor(g.color)}">${esc(g.display || g.name)}</span></span>`;
  }

  function chanDepthFirst(parent, depth, out) {
    for (const c of childrenOf(parent)) { out.push([c, depth]); chanDepthFirst(c.id, depth + 1, out); }
    return out;
  }

  function renderAdminNode() {
    const st = S.state;
    const admin = S.view === 'admin' && canAdmin();
    if (!admin) { S.adminSig = ''; return; }
    const showChan = can('manage_channels');
    const showRoles = can('manage_groups');
    const showBans = can('ban');
    const showTools = showChan || showRoles;
    const showWelcome = can('edit_welcome');
    const showServer = can('edit_server') && !!st.server_profile;
    const avail = [showChan && 'channels', showRoles && 'roles', showBans && 'bans', showTools && 'tools', showWelcome && 'welcome', showServer && 'server'].filter(Boolean);
    if (!avail.includes(S.adminTab)) S.adminTab = avail[0];
    const sig = JSON.stringify([S.adminTab, st.channels, st.groups, st.permissions, st.my_priority, st.server, st.bans, st.welcome, st.server_profile, S.avatarVer]);
    if (sig === S.adminSig) return;
    S.adminSig = sig;

    $('admin-server').textContent = `Serveur : ${serverName(st.server, st.server_profile)} — tu administres avec la priorité ${st.my_priority}.`;
    const TAB_ON = 'bg-bg-surface text-amber-300 border-border-strong';
    const TAB_OFF = 'text-slate-400 hover:text-slate-100 border-transparent';
    $('admin-tab-channels').className = `px-4 py-2 text-xs font-medium border border-b-0 rounded-t-lg ${S.adminTab === 'channels' ? TAB_ON : TAB_OFF}`;
    $('admin-tab-roles').className = `px-4 py-2 text-xs font-medium border border-b-0 rounded-t-lg ${S.adminTab === 'roles' ? TAB_ON : TAB_OFF}`;
    $('admin-tab-channels').classList.toggle('hidden', !showChan);
    $('admin-tab-roles').classList.toggle('hidden', !showRoles);
    $('admin-tab-bans').className = `px-4 py-2 text-xs font-medium border border-b-0 rounded-t-lg ${S.adminTab === 'bans' ? TAB_ON : TAB_OFF}`;
    $('admin-tab-bans').classList.toggle('hidden', !showBans);
    $('admin-tab-tools').className = `px-4 py-2 text-xs font-medium border border-b-0 rounded-t-lg ${S.adminTab === 'tools' ? TAB_ON : TAB_OFF}`;
    $('admin-tab-tools').classList.toggle('hidden', !showTools);
    $('admin-tab-welcome').className = `px-4 py-2 text-xs font-medium border border-b-0 rounded-t-lg ${S.adminTab === 'welcome' ? TAB_ON : TAB_OFF}`;
    $('admin-tab-welcome').classList.toggle('hidden', !showWelcome);
    $('admin-welcome').classList.toggle('hidden', S.adminTab !== 'welcome');
    $('admin-tab-server').className = `px-4 py-2 text-xs font-medium border border-b-0 rounded-t-lg ${S.adminTab === 'server' ? TAB_ON : TAB_OFF}`;
    $('admin-tab-server').classList.toggle('hidden', !showServer);
    $('admin-server-tab').classList.toggle('hidden', S.adminTab !== 'server');
    $('admin-tools').classList.toggle('hidden', S.adminTab !== 'tools');
    $('tools-keys').classList.toggle('hidden', !showRoles);
    $('tools-channels').classList.toggle('hidden', !showChan);
    $('admin-channels').classList.toggle('hidden', S.adminTab !== 'channels');
    $('admin-roles').classList.toggle('hidden', S.adminTab !== 'roles');
    $('admin-bans').classList.toggle('hidden', S.adminTab !== 'bans');
    if (S.adminTab === 'channels') renderAdminChannels();
    else if (S.adminTab === 'roles') renderAdminRoles();
    else if (S.adminTab === 'tools') renderAdminTools();
    else if (S.adminTab === 'welcome') renderAdminWelcome();
    else if (S.adminTab === 'server') renderAdminServer();
    else renderAdminBans();
  }

  // ---- présentation du serveur
  // Les champs gardent la saisie en cours ; `srvImg` les images choisies mais pas encore envoyées ('' : à retirer).
  function resetServerDraft() { S.srvImg = {}; S.srvDirty = S.srvSent = false; S.srvKey = ''; }
  resetServerDraft();

  function renderAdminServer() {
    const p = S.state.server_profile;
    const key = JSON.stringify([S.state.server_fingerprint, p]);
    if (key !== S.srvKey && (!S.srvDirty || S.srvSent)) { // ne jamais écraser une saisie en cours
      resetServerDraft();
      S.srvKey = key;
      $('sp-name').value = p.name; $('sp-link').value = p.link; $('sp-slots').value = p.slots; $('sp-reserved').value = p.reserved;
    }
    renderServerImages();
  }

  function renderServerImages() {
    const p = S.state.server_profile || {};
    const url = (kind) => (S.srvImg[kind] === undefined ? avatarUrl(p[kind]) : S.srvImg[kind] && `data:image/*;base64,${S.srvImg[kind]}`);
    const icon = url('icon'), banner = url('banner');
    $('sp-icon').innerHTML = icon ? `<div class="srv-pic-box overflow-hidden"><img src="${icon}" alt="" class="w-full h-full object-cover"></div>` : serverPic($('sp-name').value || S.state.server, '');
    $('sp-banner').innerHTML = banner ? `<img src="${banner}" alt="">` : '<div class="text-xs text-slate-500 p-4">Aucune bannière</div>';
    $('sp-icon-clear').classList.toggle('hidden', !icon);
    $('sp-banner-clear').classList.toggle('hidden', !banner);
  }

  async function saveServerProfile() {
    const p = S.state.server_profile;
    if (!p) return;
    const name = $('sp-name').value.trim(), link = $('sp-link').value.trim();
    const slots = Number($('sp-slots').value), reserved = Number($('sp-reserved').value);
    if (!Number.isInteger(slots) || slots < 2 || slots > 512) { toast('Serveur', 'Le nombre de places doit être compris entre 2 et 512.', 'error'); return; }
    if (!Number.isInteger(reserved) || reserved < 0 || reserved >= slots) { toast('Serveur', 'Il doit y avoir moins de places réservées que de places.', 'error'); return; }
    const text = name !== p.name || link !== p.link || slots !== p.slots || reserved !== p.reserved;
    const images = ['icon', 'banner'].filter((k) => S.srvImg[k] !== undefined && (S.srvImg[k] || p[k]));
    if (!text && !images.length) { S.srvDirty = false; toast('Serveur', 'Rien n\'a changé.', 'info'); return; }
    const img = S.srvImg;
    try {
      if (text) await invoke('set_server_profile', { name, link, slots, reserved });
      for (const kind of images) await invoke('set_server_image', { kind, data: img[kind] });
      S.srvSent = true; // l'affichage reprendra les valeurs du serveur dès qu'il les annonce…
      S.adminSig = '';
      renderAdminNode(); // … ou tout de suite si c'est déjà fait
      toast('Serveur', 'Présentation envoyée au serveur.', 'success');
    } catch (e) { errToast(e); }
  }

  // ---- message d'arrivée
  const WELCOME_MAX = 880; // octets : le message doit tenir dans un paquet réseau
  const welcomeText = () => $('welcome-text').value.replace(/\r\n/g, '\n').trim();
  const welcomePopup = () => document.querySelector('input[name="welcome-mode"]:checked').value === 'popup';

  function renderWelcomeCount() {
    const n = new TextEncoder().encode(welcomeText()).length;
    $('welcome-count').textContent = `${n} / ${WELCOME_MAX}`;
    $('welcome-count').classList.toggle('text-rose-400', n > WELCOME_MAX);
  }

  function renderAdminWelcome() {
    const w = S.state.welcome || { popup: false, text: '' };
    const key = JSON.stringify([S.state.server_fingerprint, w]);
    if (S.welcomeSaving && w.text === S.welcomeSaving.text && w.popup === S.welcomeSaving.popup) {
      S.welcomeSaving = null;
      S.welcomeDirty = false;
      toast('Message d\'arrivée', w.text ? 'Enregistré : il sera montré aux prochaines connexions.' : 'Retiré : plus rien n\'est montré à la connexion.', 'success');
    }
    if (key !== S.welcomeKey && (!S.welcomeDirty || S.welcomeFp !== S.state.server_fingerprint)) { // ne jamais écraser une saisie en cours
      $('welcome-text').value = w.text;
      document.querySelector(`input[name="welcome-mode"][value="${w.popup ? 'popup' : 'chat'}"]`).checked = true;
      S.welcomeDirty = false;
      S.welcomeKey = key;
      S.welcomeFp = S.state.server_fingerprint;
    }
    renderWelcomeCount();
  }

  function previewWelcome() {
    const me = S.state.users.find((u) => u.session === S.state.me);
    const nick = me ? me.nick : '';
    const text = welcomeText().replaceAll('{pseudo}', nick).replaceAll('{nick}', nick);
    if (!text) { toast('Message d\'arrivée', 'Écris d\'abord un message.', 'info'); return; }
    showWelcome(text, S.state.server);
  }

  function saveWelcome() {
    const text = welcomeText();
    const popup = welcomePopup();
    if (new TextEncoder().encode(text).length > WELCOME_MAX) { toast('Message d\'arrivée', 'Ce message est trop long : raccourcis-le.', 'error'); return; }
    S.welcomeSaving = { text, popup };
    S.adminSig = ''; // confirme aussi un message enregistré sans changement
    invoke('set_welcome', { popup, text }).catch((e) => { S.welcomeSaving = null; errToast(e); });
  }

  // ---- clés de privilège, export / import JSON des salons
  function renderAdminTools() {
    const sel = $('tools-key-role');
    const keep = sel.value;
    const roles = (S.state.groups || []).filter((g) => g.priority < S.state.my_priority);
    sel.innerHTML = roles.length
      ? roles.map((g) => `<option value="${esc(g.name)}" translate="no">${esc(g.display || g.name)} (${esc(g.name)})</option>`).join('')
      : '<option value="">Aucun rôle de priorité inférieure à la tienne</option>';
    if (keep && roles.some((g) => g.name === keep)) sel.value = keep;
    $('tools-key-create').disabled = !roles.length;
  }

  function onTokenCreated(d) {
    $('tools-key-value').textContent = d.token;
    $('tools-key-result').classList.remove('hidden');
    toast('Clé de privilège créée', `Rôle « ${d.group} » : copie la clé, elle ne sera plus affichée.`, 'success');
  }

  function onChannelsExported(d) {
    $('tools-json').value = d.json;
    $('tools-export-save').classList.remove('hidden');
    toast('Export prêt', 'La liste des salons est dans la zone de texte.', 'success');
  }

  function onChannelsImported(d) {
    const el = $('tools-import-result');
    el.textContent = d.text;
    el.className = `text-xs ${d.ok ? 'text-emerald-300' : 'text-rose-300'}`;
    toast(d.ok ? 'Import terminé' : 'Import refusé', d.text, d.ok ? 'success' : 'error');
  }

  async function copyText(text) {
    try {
      await navigator.clipboard.writeText(text);
      toast('Copié', 'Dans le presse-papiers.', 'success');
    } catch (_) {
      toast('Copie impossible', 'Sélectionne le texte et copie-le à la main.', 'error');
    }
  }

  function downloadText(name, text) {
    try {
      const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = name;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 2000);
    } catch (err) { errToast(err); }
  }

  function startImport() {
    const json = $('tools-json').value.trim();
    if (!json) { toast('Import', 'Colle un JSON ou ouvre un fichier d\'abord.', 'error'); return; }
    const replace = document.querySelector('input[name="tools-mode"]:checked').value === 'replace';
    const run = async () => { $('tools-import-result').className = 'hidden'; await invoke('import_channels', { json, replace }); };
    if (!replace) { run().catch(errToast); return; }
    openPrompt({
      title: 'Remplacer la liste des salons ?',
      intro: 'Les salons absents du fichier seront supprimés, et les personnes qui s\'y trouvent renvoyées dans le salon d\'arrivée. Si le fichier contient une erreur, rien n\'est modifié.',
      ok: 'Remplacer', confirmOnly: true, run,
    });
  }

  // ---- bannis
  function requestBans() { if (S.state.connected && can('ban')) invoke('request_bans').catch(errToast); }

  function renderAdminBans() {
    const bans = S.state.bans || [];
    const fmt = (at) => new Date(at * 1000).toLocaleString(OVi18n.locale(), { dateStyle: 'short', timeStyle: 'short' });
    $('admin-ban-list').innerHTML = bans.length ? bans.map((b) => `
      <div class="flex items-center justify-between gap-3 bg-bg-surface border border-border-subtle rounded-xl px-4 py-3">
        <div class="min-w-0">
          <div translate="no" class="text-sm font-semibold text-ink truncate">${b.nick ? esc(b.nick) : '(sans pseudo)'} <span class="font-mono text-[10px] text-slate-500 font-normal">${esc(b.uid.slice(0, 8))}</span></div>
          <div class="text-[11px] text-slate-400 truncate">${b.reason ? `Motif : ${esc(b.reason)}` : 'Sans motif'} • par ${esc(b.by || '?')} • ${esc(fmt(b.at))}</div>
        </div>
        <button type="button" data-action="unban" data-uid="${esc(b.uid)}" data-nick="${esc(b.nick)}" class="shrink-0 px-3 py-1.5 rounded-lg bg-emerald-500/10 hover:bg-emerald-500/20 border border-emerald-500/30 text-[11px] font-medium text-emerald-300">Lever le ban</button>
      </div>`).join('') : '<div class="text-xs text-slate-500 px-1 py-4">Personne n\'est banni.</div>';
  }

  function unbanUser(uid, nick) {
    openPrompt({
      title: `Lever le bannissement de ${nick || 'cette personne'} ?`,
      intro: 'Elle pourra se reconnecter immédiatement avec la même identité.',
      ok: 'Lever le ban', confirmOnly: true,
      run: async () => invoke('unban', { uid }),
    });
  }

  // ---- Server Hub : serveurs enregistrés (mot de passe facultatif, gardé dans le coffre de mots de passe du système et jamais dans les réglages)
  function saveServers(list, extra) {
    S.saveChain = S.saveChain.then(async () => {
      try {
        await invoke('save_settings', { settings: { ...S.settings, servers: list, ...(extra || {}) } });
      } catch (err) { errToast(err); }
      S.settings = await invoke('get_settings').catch(() => S.settings);
      renderHub(true);
    });
    return S.saveChain;
  }
  const hubServers = () => S.settings.servers || [];

  function renderHub(force) {
    const hub = S.view === 'hub';
    if (!hub) { S.hubSig = ''; return; }
    if (S.sorting) return; // une ligne est en train d'être déplacée
    const cur = S.state.connected ? S.state.server : '';
    // Où en est chaque serveur : l'onglet qui y est connecté, et si une deuxième connexion est possible.
    const free = tabFree();
    const at = hubServers().map((v) => {
      const i = S.order.find((x) => slot(x).state.connected && slot(x).state.server.toLowerCase() === v.address.toLowerCase());
      return i === undefined ? null : { i, twin: free && mayTwin(i), two: onServer(slot(i).state.server_fingerprint).length > 1 };
    });
    const sig = JSON.stringify([hubServers(), cur, at, free, S.status.phase, S.settings.favorite_server, S.settings.auto_connect, S.known, S.avatarVer]);
    if (!force && sig === S.hubSig) return;
    S.hubSig = sig;
    $('hub-save-current').classList.toggle('hidden', !(cur && !hubServers().some((v) => v.address.toLowerCase() === cur.toLowerCase())));
    const list = hubServers();
    const fav = (S.settings.favorite_server || '').toLowerCase();
    $('hub-auto').checked = !!S.settings.auto_connect && !!fav;
    $('hub-auto').disabled = !fav;
    $('hub-auto').title = fav ? '' : 'Choisis d\'abord un serveur préféré avec l\'étoile';
    const STAR_ON = '<svg class="w-4 h-4" fill="currentColor" viewBox="0 0 24 24"><path d="M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7.3L12 17.8 5.7 21.5l1.7-7.3L2 9.5l7.1-.6z"/></svg>';
    const STAR_OFF = '<svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="1.8" viewBox="0 0 24 24"><path stroke-linejoin="round" d="M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7.3L12 17.8 5.7 21.5l1.7-7.3L2 9.5l7.1-.6z"/></svg>';
    $('hub-list').innerHTML = list.length ? list.map((v, i) => {
      const here = at[i];
      const twin = here && here.twin;
      const isFav = fav && v.address.toLowerCase() === fav;
      return `<div data-sort="${esc(v.address)}"${list.length > 1 ? ' title="Glisse cette ligne pour changer l\'ordre"' : ''} class="hub-row flex items-center justify-between gap-3 bg-bg-surface border ${here ? 'border-emerald-500/40' : 'border-border-subtle'} rounded-xl px-4 py-3">
        <div class="min-w-0 flex items-center gap-2.5">
          <button type="button" data-action="hub-fav" data-i="${i}" title="${isFav ? 'Serveur préféré : cliquer pour retirer' : 'Définir comme serveur préféré'}" class="shrink-0 ${isFav ? 'text-amber-300' : 'text-slate-500 hover:text-amber-300'}">${isFav ? STAR_ON : STAR_OFF}</button>
          ${serverPic(serverName(v.address), (S.known[v.address.toLowerCase()] || {}).icon)}
          <div class="min-w-0">
          <div class="text-sm font-semibold text-ink truncate"><span translate="no">${esc(serverName(v.address))}</span>${here ? ' <span class="text-[10px] font-semibold text-emerald-400 ml-1">CONNECTÉ</span>' : ''}</div>
          <div class="text-[11px] font-mono text-slate-400 truncate">${esc(v.address)}${v.nick ? ` • pseudo : ${esc(v.nick)}` : ''}${v.remembered ? ' • mot de passe retenu' : ''}</div>
          </div>
        </div>
        <div class="flex items-center gap-1.5 shrink-0">
          <button type="button" data-action="${twin ? 'srv-twin' : 'hub-connect'}" data-i="${twin ? here.i : i}" ${twin ? 'title="Ouvre une deuxième connexion à ce serveur dans un nouvel onglet"' : here ? `disabled title="${here.two ? 'Tu as déjà deux connexions à ce serveur : c\'est le maximum.' : 'Tu es déjà connecté à ce serveur'}"` : cur && free ? 'title="S\'ouvre dans un nouvel onglet, sans quitter le serveur actuel"' : ''} class="px-3 py-1.5 rounded-lg bg-accent-blue hover:brightness-110 text-on-accent text-[11px] font-semibold disabled:opacity-40 disabled:cursor-not-allowed">${twin ? 'Deuxième connexion' : 'Se connecter'}</button>
          <button type="button" data-action="hub-edit" data-i="${i}" class="px-2.5 py-1.5 rounded-lg bg-bg-base hover:bg-bg-hover border border-border-subtle text-[11px] text-slate-200">Modifier</button>
          <button type="button" data-action="hub-del" data-i="${i}" class="px-2.5 py-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 border border-rose-500/30 text-[11px] text-rose-300">Supprimer</button>
        </div>
      </div>`;
    }).join('') : '<div class="text-xs text-slate-500 px-1 py-6 text-center">Aucun serveur enregistré. Ajoute-en un, ou connecte-toi puis « Enregistrer le serveur actuel ».</div>';
  }

  // Depuis l'écran de connexion directe : ouvre le Server Hub avec le formulaire d'ajout déjà rempli (adresse, pseudo, mot de passe saisi).
  // Rien n'est enregistré tant que « Enregistrer » n'est pas validé dans ce formulaire ; le mot de passe n'ira que dans le coffre de mots de passe du système.
  function saveFromConnectForm() {
    const address = $('in-address').value.trim();
    if (!address) { toast('Adresse manquante', 'Saisis d\'abord l\'adresse du serveur.', 'error'); $('in-address').focus(); return; }
    const known = hubServers().findIndex((v) => v.address.toLowerCase() === address.toLowerCase());
    setView('hub');
    if (known >= 0) { toast('Serveur déjà enregistré', 'Ce serveur est déjà dans le Server Hub : tu peux le modifier ici.', 'info'); openServerEditor(known); return; }
    openServerEditor(-1, { address, nick: $('in-nick').value.trim(), password: $('in-password').value });
  }

  function openServerEditor(i, prefill) {
    const v = i >= 0 ? hubServers()[i] : { name: '', address: '', nick: '', remembered: false };
    if (!v) return;
    S.serverEdit = i;
    $('srv-password').value = (prefill && prefill.password) || ''; $('srv-forget').checked = false;
    $('srv-forget-row').classList.toggle('hidden', !v.remembered);
    $('srv-password').placeholder = v.remembered ? 'Un mot de passe est retenu : laisse vide pour le garder' : 'Laisse vide pour le saisir à chaque connexion';
    $('srv-title').textContent = i >= 0 ? 'Modifier le serveur' : 'Ajouter un serveur';
    $('srv-name').value = v.name; $('srv-address').value = (prefill && prefill.address) || v.address; $('srv-nick').value = (prefill && prefill.nick) || v.nick || '';
    $('srv-error').textContent = '';
    show('modal-server');
    $('srv-name').focus();
  }

  $('server-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const address = $('srv-address').value.trim();
    if (!address) { $('srv-error').textContent = 'Indique l\'adresse du serveur.'; return; }
    const list = hubServers().map((v) => ({ ...v }));
    const old = S.serverEdit >= 0 ? list[S.serverEdit] : null;
    if (list.some((v, j) => j !== S.serverEdit && v.address.toLowerCase() === address.toLowerCase())) { $('srv-error').textContent = 'Ce serveur est déjà dans la liste.'; return; }
    const entry = { name: $('srv-name').value.trim() || address, address, nick: $('srv-nick').value.trim(), remembered: !!(old && old.remembered) };
    const pw = $('srv-password').value;
    const moved = !!old && old.address.toLowerCase() !== address.toLowerCase();
    try {
      if (pw) {
        await invoke('hub_password_set', { address, password: pw });
        entry.remembered = true;
        if (moved && old.remembered) await invoke('hub_password_forget', { address: old.address });
      } else if (entry.remembered && $('srv-forget').checked) {
        await invoke('hub_password_forget', { address: old.address });
        entry.remembered = false;
      } else if (entry.remembered && moved) { // l'adresse change : le mot de passe suit
        const kept = await invoke('hub_password_get', { address: old.address });
        if (kept) { await invoke('hub_password_set', { address, password: kept }); await invoke('hub_password_forget', { address: old.address }); } else entry.remembered = false;
      }
    } catch (err) { $('srv-error').textContent = String(err); return; }
    if (old) list[S.serverEdit] = entry; else list.push(entry);
    // L'adresse du serveur préféré suit s'il est renommé.
    const extra = old && moved && (S.settings.favorite_server || '').toLowerCase() === old.address.toLowerCase() ? { favorite_server: address } : null;
    hide('modal-server');
    S.serverEdit = null;
    saveServers(list, extra);
  });

  function saveCurrentServer() {
    const addr = S.state.server;
    if (!addr || hubServers().some((v) => v.address.toLowerCase() === addr.toLowerCase())) return;
    saveServers([...hubServers(), { name: addr, address: addr, nick: '', remembered: false }]);
  }

  function deleteServer(i) {
    const v = hubServers()[i];
    if (!v) return;
    openPrompt({
      title: `Retirer « ${v.name} » de la liste ?`, intro: v.remembered ? 'Le mot de passe retenu pour ce serveur sera aussi oublié. Le serveur lui-même n\'est pas touché.' : 'Le serveur lui-même n\'est pas touché ; tu pourras le rajouter plus tard.',
      ok: 'Retirer', danger: true, confirmOnly: true,
      run: async () => {
        if (v.remembered) await invoke('hub_password_forget', { address: v.address }).catch(() => {});
        const wasFav = (S.settings.favorite_server || '').toLowerCase() === v.address.toLowerCase();
        return saveServers(hubServers().filter((_, j) => j !== i), wasFav ? { favorite_server: '', auto_connect: false } : null);
      },
    });
  }

  function toggleFavorite(i) {
    const v = hubServers()[i];
    if (!v) return;
    const isFav = (S.settings.favorite_server || '').toLowerCase() === v.address.toLowerCase();
    saveServers(hubServers(), isFav ? { favorite_server: '', auto_connect: false } : { favorite_server: v.address });
  }

  $('hub-auto').addEventListener('change', () => {
    if (!S.settings.favorite_server) { $('hub-auto').checked = false; return; }
    saveServers(hubServers(), { auto_connect: $('hub-auto').checked });
  });

  // Prépare l'écran de connexion avec ce serveur. Si un mot de passe est retenu (ou pour la connexion automatique), on se connecte tout de suite.
  async function hubConnect(i, auto, confirmed) {
    const v = hubServers()[i];
    if (!v) return;
    const cur = S.state.connected ? S.state.server : '';
    if (cur && cur.toLowerCase() === v.address.toLowerCase()) { setView('voice'); return; } // déjà sur ce serveur
    if (cur && openServerTab()) return hubConnect(i, auto, confirmed); // un onglet est libre : on garde le serveur actuel
    if (cur && !auto && !confirmed) { // plus d'onglet libre : on prévient, car cela coupe la connexion actuelle
      openPrompt({
        title: 'Changer de serveur ?', intro: `Tu es connecté à « ${cur} ». Te connecter à « ${v.name} » te déconnectera de ce serveur.`,
        ok: 'Changer de serveur', confirmOnly: true,
        run: () => hubConnect(i, auto, true),
      });
      return;
    }
    if (cur) await invoke('disconnect').catch(errToast); // le moteur coupe l'ancienne session ; l'écran de connexion réapparaît si le mot de passe doit être saisi
    let pw = '';
    let vaultError = '';
    if (v.remembered) {
      try { pw = (await invoke('hub_password_get', { address: v.address })) || ''; } catch (err) { vaultError = String(err); }
      if (!vaultError && !pw) vaultError = 'Le mot de passe retenu pour ce serveur est introuvable dans le coffre de mots de passe du système. Ressaisis-le (ou modifie le serveur dans le Hub pour le retenir de nouveau).';
    }
    $('in-address').value = v.address;
    $('in-nick').value = v.nick || S.settings.nick || '';
    $('in-password').value = pw;
    $('in-token').value = '';
    setView('voice');
    if (vaultError) { // on n'essaie pas de se connecter avec un mot de passe vide : on explique et on laisse le saisir
      toast('Mot de passe retenu indisponible', vaultError, 'error');
      $('in-password').focus();
    } else if (pw || auto) {
      invoke('connect', { req: { address: v.address, nick: $('in-nick').value.trim(), password: pw, token: '' } }).catch(errToast);
    } else {
      $('in-password').focus();
    }
  }

  function renderAdminChannels() {
    const rows = chanDepthFirst(null, 0, []);
    const ARROW_UP = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2.2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M5 15l7-7 7 7"/></svg>';
    const ARROW_DOWN = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2.2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7"/></svg>';
    const ARROW_IN = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2.2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7"/></svg>';
    const ARROW_OUT = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2.2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M15 19l-7-7 7-7"/></svg>';
    const PENCIL = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M15.232 5.232l3.536 3.536M9 13l6.768-6.768a2 2 0 112.828 2.828L11.828 15.83a4 4 0 01-1.414.94L6 18l1.23-4.414A4 4 0 018 13z"/></svg>';
    const TRASH = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"/></svg>';
    const STAR = '<svg class="w-3 h-3 shrink-0 text-amber-300" fill="currentColor" viewBox="0 0 24 24"><title>Salon d\'arrivée</title><path d="M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7.3L12 17.8 5.7 21.5l1.7-7.3L2 9.5l7.1-.6z"/></svg>';
    $('admin-chan-list').innerHTML = rows.map(([c, depth]) => {
      const sibs = childrenOf(c.parent);
      const idx = sibs.findIndex((x) => x.id === c.id);
      const prev = idx > 0 ? sibs[idx - 1] : null;
      const roles = (c.access_groups || []).map((n) => groupByName(n)).filter(Boolean);
      const meta = [];
      if (c.max_users > 0) meta.push(`${c.max_users} places`);
      meta.push(`${c.bitrate_kbps} kbit/s`);
      return `
      <div class="flex items-center gap-2 bg-bg-surface border border-border-subtle rounded-xl pr-2 py-1.5" style="padding-left:${10 + depth * 22}px" data-chan-row="${c.id}">
        <div class="flex items-center gap-2 min-w-0 flex-1">
          <span translate="no" class="text-sm font-medium text-slate-100 truncate">${esc(c.name)}</span>
          ${c.is_default ? STAR : ''}${c.has_password ? LOCK : ''}${c.restricted ? SHIELD : ''}
          <span class="text-[10px] text-slate-500 font-mono shrink-0">${esc(meta.join(' • '))}</span>
          <span class="hidden md:flex items-center gap-2 min-w-0">${roles.map(adminRoleTag).join('')}</span>
        </div>
        <div class="flex items-center gap-0.5 shrink-0">
          <button type="button" class="${ICON_BTN}" title="Monter" data-action="chan-up" data-id="${c.id}" ${idx <= 0 ? 'disabled' : ''}>${ARROW_UP}</button>
          <button type="button" class="${ICON_BTN}" title="Descendre" data-action="chan-down" data-id="${c.id}" ${idx >= sibs.length - 1 ? 'disabled' : ''}>${ARROW_DOWN}</button>
          <button type="button" class="${ICON_BTN}" title="Ranger dans le salon du dessus" data-action="chan-in" data-id="${c.id}" ${prev ? '' : 'disabled'}>${ARROW_IN}</button>
          <button type="button" class="${ICON_BTN}" title="Sortir d'un niveau" data-action="chan-out" data-id="${c.id}" ${c.parent === null ? 'disabled' : ''}>${ARROW_OUT}</button>
          <button type="button" class="${ICON_BTN}" title="Ajouter un sous-salon" data-action="chan-new" data-parent="${c.id}"><span class="text-base leading-none">+</span></button>
          <button type="button" class="${ICON_BTN}" title="Modifier" data-action="chan-edit" data-id="${c.id}">${PENCIL}</button>
          <button type="button" class="${ICON_BTN} hover:!text-rose-400" title="Supprimer" data-action="chan-del" data-id="${c.id}">${TRASH}</button>
        </div>
      </div>`;
    }).join('') || '<div class="text-xs text-slate-500">Aucun salon.</div>';
  }

  function renderAdminRoles() {
    const PENCIL = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M15.232 5.232l3.536 3.536M9 13l6.768-6.768a2 2 0 112.828 2.828L11.828 15.83a4 4 0 01-1.414.94L6 18l1.23-4.414A4 4 0 018 13z"/></svg>';
    const TRASH = '<svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"/></svg>';
    const me = S.state.my_priority;
    $('admin-role-list').innerHTML = [...S.state.groups].sort((a, b) => b.priority - a.priority || a.name.localeCompare(b.name)).map((g) => {
      const editable = g.priority < me;
      const looksOnly = !editable && holdsAll(); // rôle égal ou supérieur au mien : nom et couleur seulement (droit complet requis)
      const perms = (g.permissions || []).includes(ALL_PERMS) ? ['Tous les droits'] : (g.permissions || []).map((p) => (PERM_LABELS[p] ? PERM_LABELS[p][0] : p));
      return `
      <div class="flex items-center gap-3 bg-bg-surface border border-border-subtle rounded-xl px-3 py-2" data-role-row="${esc(g.name)}">
        <span class="role-dot w-3 h-3 rounded-full shrink-0" style="background:${safeColor(g.color)}"></span>
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2"><span translate="no" class="text-sm font-semibold" style="color:${readableColor(g.color)}">${esc(g.display || g.name)}</span><span class="text-[10px] font-mono text-slate-500">${esc(g.name)} • priorité ${g.priority}</span></div>
          <div class="text-[11px] text-slate-400 truncate">${perms.length ? esc(perms.join(', ')) : 'Aucune permission'}</div>
        </div>
        ${editable && can('mute_users') ? `<div class="flex items-center gap-1 shrink-0"><button type="button" data-action="role-silence" data-on="1" data-name="${esc(g.name)}" class="px-2 py-1 rounded-md bg-bg-base hover:bg-bg-hover border border-border-subtle text-[10px] text-amber-300" title="Couper la parole aux membres connectés de ce rôle">Silence</button><button type="button" data-action="role-silence" data-on="0" data-name="${esc(g.name)}" class="px-2 py-1 rounded-md bg-bg-base hover:bg-bg-hover border border-border-subtle text-[10px] text-emerald-300" title="Rendre la parole aux membres connectés de ce rôle">Parole</button></div>` : ''}
        ${looksOnly
          ? `<div class="flex items-center gap-0.5 shrink-0"><button type="button" class="${ICON_BTN}" title="Modifier le nom et la couleur" data-action="role-edit" data-name="${esc(g.name)}">${PENCIL}</button></div>`
          : editable
          ? `<div class="flex items-center gap-0.5 shrink-0">
               <button type="button" class="${ICON_BTN}" title="Modifier" data-action="role-edit" data-name="${esc(g.name)}">${PENCIL}</button>
               <button type="button" class="${ICON_BTN} hover:!text-rose-400" title="Supprimer" data-action="role-del" data-name="${esc(g.name)}">${TRASH}</button>
             </div>`
          : '<span class="text-[10px] text-slate-600 shrink-0" title="Ce rôle est égal ou supérieur au tien : tu ne peux pas le modifier.">verrouillé</span>'}
      </div>`;
    }).join('') || '<div class="text-xs text-slate-500">Aucun rôle.</div>';
  }

  // ---- salons : actions

  function moveChannel(id, parent, index) {
    invoke('move_channel', { id, parent, index }).catch(errToast);
  }

  function adminChannelAction(action, id) {
    const c = S.state.channels.find((x) => x.id === id);
    if (!c) return;
    const sibs = childrenOf(c.parent);
    const idx = sibs.findIndex((x) => x.id === id);
    switch (action) {
      case 'chan-up': if (idx > 0) moveChannel(id, c.parent, idx - 1); break;
      case 'chan-down': if (idx < sibs.length - 1) moveChannel(id, c.parent, idx + 1); break;
      case 'chan-in': if (idx > 0) moveChannel(id, sibs[idx - 1].id, 65535); break;
      case 'chan-out': {
        if (c.parent === null) break;
        const p = S.state.channels.find((x) => x.id === c.parent);
        if (p) moveChannel(id, p.parent, childrenOf(p.parent).findIndex((x) => x.id === p.id) + 1);
        break;
      }
      case 'chan-del':
        openPrompt({
          title: `Supprimer « ${c.name} » ?`,
          intro: 'Les personnes présentes seront renvoyées dans le salon d\'arrivée. Cette action est définitive.',
          ok: 'Supprimer', danger: true, confirmOnly: true,
          run: async () => invoke('delete_channel', { id }),
        });
        break;
      case 'chan-edit': openChannelEditor(id, null); break;
    }
  }

  function pwModeValue() {
    const r = document.querySelector('input[name="chan-pw-mode"]:checked');
    return r ? r.value : 'keep';
  }

  function syncPwField() {
    const set = pwModeValue() === 'set';
    $('chan-pw').disabled = !set;
    $('chan-pw').classList.toggle('opacity-50', !set);
    if (!set) $('chan-pw').value = '';
  }

  function openChannelEditor(id, parent) {
    const c = id ? S.state.channels.find((x) => x.id === id) : null;
    if (id && !c) return;
    S.chanEdit = { id, parent: c ? c.parent : parent };
    $('chan-title').textContent = c ? `Modifier « ${c.name} »` : 'Nouveau salon';
    $('chan-ok').textContent = c ? 'Enregistrer' : 'Créer';
    $('chan-name').value = c ? c.name : '';
    $('chan-max').value = c ? c.max_users : 0;
    $('chan-bitrate').value = c ? c.bitrate_kbps : 64;
    // Le déplacement d'un salon existant se fait avec les flèches de la liste : ici, le parent ne se choisit qu'à la création.
    $('chan-parent-wrap').classList.toggle('hidden', !!c);
    const opts = ['<option value="">(racine)</option>'].concat(chanDepthFirst(null, 0, []).map(([x, d]) => `<option value="${x.id}" translate="no">${'— '.repeat(d)}${esc(x.name)}</option>`));
    $('chan-parent').innerHTML = opts.join('');
    $('chan-parent').value = S.chanEdit.parent === null || S.chanEdit.parent === undefined ? '' : String(S.chanEdit.parent);
    // Mot de passe : jamais relisible, on propose seulement de le garder, le retirer ou en définir un autre.
    $('chan-pw-keep-label').textContent = c && c.has_password ? 'Inchangé (protégé)' : 'Inchangé (aucun)';
    document.querySelector(`input[name="chan-pw-mode"][value="${c ? 'keep' : 'none'}"]`).checked = true;
    $('chan-pw').value = '';
    syncPwField();
    const current = c ? (c.access_groups || []) : [];
    $('chan-roles').innerHTML = S.state.groups.map((g) => `
      <label class="flex items-center gap-1.5 text-xs"><input type="checkbox" data-role="${esc(g.name)}" class="accent-sky-500" ${current.includes(g.name) ? 'checked' : ''}>${adminRoleTag(g)}</label>`).join('')
      || '<span class="text-xs text-slate-500">Aucun rôle défini.</span>';
    $('chan-default').checked = !!(c && c.is_default);
    $('chan-default').disabled = !!(c && c.is_default); // on change de salon d'arrivée en en choisissant un autre
    $('chan-default-wrap').classList.toggle('hidden', !c);
    show('modal-chan');
    $('chan-name').focus();
  }

  function submitChannel() {
    const e = S.chanEdit;
    if (!e) return;
    const name = $('chan-name').value.trim();
    if (!name) { toast('Salon', 'Donne un nom au salon.', 'error'); return; }
    const mode = pwModeValue();
    const pw = $('chan-pw').value;
    if (mode === 'set' && !pw) { toast('Salon', 'Saisis le nouveau mot de passe (ou choisis « Aucun »).', 'error'); return; }
    const groups = [...document.querySelectorAll('#chan-roles input[data-role]:checked')].map((x) => x.dataset.role);
    const parentVal = e.id ? e.parent : ($('chan-parent').value === '' ? null : Number($('chan-parent').value));
    const args = {
      id: e.id,
      parent: parentVal,
      name,
      maxUsers: Math.max(0, Math.min(999, Number($('chan-max').value) || 0)),
      bitrateKbps: Math.max(8, Math.min(512, Number($('chan-bitrate').value) || 64)),
      password: mode === 'keep' || (mode === 'none' && !e.id) ? null : mode === 'none' ? '' : pw,
      groups,
    };
    const makeDefault = e.id && $('chan-default').checked && !$('chan-default').disabled;
    hide('modal-chan');
    S.chanEdit = null;
    invoke('save_channel', args)
      .then(() => (makeDefault ? invoke('set_default_channel', { id: e.id }) : null))
      .catch(errToast);
  }

  // ---- rôles : actions

  function openRoleEditor(name) {
    const g = name ? groupByName(name) : null;
    if (name && !g) return;
    const me = S.state.my_priority;
    const looksOnly = !!g && g.priority >= me && holdsAll(); // seul l'aspect (nom affiché, couleur) peut changer ; priorité et droits restent figés
    S.roleEdit = { name: g ? g.name : null, looksOnly };
    $('role-title').textContent = g ? `Modifier le rôle « ${g.display || g.name} »` : 'Nouveau rôle';
    $('role-ok').textContent = g ? 'Enregistrer' : 'Créer';
    $('role-display').value = g ? g.display : '';
    $('role-name').value = g ? g.name : '';
    $('role-name').disabled = !!g;
    $('role-color').value = g && /^#[0-9a-fA-F]{6}$/.test(g.color) ? g.color : '#38bdf8';
    $('role-priority').value = g ? g.priority : Math.max(1, Math.min(10, me - 1));
    $('role-priority').max = String(Math.max(1, me - 1));
    $('role-priority').disabled = looksOnly;
    $('role-priority-hint').textContent = looksOnly ? '(non modifiable)' : `(1 à ${Math.max(1, me - 1)})`;
    $('role-looks-note').classList.toggle('hidden', !looksOnly);
    const has = new Set(g ? (g.permissions || []) : []);
    const all = has.has(ALL_PERMS);
    const row = (key, label, tip, checked, disabled) => `
      <label class="flex items-start gap-2 text-xs ${disabled ? 'text-slate-600' : 'text-slate-300'}" title="${esc(disabled ? 'Tu ne possèdes pas cette permission : tu ne peux ni l\'accorder ni la retirer.' : tip)}">
        <input type="checkbox" data-perm="${esc(key)}" class="accent-sky-500 mt-0.5" ${checked ? 'checked' : ''} ${disabled ? 'disabled' : ''}>
        <span><span class="font-medium">${esc(label)}</span> <span class="text-slate-500">— ${esc(tip)}</span></span>
      </label>`;
    $('role-perms').innerHTML = permOrder().map((p) => row(p, PERM_LABELS[p][0], PERM_LABELS[p][1], all || has.has(p), looksOnly || !can(p))).join('')
      + (holdsAll() ? row(ALL_PERMS, 'Tous les droits', 'inclut ceux qui seront ajoutés plus tard (réservé aux administrateurs).', all, looksOnly) : '');
    show('modal-role');
    (g ? $('role-display') : $('role-name')).focus();
  }

  function submitRole() {
    const e = S.roleEdit;
    if (!e) return;
    const display = $('role-display').value.trim();
    const name = e.name || $('role-name').value.trim().toLowerCase();
    if (!name || !/^[a-z0-9_-]{1,24}$/.test(name)) { toast('Rôle', 'Identifiant : lettres minuscules, chiffres, « - » et « _ » (24 caractères au plus).', 'error'); return; }
    if (!display) { toast('Rôle', 'Donne un nom affiché au rôle.', 'error'); return; }
    const old = e.looksOnly ? groupByName(e.name) : null;
    if (e.looksOnly && !old) { hide('modal-role'); S.roleEdit = null; return; }
    const priority = old ? old.priority : Number($('role-priority').value);
    if (!old && (!(priority >= 1) || priority >= S.state.my_priority)) { toast('Rôle', `La priorité doit être comprise entre 1 et ${S.state.my_priority - 1} (strictement sous la tienne).`, 'error'); return; }
    let permissions = [...document.querySelectorAll('#role-perms input[data-perm]:checked')].map((x) => x.dataset.perm);
    if (permissions.includes(ALL_PERMS)) permissions = [ALL_PERMS];
    if (old) permissions = [...(old.permissions || [])]; // aspect seulement : on renvoie les droits tels quels
    const args = { isNew: !e.name, name, display, color: $('role-color').value, priority: Math.round(priority), permissions };
    hide('modal-role');
    S.roleEdit = null;
    invoke('save_group', args).catch(errToast);
  }

  function deleteRole(name) {
    const g = groupByName(name);
    if (!g) return;
    openPrompt({
      title: `Supprimer le rôle « ${g.display || g.name} » ?`,
      intro: 'Toutes les personnes qui l\'ont le perdent aussitôt. Un rôle encore réservé à un salon ne peut pas être supprimé.',
      ok: 'Supprimer', danger: true, confirmOnly: true,
      run: async () => invoke('delete_group', { name }),
    });
  }

  // ------------------------------------------------------------------ déplacements et silence (administrateurs)
  // Le serveur décide (droits, priorités) ; ici on prépare la demande. Les personnes de rang égal ou supérieur sont ignorées.

  const userBySession = (id) => S.state.users.find((u) => u.session === id);

  // Personnes visées quand on agit sur `u` : toute la sélection si `u` en fait partie, sinon `u` seul.
  function actionTargets(u) {
    if (S.multi.size > 1 && S.multi.has(u.session)) return multiUsers().filter(rankOk);
    return [u];
  }

  // Sélection actuelle utilisable pour « déplacer ici » : la sélection multiple, à défaut l'utilisateur affiché à droite.
  function movableSelection() {
    if (S.multi.size) return multiUsers().filter(rankOk);
    const u = selectedUser();
    return u && u.session !== S.state.me ? [u] : [];
  }

  function openMovePicker(users) {
    const sessions = users.map((u) => u.session);
    if (!sessions.length) return;
    S.moveTargets = sessions;
    $('move-title').textContent = sessions.length === 1 ? `Déplacer ${users[0].nick} vers…` : `Déplacer ${sessions.length} personnes vers…`;
    $('move-list').innerHTML = chanDepthFirst(null, 0, []).map(([c, d]) => `
      <button type="button" data-action="move-pick" data-id="${c.id}" class="w-full flex items-center gap-2 px-3 py-2 rounded-lg text-left text-xs text-slate-200 bg-bg-base hover:bg-bg-hover border border-border-subtle" style="padding-left:${12 + d * 18}px">
        <span translate="no" class="truncate flex-1">${esc(c.name)}</span>${c.has_password ? LOCK : ''}${c.restricted ? SHIELD : ''}
      </button>`).join('');
    show('modal-move');
  }

  function moveUsersTo(users, channel) {
    const sessions = users.map((u) => u.session);
    if (!sessions.length) return;
    invoke('move_users', { sessions, channel }).catch(errToast);
  }

  // Rôles que je peux déplacer vers ce salon : rang strictement inférieur au mien, avec au moins une personne connectée,
  // d'un rang inférieur au mien aussi, qui n'y est pas déjà.
  function movableRoles(channel) {
    const st = S.state;
    const out = [];
    for (const g of (st.groups || [])) {
      if (g.priority >= st.my_priority) continue;
      const count = st.users.filter((u) => u.session !== st.me && u.groups.includes(g.name) && u.channel !== channel && userPriority(u) < st.my_priority).length;
      if (count) out.push({ name: g.name, display: g.display || g.name, color: g.color, count });
    }
    return out.sort((a, b) => a.display.localeCompare(b.display, 'fr'));
  }

  function moveGroupTo(name, channel) {
    if (!groupByName(name)) return;
    invoke('move_group', { group: name, channel }).catch(errToast);
  }

  function silenceUsers(users, on) {
    // Une demande par personne : le serveur répond par un résumé pour chacune.
    for (const u of users) invoke('silence', { kind: 'user', id: String(u.session), on }).catch(errToast);
  }

  function silenceChannel(id, on) {
    const ch = channelById(id);
    if (!ch) return;
    openPrompt({
      title: on ? `Réduire au silence « ${ch.name} » ?` : `Rendre la parole à « ${ch.name} » ?`,
      intro: on
        ? 'Les personnes présentes en ce moment ne pourront plus parler. Les rôles égaux ou supérieurs au tien, et toi-même, gardent la parole. Ceux qui arriveront ensuite parleront normalement.'
        : 'Les personnes présentes en ce moment pourront de nouveau parler.',
      ok: on ? 'Réduire au silence' : 'Rendre la parole', danger: on, confirmOnly: true,
      run: async () => invoke('silence', { kind: 'channel', id: String(id), on }),
    });
  }

  function silenceRole(name, on) {
    const g = groupByName(name);
    if (!g) return;
    openPrompt({
      title: on ? `Réduire au silence le rôle « ${g.display || g.name} » ?` : `Rendre la parole au rôle « ${g.display || g.name} » ?`,
      intro: on
        ? 'Toutes les personnes connectées qui ont ce rôle ne pourront plus parler, quel que soit leur salon (sauf celles de rang égal ou supérieur au tien). L\'interdiction suit leur identité tant que le serveur n\'est pas redémarré.'
        : 'Toutes les personnes connectées qui ont ce rôle pourront de nouveau parler.',
      ok: on ? 'Réduire au silence' : 'Rendre la parole', danger: on, confirmOnly: true,
      run: async () => invoke('silence', { kind: 'group', id: name, on }),
    });
  }

  // Une sélection de plusieurs personnes sert à déplacer, réduire au silence, chuchoter (profils) ou donner des rôles.
  // Qui peut s'y trouver ne dépend plus du rang : chaque action ignore ensuite les personnes qu'elle n'a pas le droit de viser.
  const canSelectMany = () => can('move_users') || can('mute_users') || can('whisper') || can('manage_groups');
  const rankOk = (u) => S.state.my_priority > userPriority(u);
  const multiUsers = () => [...S.multi].map(userBySession).filter(Boolean);

  // Maj + clic : toute la plage visible entre deux personnes (dans l'ordre de la liste).
  function rangeSelect(from, to) {
    if (!canSelectMany()) return false;
    const order = [...document.querySelectorAll('#channel-tree [data-action="user"]')].map((el) => Number(el.dataset.session));
    const i = order.indexOf(from), j = order.indexOf(to);
    if (i < 0 || j < 0) return false;
    S.multi.clear();
    for (const id of order.slice(Math.min(i, j), Math.max(i, j) + 1)) if (id !== S.state.me && userBySession(id)) S.multi.add(id);
    return true;
  }

  function toggleMulti(session) {
    if (!canSelectMany()) return false;
    const actionable = (id) => { const u = userBySession(id); return !!u && id !== S.state.me; };
    if (!actionable(session)) return false; // soi-même : jamais dans une sélection
    // La personne déjà affichée à droite entre dans la sélection avec la première personne ajoutée.
    if (!S.multi.size && S.selected && S.selected !== session && actionable(S.selected)) S.multi.add(S.selected);
    S.multi.has(session) ? S.multi.delete(session) : S.multi.add(session);
    S.selected = session;
    return true;
  }

  // ---- disposition : menu de gauche réductible aux icônes, volet de droite masquable, séparateurs déplaçables à la souris.
  // Les choix sont retenus sur cet ordinateur (stockage local de la fenêtre) ; un double-clic sur un séparateur rend sa taille d'origine.
  const LAYOUT_DEFAULT = { navCollapsed: false, inspHidden: false, nav: 224, list: 288, insp: 288 };
  const LAYOUT_LIMITS = { nav: [180, 360], list: [200, 520], insp: [240, 520] };
  const NAV_COLLAPSE_BELOW = 130; // en tirant le séparateur du menu en dessous de cette largeur, il se réduit aux icônes
  const clampPx = (k, v) => Math.round(Math.max(LAYOUT_LIMITS[k][0], Math.min(LAYOUT_LIMITS[k][1], Number(v) || LAYOUT_DEFAULT[k])));
  function loadLayout() {
    let o = {};
    try { o = JSON.parse(localStorage.getItem('riftcom-layout') || '{}') || {}; } catch (_) { o = {}; }
    return {
      navCollapsed: o.navCollapsed === true, inspHidden: o.inspHidden === true,
      nav: clampPx('nav', o.nav), list: clampPx('list', o.list), insp: clampPx('insp', o.insp),
    };
  }
  // Place minimale gardée au chat. Quand la fenêtre rétrécit, les colonnes se serrent (menu, puis liste, puis volet de droite) sans
  // toucher aux largeurs choisies : elles reviennent dès que la place revient.
  const CHAT_MIN = 340;
  const NAV_ICONS = 64;
  function fitLayout() {
    const L = S.layout;
    const insp = !L.inspHidden && window.innerWidth >= 1024; // même seuil que « lg: » dans index.html
    const w = { nav: L.navCollapsed ? NAV_ICONS : L.nav, list: L.list, insp: insp ? L.insp : 0 };
    let over = w.nav + w.list + w.insp + CHAT_MIN - window.innerWidth;
    for (const k of ['nav', 'list', 'insp']) {
      if (over <= 0) break;
      if ((k === 'nav' && L.navCollapsed) || (k === 'insp' && !insp)) continue;
      const cut = Math.min(over, w[k] - LAYOUT_LIMITS[k][0]);
      w[k] -= cut;
      over -= cut;
    }
    return w;
  }
  function applyLayout(save = true) {
    const L = S.layout;
    const w = fitLayout();
    const root = document.documentElement.style;
    root.setProperty('--nav-w', `${L.navCollapsed ? L.nav : w.nav}px`);
    root.setProperty('--list-w', `${w.list}px`);
    root.setProperty('--insp-w', `${w.insp || L.insp}px`);
    document.body.classList.toggle('nav-collapsed', L.navCollapsed);
    document.body.classList.toggle('insp-hidden', L.inspHidden);
    const nt = document.querySelector('[data-action="nav-toggle"]');
    if (nt) nt.setAttribute('aria-expanded', String(!L.navCollapsed));
    const it = document.querySelector('[data-action="insp-toggle"]');
    if (it) it.setAttribute('aria-pressed', String(!L.inspHidden));
    if (save) { try { localStorage.setItem('riftcom-layout', JSON.stringify(L)); } catch (_) { /* stockage indisponible : sans gravité */ } }
  }
  function setPaneWidth(which, px) {
    if (which === 'nav' && px < NAV_COLLAPSE_BELOW) { S.layout.navCollapsed = true; applyLayout(); return; }
    // On ne tire pas une colonne au-delà de ce qui tient à l'écran : sinon le séparateur se décrocherait de la souris.
    const w = fitLayout();
    const room = window.innerWidth - CHAT_MIN - (w.nav + w.list + w.insp - w[which]);
    S.layout[which] = clampPx(which, Math.min(px, Math.max(room, LAYOUT_LIMITS[which][0])));
    applyLayout();
  }
  function initLayout() {
    S.layout = loadLayout();
    applyLayout(false);
    window.addEventListener('resize', () => applyLayout(false));
    // Les titres des boutons du menu servent d'info-bulle quand seules les icônes restent.
    document.querySelectorAll('#nav-aside [data-action="nav"]').forEach((b) => {
      const label = b.querySelector('[data-nav-label]');
      if (label && !b.title) b.title = label.textContent.trim();
    });
    const edge = { nav: (el) => document.getElementById('nav-aside'), list: () => document.getElementById('list-pane'), insp: () => document.getElementById('insp-pane') };
    let drag = null;
    document.addEventListener('pointerdown', (e) => {
      const sp = e.target.closest && e.target.closest('.splitter');
      if (!sp || e.button > 0) return;
      e.preventDefault();
      drag = { which: sp.dataset.split, el: sp };
      sp.classList.add('active');
      document.body.classList.add('resizing');
      try { sp.setPointerCapture(e.pointerId); } catch (_) { /* pas de capture (tests) : les événements du document suffisent */ }
    });
    document.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const pane = edge[drag.which]();
      if (!pane) return;
      const r = pane.getBoundingClientRect();
      setPaneWidth(drag.which, drag.which === 'insp' ? r.right - e.clientX : e.clientX - r.left);
    });
    const stop = () => {
      if (!drag) return;
      drag.el.classList.remove('active');
      document.body.classList.remove('resizing');
      drag = null;
    };
    document.addEventListener('pointerup', stop);
    document.addEventListener('pointercancel', stop);
    document.addEventListener('dblclick', (e) => {
      const sp = e.target.closest && e.target.closest('.splitter');
      if (!sp) return;
      S.layout[sp.dataset.split] = LAYOUT_DEFAULT[sp.dataset.split];
      applyLayout();
    });
    // Au clavier : flèches gauche / droite sur un séparateur sélectionné.
    document.addEventListener('keydown', (e) => {
      const sp = e.target.closest && e.target.closest('.splitter');
      if (!sp || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
      e.preventDefault();
      const which = sp.dataset.split;
      const dir = (e.key === 'ArrowRight' ? 1 : -1) * (which === 'insp' ? -1 : 1);
      setPaneWidth(which, S.layout[which] + dir * (e.shiftKey ? 48 : 16));
    });
  }
  function toggleNav() { S.layout.navCollapsed = !S.layout.navCollapsed; applyLayout(); }
  function toggleInspector() { S.layout.inspHidden = !S.layout.inspHidden; applyLayout(); }

  // ---- thèmes : fichiers CSS qui redéfinissent les variables de couleur (voir app.css). Fournis : themes/<id>/theme.css ;
  // créés par l'utilisateur : dossier « themes » de la configuration, lus par le moteur (commande user_themes).
  const DEFAULT_THEME = 'riftcom-sombre';
  const builtinThemes = () => (Array.isArray(window.OV_THEMES) ? window.OV_THEMES : []);
  const allThemes = () => {
    const ids = new Set(builtinThemes().map((t) => t.id));
    return [...builtinThemes(), ...(S.userThemes || []).filter((t) => !ids.has(t.id))];
  };
  // Le CSS d'un thème de l'utilisateur passe par une feuille de style construite en JavaScript, JAMAIS par une balise <style> écrite dans
  // index.html : Tauri ajouterait alors un « nonce » à la politique de sécurité, ce qui désactive tous les styles en ligne (couleurs de rôle…).
  function setUserThemeCss(css) {
    try {
      if (!S.userSheet) S.userSheet = new CSSStyleSheet();
      S.userSheet.replaceSync(css);
      if (!document.adoptedStyleSheets.includes(S.userSheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, S.userSheet];
      const old = document.getElementById('theme-css-user');
      if (old) old.remove();
    } catch (_) { // navigateur sans feuilles construites (jsdom des tests) : repli sur une balise créée à la volée
      let el = document.getElementById('theme-css-user');
      if (!el) { el = document.createElement('style'); el.id = 'theme-css-user'; document.head.appendChild(el); }
      el.textContent = css;
    }
  }
  function applyTheme(id) {
    const list = allThemes();
    const t = list.find((x) => x.id === id) || list.find((x) => x.id === DEFAULT_THEME) || { id: DEFAULT_THEME, scheme: 'dark' };
    const link = $('theme-css');
    if (typeof t.css === 'string') { // thème de l'utilisateur : son CSS est injecté tel quel
      setUserThemeCss(t.css);
      link.removeAttribute('href');
    } else {
      setUserThemeCss('');
      link.setAttribute('href', `themes/${t.id}/theme.css`);
    }
    document.documentElement.dataset.theme = t.id;
    document.documentElement.style.colorScheme = t.scheme === 'light' ? 'light' : 'dark';
    S.theme = t.id;
    S.themeBg = null; // les couleurs de rôle lisibles dépendent du fond : à recalculer
    S.readable = null;
    try { localStorage.setItem('riftcom-theme', t.id); } catch (_) { /* stockage indisponible : sans gravité */ }
    // Le CSS d'un fichier se charge après coup : on redessine une fois qu'il est là.
    const redraw = () => { S.themeBg = null; S.readable = null; if (S.state) render(); };
    if (typeof t.css === 'string') redraw(); else link.addEventListener('load', redraw, { once: true });
    return t.id;
  }
  async function loadUserThemes() {
    try { S.userThemes = (await invoke('user_themes')) || []; } catch (_) { S.userThemes = []; }
  }
  function fillThemes() {
    const sel = $('set-theme');
    sel.innerHTML = allThemes().map((t) => `<option value="${esc(t.id)}" translate="no">${esc(t.name)}${t.author && !builtinThemes().some((b) => b.id === t.id) ? ` — ${esc(t.author)}` : ''}</option>`).join('');
    sel.value = S.theme || DEFAULT_THEME;
  }

  // Langue : « auto » (langue du système), « fr », « en »… Le choix est retenu par le moteur (menu de la zone de notification).
  function fillLanguages() {
    const sel = $('set-lang');
    sel.innerHTML = '<option value="auto">Automatique (langue du système)</option>'
      + OVi18n.langs().map((l) => `<option value="${l.code}" translate="no">${l.name}</option>`).join('');
    sel.value = (S.settings && S.settings.language) || 'auto';
  }
  function applyLanguage(pref) {
    if (pref && pref !== OVi18n.pref()) OVi18n.set(pref);
    invoke('set_ui_language', { lang: OVi18n.lang() }).catch(() => {});
  }

  async function boot() {
    initLayout();
    buildVu();
    await T.event.listen('riftcom', (e) => onEvent(e.payload));
    await T.event.listen('riftcom-update', (e) => { if (S.update && S.update.step === 'download') { S.update.percent = e.payload; renderUpdate(); } });
    layoutLabels = (await invoke('key_labels').catch(() => ({}))) || {};
    S.settings = await invoke('get_settings');
    applyLanguage(S.settings.language);
    await loadUserThemes();
    applyTheme(S.settings.theme);
    S.state = await invoke('get_state');
    await loadKnown();
    renderServerTabs();
    try {
      const info = await invoke('app_info');
      S.autoUpdate = !!info.auto_update;
      S.clipWarn = !!info.linux; // ailleurs, le système règle bien le micro
      $('ptt-help').classList.toggle('hidden', !!info.linux);
      $('ptt-help-linux').classList.toggle('hidden', !info.linux || !!info.limited_keys || !!info.system_shortcuts);
      $('ptt-help-wayland').classList.toggle('hidden', !info.limited_keys);
      $('ptt-help-portal').classList.toggle('hidden', !info.system_shortcuts);
      $('app-version').textContent = `v${info.version}`;
      $('app-version').title = `Version de l'application — protocole réseau ${info.protocol}`;
    } catch (_) { /* version non affichée : sans gravité */ }
    $('in-address').value = S.settings.address || '';
    $('in-nick').value = S.settings.nick || '';
    renderConnect();
    render();
    setTimeout(() => checkUpdates(false, 1), 4000); // sans gêner le démarrage
    setInterval(() => checkUpdates(false), 3600 * 1000); // l'application reste ouverte longtemps : on re-vérifie (au plus une fois par jour)
    if (!S.state.connected) ($('in-address').value ? $('in-password') : $('in-address')).focus();
    // Serveur préféré : connexion automatique au lancement (le Server Hub reste utilisable si elle échoue).
    if (!S.state.connected && S.settings.auto_connect && S.settings.favorite_server) {
      const fav = S.settings.favorite_server.toLowerCase();
      const i = (S.settings.servers || []).findIndex((v) => v.address.toLowerCase() === fav);
      if (i >= 0) await hubConnect(i, true);
    }
  }

  boot().catch((e) => {
    document.body.insertAdjacentHTML('beforeend', `<pre class="fixed bottom-2 left-2 text-xs text-rose-400">${esc(e)}</pre>`);
  });
})();
