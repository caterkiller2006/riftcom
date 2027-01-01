'use strict';
// Onglet « Sons » : le soundboard du téléphone. Chargé avant app.js, dont il utilise les outils (call, sheet, icon…).
// Une case : { id, name, color, file, sound, seconds, volume, cut, to, to_name, server } ; `to` est vide pour « mon salon ».
const PAD_COLORS = ['#1d4ed8', '#047857', '#be123c', '#c2410c', '#7e22ce', '#0f766e', '#a21caf', '#4d7c0f'];
const MAX_PADS = 64;
let board = { cols: 2, pads: [] };
let soloSound = false, editing = false;
let pad = null; // case ouverte dans la fiche : enregistrée à sa fermeture

const clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
const playing = () => state?.board?.playing || null;
const hasBoard = () => !!state?.board?.can;
// Une destination choisie sur un autre serveur ne désigne personne ici.
const unset = p => !!p.to && p.server !== state?.board?.server;
const micCutBySound = () => !isCut() && !!state.board?.cut;
const readBoard = () => { board = get('sons'); };
function saveBoard() {
  const error = call('garderSons', JSON.stringify(board));
  if (error) toast(error);
}

function drawSons() {
  const now = playing(), dim = isCut() && !soloSound && !editing;
  const key = JSON.stringify([board, soloSound, editing, dim, now?.id, state.board.server]);
  if (key !== drawn) {
    drawn = key;
    const two = (a, b) => `<div class="seg">${[a, b].map(([action, v, label, on]) => `<button data-a="${action}" data-v="${v}" class="${on ? 'on' : ''}" aria-pressed="${on}">${label}</button>`).join('')}</div>`;
    $('main').innerHTML = !board.pads.length
      ? `<div class="vide"><b>Pas encore de son</b>Choisis une musique ou un bruitage sur ce téléphone.</div><div class="pad"><button class="big" data-a="addSound">${icon('plus')}Ajouter un son</button></div>`
      : (editing ? two(['cols', 2, '2 colonnes', board.cols === 2], ['cols', 3, '3 colonnes', board.cols === 3])
        : two(['solo', '', 'Envoyer', !soloSound], ['solo', '1', 'Pour moi seul', soloSound]))
      + `<div class="grille c${board.cols}">${board.pads.map(p => {
        const on = now?.id === p.id;
        const to = unset(p) ? '<span class="dd">à choisir</span>' : p.to ? `${icon('whis', 16)}<span class="dd" translate="no">${esc(p.to_name)}</span>` : '';
        return `<button class="case ${on ? 'joue' : ''} ${dim ? 'non' : ''}" data-a="pad" data-id="${p.id}" style="background:${esc(p.color)}"><span class="av2"></span><b translate="no">${esc(p.name)}</b><span class="bas">${to}<span class="fin ${on ? 'reste' : ''}">${clock(p.seconds)}</span>${editing ? icon('pen', 16) : on ? icon('stop', 18) : ''}</span></button>`;
      }).join('')}${editing ? `<button class="case plus" data-a="addSound">${icon('plus', 26)}<span>Ajouter</span></button>` : ''}</div>`;
  }
  const bar = now && document.querySelector('.joue .av2');
  if (bar) bar.style.width = (1 - now.left / now.seconds) * 100 + '%';
}

// Bande au-dessus du micro, dans tous les onglets : ce qui joue, pour qui, et de quoi l'arrêter.
function drawPlaying() {
  const now = playing(), p = now && board.pads.find(p => p.id === now.id);
  $('snd').hidden = !p;
  if (!p) return;
  const whispered = !now.solo && p.to;
  text($('snd').querySelector('b'), p.name);
  text($('snd').querySelector('.pour'), now.solo ? 'pour toi seul' : whispered ? `chuchoté à ${p.to_name}` : 'envoyé à ton salon');
  $('snd').querySelector('.txt').classList.toggle('v', !!whispered);
  for (const e of document.querySelectorAll('.reste')) e.textContent = clock(Math.ceil(now.left));
}

function play(id) {
  if (playing()?.id === id) { call('arreterSon'); return refresh(); }
  const refused = call('jouerSon', id, soloSound);
  if (!refused) return refresh();
  const p = board.pads.find(p => p.id === id);
  if (p && refused.startsWith('Choisis d')) openPad(p);
  toast(refused);
}

function openPad(p) { pad = p; padSheet(); }

function padSheet() {
  const p = pad, chosen = p.to && !unset(p);
  const chip = (action, on, cls, label) => `<button data-a="${action}" class="${on ? 'on ' + cls : ''}" aria-pressed="${!!on}">${label}</button>`;
  const top = $('pname') ? $('sheet').scrollTop : 0;
  sheet(`<div class="field"><label for="pname">Nom</label><input id="pname" maxlength="30" autocomplete="off" value="${esc(p.name)}"></div>
<button class="big alt fic" data-a="pickSound" aria-label="Changer de fichier">${icon('note')}<span translate="no">${esc(p.file || p.name)} · ${clock(p.seconds)}</span></button>
<div class="lab"><span>Qui l'entend</span></div><div class="puces">${chip('padRoom', !p.to, '', 'Mon salon')}${chosen ? chip('padTo', true, 'v', `${icon('whis', 16)}<span translate="no">${esc(p.to_name)}</span>`) : ''}${chip('padTo', false, '', chosen ? 'Changer…' : 'Chuchoter à…')}</div>
<div><div class="lab"><label for="pvol">Volume</label><span id="pvol-t">${p.volume} %</span></div><input id="pvol" type="range" min="0" max="100" step="5" value="${p.volume}"></div>
<div class="coul" role="group" aria-label="Couleur">${PAD_COLORS.map(c => `<button data-a="padColor" data-v="${c}" aria-label="Couleur" aria-pressed="${p.color === c}" style="background:${c}">${p.color === c ? icon('check', 20) : ''}</button>`).join('')}</div>
<label class="chk"><input id="pcut" type="checkbox" ${p.cut ? 'checked' : ''}>Couper mon micro pendant ce son</label>
<div class="two"><button class="big alt" data-a="padMove" data-v="-1">${icon('left', 20)}Avant</button><button class="big alt" data-a="padMove" data-v="1">Après${icon('right', 20)}</button></div>
<div class="two"><button class="big no" data-a="padDrop">Supprimer</button><button class="big" data-a="shut">Terminé</button></div>`);
  $('sheet').scrollTop = top;
}

