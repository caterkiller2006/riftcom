'use strict';
const $ = (id) => document.getElementById(id);
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args || {});
const show = (el, on) => el.classList.toggle('hide', !on);
const t = (s) => OVi18n.t(s);
const S = { st: null, view: null, formLoaded: false, busy: false };

// Le texte français d'origine reste dans `data-src` : au changement de langue, on le retraduit (sinon un message affiché
// dans l'ancienne langue y resterait).
function msg(el, text, kind) {
  el.dataset.src = text || '';
  el.textContent = t(text || '');
  el.className = 'msg ' + (kind || 'bad') + (text ? '' : ' hide');
}
async function copy(text, btn) {
  try { await navigator.clipboard.writeText(text); } catch (e) { return; }
  const old = btn.textContent; btn.textContent = 'Copié ✓'; setTimeout(() => { btn.textContent = old; }, 1400);
}
function uptime(since) {
  if (!since) return '';
  const s = Math.max(0, Math.floor(Date.now() / 1000) - since);
  const d = Math.floor(s / 86400), h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60);
  return t(d ? `${d} j ${h} h` : h ? `${h} h ${m} min` : `${m} min`);
}

// ------------------------------------------------------------ assistant
const W = { pass: null, step: 1 };
function wizardStep(n) {
  W.step = n;
  ['w1', 'w2', 'w3'].forEach((id, i) => show($(id), i + 1 === n));
  ['st1', 'st2', 'st3'].forEach((id, i) => $(id).classList.toggle('on', i + 1 <= n));
}
$('w-open').addEventListener('change', () => { const o = $('w-open').checked; $('w-pass').disabled = o; $('w-pass2').disabled = o; });
$('w1-next').addEventListener('click', () => {
  const err = $('w1-err');
  if ($('w-open').checked) { W.pass = ''; msg(err, ''); return wizardStep(2); }
  const p = $('w-pass').value;
  if (p.length < 4) return msg(err, 'Le mot de passe doit faire au moins 4 caractères (ou coche « serveur ouvert »).');
  if (p !== $('w-pass2').value) return msg(err, 'Les deux mots de passe ne sont pas identiques.');
  W.pass = p; msg(err, ''); wizardStep(2);
});
$('w2-back').addEventListener('click', () => wizardStep(1));
$('w2-go').addEventListener('click', async () => {
  const port = parseInt($('w-port').value, 10);
  if (!(port >= 1024 && port <= 65535)) return msg($('w2-err'), 'Choisis un port entre 1024 et 65535.');
  $('w2-go').disabled = true; $('w2-go').textContent = 'Installation…'; msg($('w2-err'), '');
  try {
    const note = await invoke('apply_settings', { change: { port, password: W.pass, log_chat: false, autostart: $('w-auto').checked } });
    await refresh();
    renderDone(port, note);
    wizardStep(3);
  } catch (e) { msg($('w2-err'), String(e)); }
  $('w2-go').disabled = false; $('w2-go').textContent = 'Installer et démarrer';
});
function renderDone(port, note) {
  const st = S.st, box = $('w3-body');
  box.innerHTML = '';
  const add = (html) => { const d = document.createElement('div'); d.innerHTML = html; box.appendChild(d); return d; };
  add(`<div class="msg ok">${t('Le serveur écoute sur le port UDP')} <b>${port}</b>.</div>`);
  if (st.imported) add('<div class="msg ok">Les données de ton ancien serveur (clé d\'identité, salons, rôles, utilisateurs) ont été reprises : tes utilisateurs te retrouvent sans rien refaire.</div>');
  if (note) { const d = add('<div class="msg warn"></div>'); d.firstChild.textContent = note; }
  add('<label>Empreinte du serveur (à communiquer à tes utilisateurs)</label>');
  const fp = add('<div class="mono"></div>'); fp.firstChild.textContent = st.fingerprint || '—';
  if (st.admin_token) {
    add('<label>Ta clé de privilège administrateur (à usage unique)</label>');
    const t = add('<div class="mono"></div>'); t.firstChild.textContent = st.admin_token;
    const b = document.createElement('button'); b.className = 'small'; b.textContent = 'Copier la clé'; b.style.marginTop = '8px';
    b.addEventListener('click', () => copy(st.admin_token, b)); box.appendChild(b);
    add('<p style="margin-top:8px">Dans le client Riftcom, saisis-la dans « Clé de privilège » à ta première connexion : tu deviens administrateur.</p>');
  }
  add('<p>Le serveur continue de tourner quand tu fermes cette fenêtre : retrouve-le dans la zone de notifications, près de l\'horloge (clic droit pour changer le port ou quitter).</p>');
}
$('w3-done').addEventListener('click', async () => { await invoke('hide_window'); S.formLoaded = false; render(); });

