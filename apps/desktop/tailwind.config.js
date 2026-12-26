/**
 * Configuration Tailwind de l'interface de Riftcom.
 *
 * Toutes les couleurs passent par des variables CSS (voir `ui/app.css` pour les valeurs par défaut
 * et `ui/themes/*` pour les thèmes) : changer de thème ne demande aucune recompilation.
 * Une variable contient trois nombres « R G B » (par exemple `15 17 23`), ce qui permet à Tailwind
 * d'y ajouter de la transparence (`bg-bg-base/60`).
 */
const v = (name) => `rgb(var(--${name}) / <alpha-value>)`;

module.exports = {
  darkMode: 'class',
  content: ['./ui/**/*.html', './ui/**/*.js'],
  theme: {
    extend: {
      fontFamily: {
        sans: ['var(--font-sans)', 'Inter', 'sans-serif'],
        mono: ['var(--font-mono)', 'JetBrains Mono', 'monospace'],
      },
      colors: {
        bg: { base: v('bg-base'), surface: v('bg-surface'), elevated: v('bg-elevated'), hover: v('bg-hover') },
        border: { subtle: v('border-subtle'), strong: v('border-strong') },
        accent: { blue: v('accent'), cyan: v('accent-text'), glow: 'rgb(var(--accent-soft) / 0.2)' },
        // Texte courant et texte posé sur la couleur d'accent.
        ink: v('text-1'),
        'on-accent': v('on-accent'),
        // Les gris du texte (clair sur sombre, ou l'inverse dans un thème clair).
        slate: { 100: v('text-1'), 200: v('text-2'), 300: v('text-2b'), 400: v('text-3'), 500: v('text-4'), 600: v('text-5'), 700: v('level-off') },
        // Famille « accent » : fonds teintés, bordures, anneaux et textes colorés.
        sky: { 200: v('accent-text-hi'), 300: v('accent-text-hi'), 400: v('accent-text'), 500: v('accent-soft') },
        // Couleurs d'état : mêmes teintes dans tous les thèmes, seule la nuance du texte s'adapte au fond.
        emerald: { 300: v('ok-hi'), 400: v('ok') },
        rose: { 300: v('err-hi'), 400: v('err') },
        amber: { 200: v('warn-hi'), 300: v('warn-hi'), 400: v('warn') },
        violet: { 300: v('violet-hi'), 400: v('violet') },
      },
    },
  },
  plugins: [],
};
