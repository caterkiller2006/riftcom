'use strict';
// Cadrage d'une image avant envoi (avatar, icône, bannière). Commun à l'application PC et au téléphone : construire.sh le copie.
// On tire l'image ; molette, curseur, ou deux doigts changent sa taille ; les flèches du clavier ajustent.
// En dessous de 100 %, l'image entière tient dans le cadre : le vide est rempli par elle-même, agrandie et floutée.
window.RiftcomCrop = (canvas, slider, image, ratio) => {
  const W = image.naturalWidth || image.width, H = image.naturalHeight || image.height;
  const fill = Math.min(W, H * ratio); // largeur montrée quand l'image remplit juste le cadre
  const whole = fill / Math.max(W, H * ratio) * 100;
  let x = W / 2, y = H / 2;
  slider.step = 'any';
  slider.min = whole;
  slider.max = 500;
  slider.value = 100;

  // Un logo détouré garde sa transparence : pas de fond flouté derrière lui.
  const small = document.createElement('canvas');
  small.width = small.height = 32;
  const probe = small.getContext('2d');
  probe.drawImage(image, 0, 0, 32, 32);
  const opaque = probe.getImageData(0, 0, 32, 32).data.every((v, i) => i % 4 !== 3 || v > 250);

  /** Partie montrée : [x, y, largeur, hauteur] en pixels de l'image. Dépasse de l'image quand on la voit en entier. */
  function rect() {
    const w = fill * 100 / Number(slider.value), h = w / ratio;
    x = w >= W ? W / 2 : Math.min(W - w / 2, Math.max(w / 2, x));
    y = h >= H ? H / 2 : Math.min(H - h / 2, Math.max(h / 2, y));
    return [x - w / 2, y - h / 2, w, h];
  }
  function paint(c) {
    const g = c.getContext('2d'), w = c.width, h = c.height, r = rect();
    g.imageSmoothingQuality = 'high';
    g.clearRect(0, 0, w, h);
    if (opaque && (r[2] > W + 0.5 || r[3] > H + 0.5)) {
      const m = w / 10; // déborde du cadre : le flou n'éclaircit pas les bords
      const middle = [(W - fill) / 2, (H - fill / ratio) / 2, fill, fill / ratio], frame = [-m, -m, w + 2 * m, h + 2 * m];
      if ('filter' in g) {
        g.filter = `blur(${w / 40}px) brightness(.6)`;
        g.drawImage(image, ...middle, ...frame);
        g.filter = 'none';
      } else { // WebKit (Linux) n'a pas de filtre : une miniature agrandie donne le même flou
        const tiny = document.createElement('canvas');
        tiny.width = 16;
        tiny.height = Math.max(4, Math.round(16 / ratio));
        const t = tiny.getContext('2d');
        t.imageSmoothingQuality = 'high';
        t.drawImage(image, ...middle, 0, 0, tiny.width, tiny.height);
        g.drawImage(tiny, ...frame);
        g.fillStyle = 'rgba(0, 0, 0, .4)';
        g.fillRect(0, 0, w, h);
      }
    }
    // Seulement ce qui existe dans l'image : WebKit (Linux) ne dessine rien si la partie demandée en dépasse.
    const k = w / r[2], left = Math.max(0, r[0]), top = Math.max(0, r[1]);
    const sw = Math.min(W, r[0] + r[2]) - left, sh = Math.min(H, r[1] + r[3]) - top;
    g.drawImage(image, left, top, sw, sh, (left - r[0]) * k, (top - r[1]) * k, sw * k, sh * k);
  }
  const draw = () => paint(canvas);
  /** Déplace l'image de tant de pixels d'écran. */
  function move(dx, dy) {
    const k = rect()[2] / canvas.clientWidth;
    x -= dx * k;
    y -= dy * k;
    draw();
  }
  function zoom(by) { slider.value = Number(slider.value) * by; draw(); }

  const fingers = new Map();
  const spread = () => { const [a, b] = [...fingers.values()]; return b ? Math.hypot(a[0] - b[0], a[1] - b[1]) : 0; };
  // Affectés, pas ajoutés : un nouveau cadrage remplace le précédent.
  canvas.onpointerdown = (e) => { if (e.button) return; canvas.setPointerCapture(e.pointerId); fingers.set(e.pointerId, [e.clientX, e.clientY]); };
  canvas.onpointermove = (e) => {
    const from = fingers.get(e.pointerId);
    if (!from) return;
    const before = spread();
    fingers.set(e.pointerId, [e.clientX, e.clientY]);
    move((e.clientX - from[0]) / fingers.size, (e.clientY - from[1]) / fingers.size);
    if (before > 10) zoom(spread() / before);
  };
  canvas.onpointerup = canvas.onpointercancel = (e) => fingers.delete(e.pointerId);
  canvas.onwheel = (e) => { e.preventDefault(); zoom(e.deltaY < 0 ? 1.1 : 1 / 1.1); };
  canvas.onkeydown = (e) => {
    const d = { ArrowLeft: [10, 0], ArrowRight: [-10, 0], ArrowUp: [0, 10], ArrowDown: [0, -10] }[e.key];
    if (d) { e.preventDefault(); move(...d); }
  };
  slider.oninput = draw;
  draw();

  return {
    width: () => rect()[2],
    showWhole() { slider.value = whole; draw(); },
    /** Dessine le cadrage dans la plus grande des largeurs proposées qui passe sous `max` octets. Renvoie du base64. */
    async save(widths, max) {
      // Le JPEG remplirait de noir un logo détouré : sans WebP (Linux), il part en PNG.
      const types = opaque ? ['image/webp', 'image/jpeg'] : ['image/webp', 'image/png'];
      for (const w of widths) {
        const c = document.createElement('canvas');
        c.width = w;
        c.height = Math.round(w / ratio);
        paint(c);
        for (const type of types) {
          for (const q of [0.92, 0.85, 0.75, 0.65, 0.55, 0.45, 0.35]) {
            const blob = await new Promise((r) => c.toBlob(r, type, q));
            if (!blob || blob.type !== type) break; // format non géré ici : on passe au suivant
            if (blob.size > max && type === 'image/png') break; // le PNG n'a pas de qualité réglable
            if (blob.size <= max) {
              return new Promise((res, rej) => { const f = new FileReader(); f.onload = () => res(String(f.result).split(',')[1]); f.onerror = rej; f.readAsDataURL(blob); });
            }
          }
        }
      }
      throw new Error(`Impossible de réduire cette image sous ${max / 1024} Ko.`);
    },
  };
};