// ------------------------------------------------------------ tableau de bord
function fillForm() {
  const st = S.st;
  $('d-port').value = st.port; $('d-pass').value = ''; $('d-open').checked = !st.has_password;
  $('d-pass').disabled = $('d-open').checked;
  $('d-auto').checked = st.autostart; $('d-logchat').checked = st.log_chat;
  S.formLoaded = true;
}
function fillLang() {
  const sel = $('d-lang');
  if (!sel.options.length) {
    sel.innerHTML = '<option value="auto">Automatique (langue du système)</option>' + OVi18n.langs().map((l) => `<option value="${l.code}" translate="no">${l.name}</option>`).join('');
  }
  sel.value = OVi18n.pref(); // le choix en cours, pas l'état du serveur (relu seulement toutes les 2 s)
}
$('d-lang').addEventListener('change', async () => {
  OVi18n.set($('d-lang').value);
  try { await invoke('set_language', { pref: OVi18n.pref(), lang: OVi18n.lang() }); } catch (e) { /* ignoré */ }
});
document.addEventListener('ov-lang', () => {
  document.querySelectorAll('[data-src]').forEach((el) => { el.textContent = t(el.dataset.src); });
  if (S.st && S.view === 'dash') renderDash();
  fillLang();
  renderUpdate();
  if (S.firewall === false) checkFirewall();
});
$('d-open').addEventListener('change', () => { $('d-pass').disabled = $('d-open').checked; });
$('d-apply').addEventListener('click', async () => {
  const st = S.st, out = $('d-apply-msg');
  const port = parseInt($('d-port').value, 10);
  if (!(port >= 1024 && port <= 65535)) return msg(out, 'Choisis un port entre 1024 et 65535.');
  let password = null;
  if ($('d-open').checked) password = '';
  else if ($('d-pass').value) password = $('d-pass').value;
  else if (!st.has_password) return msg(out, 'Choisis un mot de passe, ou coche « serveur ouvert ».');
  if (password !== null && password !== '' && password.length < 4) return msg(out, 'Le mot de passe doit faire au moins 4 caractères.');
  const portChanged = port !== st.port;
  $('d-apply').disabled = true; msg(out, portChanged ? 'Redémarrage sur le nouveau port… (Windows peut demander une autorisation)' : 'Redémarrage…', 'warn');
  try {
    const note = await invoke('apply_settings', { change: { port, password, log_chat: $('d-logchat').checked, autostart: $('d-auto').checked } });
    await refresh(); fillForm(); checkFirewall();
    msg(out, note ? 'Appliqué. ' + note : 'Appliqué : le serveur a redémarré.', note ? 'warn' : 'ok');
  } catch (e) { msg(out, String(e)); await refresh(); }
  $('d-apply').disabled = false;
});
$('d-mk').addEventListener('click', async () => {
  try {
    const t = await invoke('create_token', { group: $('d-role').value });
    $('d-newtoken-v').textContent = t; show($('d-newtoken'), true);
  } catch (e) { alert(String(e)); }
});
$('d-newtoken-copy').addEventListener('click', (e) => copy($('d-newtoken-v').textContent, e.target));
$('d-fp-copy').addEventListener('click', (e) => copy($('d-fp').textContent, e.target));
$('d-token-copy').addEventListener('click', (e) => copy($('d-token').textContent, e.target));
$('d-hide').addEventListener('click', () => invoke('hide_window'));
$('d-data').addEventListener('click', () => invoke('open_data_dir'));
$('d-logs-dir').addEventListener('click', () => invoke('open_logs_dir'));
$('d-quit').addEventListener('click', () => { if (confirm('Quitter arrête le serveur : tous les utilisateurs seront déconnectés. Continuer ?')) invoke('quit_app'); });
$('d-fw-open').addEventListener('click', async () => {
  try { await invoke('open_firewall'); } catch (e) { msg($('d-fw'), String(e), 'warn'); return; }
  checkFirewall();
});