// Une seule personne, un seul salon ou un seul rôle par son.
function destinationSheet() {
  const sign = i => `<span class="av" style="background:var(--strong);color:var(--t2)">${icon(i, 18)}</span>`;
  const row = (key, name, shown, lead) => `<button class="pk" data-a="padDest" data-key="${esc(key)}" data-name="${esc(shown)}">${lead}<span class="g" translate="no">${esc(name)}</span></button>`;
  const part = (title, rows) => rows.length ? `<small>${title}</small>${rows.join('')}` : '';
  sheet(`<h3>Chuchoter à…</h3><div class="pks" id="dests">${part('Salons', state.channels.map(c => row('c:' + c.id, c.name, `« ${c.name} »`, sign('spk'))))}${part('Rôles', state.whisper.roles.map(r => row(r.key, r.name, '@' + r.name, sign('person'))))}${part('Personnes', everyone().filter(u => u.id !== state.me).map(u => row('p:' + u.key, u.nick, u.nick, avatar(u.nick, u.avatar))))}</div><button class="big alt" data-a="padBack">Retour</button>`);
}

// Fermer la fiche, de quelque façon que ce soit, enregistre la case.
function padClosed() {
  if (!pad) return;
  pad.name = pad.name.trim() || 'Son';
  pad = null;
  saveBoard();
}

// Rappelées par Android : fichier choisi, puis décodé (ou refusé).
window.sonEnLecture = () => { toast('Lecture du fichier…'); clearTimeout(toast.timer); };
window.sonChoisi = r => {
  $('toast').hidden = true;
  if (r.error) return toast(r.error);
  const file = r.file || '';
  if (!pad) {
    readBoard(); // Android a pu refaire la page pendant le choix
    const name = [...file.replace(/\.[a-z0-9]{1,5}$/i, '').replace(/[_-]+/g, ' ').trim()].slice(0, 30).join('') || 'Son';
    board.pads.push({ id: Math.max(0, ...board.pads.map(p => p.id)) + 1, name, color: PAD_COLORS[board.pads.length % PAD_COLORS.length], volume: 80, cut: true, to: '', to_name: '', server: '' });
    pad = board.pads.at(-1);
  }
  Object.assign(pad, { file, sound: r.sound, seconds: r.seconds });
  saveBoard();
  if (view === 'son') drawSons();
  padSheet();
};

const soundActions = {
  editSounds: () => { editing = !editing; if (editing) call('arreterSon'); refresh(); },
  solo: d => { soloSound = !!d.v; refresh(); },
  cols: d => { board.cols = +d.v; saveBoard(); refresh(); },
  pad: d => editing ? openPad(board.pads.find(p => p.id === +d.id)) : play(+d.id),
  stopSound: () => { call('arreterSon'); refresh(); },
  addSound: () => board.pads.length >= MAX_PADS ? toast(`${MAX_PADS} sons au plus.`) : call('choisirSon'),
  pickSound: () => call('choisirSon'),
  padRoom: () => { Object.assign(pad, { to: '', to_name: '', server: '' }); padSheet(); },
  padTo: () => state.whisper?.can ? destinationSheet() : toast('Ton rôle sur ce serveur ne permet pas de chuchoter.'),
  padDest: d => { Object.assign(pad, { to: d.key, to_name: d.name, server: state.board.server }); padSheet(); },
  padBack: padSheet,
  padColor: d => { pad.color = d.v; padSheet(); },
  padMove: d => {
    const i = board.pads.indexOf(pad), j = i + +d.v;
    if (j < 0 || j >= board.pads.length) return;
    [board.pads[i], board.pads[j]] = [board.pads[j], board.pads[i]];
    if (view === 'son') drawSons();
    toast(`Place ${j + 1} sur ${board.pads.length}`);
  },
  padDrop: () => sheet(`<h3>Supprimer ce son ?</h3><p><b translate="no">${esc(pad.name)}</b></p><p>Le fichier d'origine reste sur ton téléphone.</p><button class="big no" data-a="padDrop2">Supprimer</button><button class="big alt" data-a="padBack">Garder</button>`),
  padDrop2: () => { board.pads = board.pads.filter(p => p !== pad); pad = null; saveBoard(); shut(); if (!board.pads.length) editing = false; refresh(); },
};
document.addEventListener('input', e => {
  if (!pad) return;
  if (e.target.id === 'pname') pad.name = e.target.value;
  if (e.target.id === 'pvol') { pad.volume = +e.target.value; $('pvol-t').textContent = pad.volume + ' %'; }
  if (e.target.id === 'pcut') pad.cut = e.target.checked;
});