async function checkFirewall() {
  let open = false;
  try { open = await invoke('firewall_status'); } catch (e) { /* ignoré */ }
  S.firewall = open;
  msg($('d-fw'), open ? '' : `Le pare-feu Windows ne semble pas laisser entrer le port UDP ${S.st.port} : personne ne pourra se connecter de l'extérieur. Clique sur « Réparer la règle de pare-feu » en bas.`, 'warn');
}

// Les rôles peuvent être créés pendant que le serveur tourne : on relit la liste régulièrement et dès qu'on ouvre le menu,
// sans toucher à la sélection en cours.
async function loadRoles() {
  try {
    const roles = await invoke('list_roles');
    const sig = JSON.stringify(roles);
    // Même liste pour la clé de privilège (d-role) et pour le rôle d'une clé d'API (a-keyrole, « api » d'abord par défaut).
    for (const sel of [$('d-role'), $('a-keyrole')]) {
      if (sel.dataset.sig === sig) continue;
      const keep = sel.value;
      sel.innerHTML = '';
      roles.forEach(([name, display]) => { const o = document.createElement('option'); o.value = name; o.textContent = (display && sel === $('a-keyrole')) ? `${display} (${name})` : (display || name); sel.appendChild(o); });
      if (keep && roles.some(([n]) => n === keep)) sel.value = keep;
      else if (sel === $('a-keyrole') && roles.some(([n]) => n === 'api')) sel.value = 'api';
      sel.dataset.sig = sig;
    }
  } catch (e) { /* ignoré */ }
}
$('d-role').addEventListener('mousedown', loadRoles);
$('d-role').addEventListener('focus', loadRoles);
$('a-keyrole').addEventListener('mousedown', loadRoles);
$('a-keyrole').addEventListener('focus', loadRoles);

async function refreshLogs() {
  if (!$('d-logs-box').open) return;
  try {
    const lines = await invoke('get_logs');
    const pre = $('d-logs'); const bottom = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 8;
    pre.textContent = lines.join('\n'); if (bottom) pre.scrollTop = pre.scrollHeight;
  } catch (e) { /* ignoré */ }
}

function renderDash() {
  const st = S.st;
  $('d-dot').className = 'dot ' + (st.running ? 'ok' : 'bad');
  $('d-title').textContent = t(st.running ? 'Serveur en marche' : 'Serveur arrêté');
  $('d-sub').textContent = st.running ? t(`Port UDP ${st.port}`) + (st.started_at ? ' ' + t(`· depuis ${uptime(st.started_at)}`) : '') + ' ' + t(st.has_password ? '· protégé par mot de passe' : '· ouvert (sans mot de passe)') : '';
  msg($('d-error'), st.running ? '' : (st.error || 'Le serveur ne tourne pas.'), 'bad');
  $('d-fp').textContent = st.fingerprint || '—';
  show($('d-adminkey'), !!st.admin_token);
  if (st.admin_token) $('d-token').textContent = st.admin_token;
  $('d-ver').textContent = S.info ? t(`Riftcom Server ${S.info.version} · protocole ${S.info.protocol}`) : '';
  if (S.update && S.update.step === 'ready') renderUpdate(); // le nombre de personnes connectées a pu changer
}

// ------------------------------------------------------------ API REST
async function loadApi(fill) {
  let st;
  try { st = await invoke('api_status'); } catch (e) { return; }
  S.api = st;
  if (fill || !S.apiFilled) {
    $('a-enabled').checked = st.enabled; $('a-port').value = st.port; $('a-net').checked = st.expose_network; S.apiFilled = true;
  }
  show($('a-live'), st.running);
  if (st.running) {
    $('a-url').textContent = t('API en marche : ') + st.url;
    $('a-fp').textContent = st.cert_fingerprint || '';
  }
  if (!S.apiBusy) { // une erreur de l'API s'affiche tant qu'elle dure ; les messages d'action (« appliquée »…) ne sont pas effacés par le suivi
    if (st.error) { msg($('a-msg'), st.error, 'bad'); S.apiErrShown = true; } else if (S.apiErrShown) { msg($('a-msg'), ''); S.apiErrShown = false; }
  }
  const sig = JSON.stringify(st.keys);
  if ($('a-keys').dataset.sig !== sig) {
    $('a-keys').dataset.sig = sig;
    $('a-keys').innerHTML = '';
    if (!st.keys.length) {
      const e = document.createElement('div'); e.style.cssText = 'color:var(--mute);font-size:12px'; e.dataset.src = 'Aucune clé : crées-en une pour pouvoir utiliser l\'API.'; e.textContent = t(e.dataset.src); $('a-keys').appendChild(e);
    }
    st.keys.forEach(({ name, role, connected, error }) => {
      const row = document.createElement('div'); row.className = 'row'; row.style.marginTop = '4px';
      const n = document.createElement('div'); n.className = 'grow mono'; n.textContent = name;
      const r = document.createElement('span'); r.className = 'mono'; r.style.cssText = 'color:var(--mute);font-size:12px'; r.textContent = role;
      const dot = document.createElement('span'); dot.textContent = connected ? '●' : '○'; dot.style.color = connected ? 'var(--ok, #34d399)' : 'var(--mute)';
      dot.title = connected ? t('Connectée au serveur') : (error ? t(error) : t('Non connectée'));
      const b = document.createElement('button'); b.className = 'small'; b.dataset.src = 'Retirer'; b.textContent = t('Retirer'); b.dataset.key = name;
      b.addEventListener('click', async () => {
        if (!confirm(t(`Retirer la clé « ${name} » ? Les programmes qui l'utilisent cesseront de fonctionner.`))) return;
        try { await invoke('api_key_remove', { name }); } catch (e) { msg($('a-msg'), String(e)); }
        loadApi();
      });
      row.appendChild(dot); row.appendChild(n); row.appendChild(r); row.appendChild(b); $('a-keys').appendChild(row);
      if (error) { const e = document.createElement('div'); e.style.cssText = 'color:var(--warn,#fbbf24);font-size:12px;margin:0 0 4px 22px'; e.textContent = t(error); $('a-keys').appendChild(e); }
    });
  }
}
$('a-apply').addEventListener('click', async () => {
  const port = parseInt($('a-port').value, 10);
  if (!(port >= 1024 && port <= 65535)) return msg($('a-msg'), 'Choisis un port entre 1024 et 65535.');
  S.apiBusy = true; $('a-apply').disabled = true; msg($('a-msg'), 'Démarrage de l\'API…', 'warn');
  try {
    await invoke('api_apply', { enabled: $('a-enabled').checked, port, exposeNetwork: $('a-net').checked });
    msg($('a-msg'), $('a-enabled').checked ? 'API appliquée.' : 'API arrêtée.', 'ok');
  } catch (e) { msg($('a-msg'), String(e)); }
  S.apiBusy = false; $('a-apply').disabled = false;
  await loadApi(true);
});
$('a-keynew').addEventListener('click', async () => {
  const name = $('a-keyname').value.trim();
  if (!name) return msg($('a-msg'), 'Donne un nom à la clé.');
  try {
    const key = await invoke('api_key_new', { name, role: $('a-keyrole').value || 'api' });
    $('a-newkey-v').textContent = key; show($('a-newkey'), true); $('a-keyname').value = ''; msg($('a-msg'), '');
  } catch (e) { msg($('a-msg'), String(e)); }
  loadApi();
});
$('a-newkey-copy').addEventListener('click', (e) => copy($('a-newkey-v').textContent, e.target));
$('a-fp-copy').addEventListener('click', (e) => copy($('a-fp').textContent, e.target));

// ------------------------------------------------------------ boucle principale
function render() {
  const st = S.st; if (!st) return;
  const view = st.setup_done ? 'dash' : 'wizard';
  if (view !== S.view) {
    S.view = view; show($('wizard'), view === 'wizard'); show($('dash'), view === 'dash');
    if (view === 'wizard') { wizardStep(W.step); show($('w-imported'), !!st.imported); }
    if (view === 'dash') { fillForm(); fillLang(); loadRoles(); checkFirewall(); loadApi(true); }
  }
  if (view === 'dash') renderDash();
}
async function refresh() {
  S.st = await invoke('get_status');
  if (!S.langSynced) { // la langue enregistrée par le serveur prime sur celle du navigateur
    S.langSynced = true;
    if (S.st.language && S.st.language !== OVi18n.pref()) OVi18n.set(S.st.language);
    invoke('set_language', { pref: OVi18n.pref(), lang: OVi18n.lang() }).catch(() => {});
  }
  render();
}

// ------------------------------------------------------------ nouvelles versions
const RELEASES_REPO = 'caterkiller2006/riftcom'; // dépôt GitHub (propriétaire/nom) où sont publiées les versions
S.update = null;
S.updPrefs = { check: true, skipped: '' };
const versionParts = (v) => String(v).replace(/^v/i, '').split('-')[0].split('.').map((n) => parseInt(n, 10) || 0);
function isNewerVersion(a, b) {
  const x = versionParts(a), y = versionParts(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] || 0) - (y[i] || 0);
    if (d !== 0) return d > 0;
  }
  return false;
}
async function loadUpdPrefs() {
  try { S.updPrefs = await invoke('update_prefs_get'); } catch (e) { /* valeurs par défaut */ }
  $('d-checkupd').checked = S.updPrefs.check !== false;
}
/** Interroge GitHub pour la dernière version publiée. Automatique : au plus une fois par jour ; manuel : toujours. */
async function checkUpdates(manual) {
  const say = (m) => { if (manual) $('d-checkupd-res').textContent = m ? t(m) : ''; };
  if (!manual) {
    if (S.updPrefs.check === false) return;
    try {
      const last = Number(localStorage.getItem('riftcom.srv.updateCheck') || 0);
      if (Date.now() - last < 23 * 3600 * 1000) return;
    } catch (e) { /* pas de stockage : on vérifie à chaque passage */ }
  }
  say('Vérification…');
  try {
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), 8000);
    const r = await fetch(`https://api.github.com/repos/${RELEASES_REPO}/releases/latest`, { headers: { Accept: 'application/vnd.github+json' }, signal: ctl.signal });
    clearTimeout(timer);
    if (r.status === 404) { say('Aucune version publiée pour le moment.'); return; }
    if (!r.ok) throw new Error(String(r.status));
    try { localStorage.setItem('riftcom.srv.updateCheck', String(Date.now())); } catch (e) { /* tant pis */ } // « fait aujourd'hui » seulement après une vraie réponse
    const rel = await r.json();
    const version = String(rel.tag_name || '').replace(/^v/i, '');
    const current = S.info ? String(S.info.version).replace(/^v/i, '') : '0';
    if (!/^\d+(\.\d+)*$/.test(version)) throw new Error('version');
    const prefix = `https://github.com/${RELEASES_REPO}/`;
    const url = typeof rel.html_url === 'string' && rel.html_url.startsWith(prefix) ? rel.html_url : `${prefix}releases/latest`;
    if (!isNewerVersion(version, current)) { say(t(`Tu as la dernière version (${current}).`)); return; }
    if (!S.update || !S.update.step) S.update = { version, url }; // téléchargement en cours ou prêt : on garde son état
    say(t(`La version ${version} est disponible.`));
    if (manual || S.updPrefs.skipped !== version) {
      renderUpdate();
      $('d-update').classList.remove('hide');
    }
  } catch (e) {
    say('Impossible de vérifier (pas de connexion ?).');
  }
}
/** Personnes connectées au serveur, sans compter les programmes reliés par l'API. */
function peopleConnected() {
  const api = S.api ? S.api.keys.filter((k) => k.connected).length : 0;
  return Math.max(0, S.st.connected - api);
}
/** Bandeau selon l'étape : rien (proposée), « download », « ready » (attend l'accord) ou « install ». */
function renderUpdate() {
  const u = S.update;
  if (!u) return;
  const busy = u.step === 'download' || u.step === 'install';
  const n = peopleConnected();
  const text = u.step === 'download' ? `Téléchargement de Riftcom Server ${u.version} : ${u.percent || 0} %`
    : u.step === 'install' ? `Installation de Riftcom Server ${u.version}…`
    : u.step !== 'ready' ? `Riftcom Server ${u.version} est disponible (tu as la ${S.info ? S.info.version : '?'}).`
    : n === 0 ? `Riftcom Server ${u.version} est prêt. Personne n'est connecté.`
    : n === 1 ? `Riftcom Server ${u.version} est prêt. Une personne est connectée : l'installation la déconnecte, puis son application se reconnecte toute seule.`
    : `Riftcom Server ${u.version} est prêt. ${n} personnes sont connectées : l'installation les déconnecte, puis leur application se reconnecte toute seule.`;
  $('d-update-msg').textContent = t(text);
  $('d-update-go').textContent = t(u.step === 'ready' ? 'Installer et redémarrer' : canAutoUpdate() ? 'Mettre à jour' : 'Télécharger');
  show($('d-update-go'), !busy);
  show($('d-update-skip'), !u.step);
  show($('d-update-later'), !busy);
}
const canAutoUpdate = () => !!(S.info && S.info.auto_update && !(S.update && S.update.failed));
/** Bouton principal : télécharge puis installe ; si des personnes sont connectées, on demande avant de couper. */
async function runUpdate() {
  const u = S.update;
  if (!u || u.step === 'download' || u.step === 'install') return;
  if (!canAutoUpdate()) { invoke('open_url', { url: u.url }).catch(() => {}); return; }
  msg($('d-update-err'), '');
  try {
    if (u.step !== 'ready') {
      u.step = 'download'; u.percent = 0;
      renderUpdate();
      u.version = await invoke('update_download');
      u.step = 'ready';
      await Promise.all([refresh(), loadApi()]); // compte exact, à la seconde près
      renderUpdate();
      show($('d-update'), true);
      if (peopleConnected() > 0) return;
    }
    u.step = 'install';
    renderUpdate();
    await invoke('update_install'); // le serveur s'arrête et l'application se ferme ici
  } catch (e) {
    u.step = ''; u.failed = true; // repli : le bouton ouvre la page de téléchargement
    renderUpdate();
    show($('d-update'), true);
    msg($('d-update-err'), String(e));
  }
}
$('d-checkupd').addEventListener('change', () => {
  S.updPrefs = { ...S.updPrefs, check: $('d-checkupd').checked };
  invoke('update_prefs_set', { check: S.updPrefs.check, skipped: S.updPrefs.skipped || '' }).catch(() => {});
});
$('d-checkupd-now').addEventListener('click', () => checkUpdates(true));
$('d-update-go').addEventListener('click', runUpdate);
$('d-update-later').addEventListener('click', () => { show($('d-update'), false); msg($('d-update-err'), ''); });
$('d-update-skip').addEventListener('click', () => {
  if (S.update) {
    S.updPrefs = { ...S.updPrefs, skipped: S.update.version };
    invoke('update_prefs_set', { check: S.updPrefs.check !== false, skipped: S.update.version }).catch(() => {});
  }
  $('d-update').classList.add('hide');
});

(async function boot() {
  try { S.info = await invoke('app_info'); } catch (e) { /* ignoré */ }
  await refresh();
  await loadUpdPrefs();
  setTimeout(() => checkUpdates(false), 4000); // sans gêner le démarrage
  setInterval(() => checkUpdates(false), 3600 * 1000); // le serveur tourne des semaines : on re-vérifie (au plus une fois par jour)
  setInterval(() => { if (!S.busy) refresh().catch(() => {}); refreshLogs(); if (S.view === 'dash') { loadRoles(); loadApi(); } }, 2000);
  setInterval(() => { if (S.view === 'dash') checkFirewall(); }, 30000);
  $('d-logs-box').addEventListener('toggle', refreshLogs);
  if (window.__TAURI__.event) {
    window.__TAURI__.event.listen('riftcom-update', (e) => { if (S.update && S.update.step === 'download') { S.update.percent = e.payload; renderUpdate(); } });
    window.__TAURI__.event.listen('goto-settings', () => {
      if (S.view === 'dash') { $('settings').scrollIntoView({ behavior: 'smooth' }); $('d-port').focus(); }
    });
  }
})();
