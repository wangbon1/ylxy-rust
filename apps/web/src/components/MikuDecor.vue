<script setup lang="ts">
import { computed, useId } from 'vue'

export type MikuDecorVariant =
  | 'diagonal-prism'
  | 'equalizer'
  | 'mini-eq'
  | 'staff-arc'
  | 'diamond-sparkle'
  | 'ribbon-bow'
  | 'stage-corner'

export type MikuDecorTone = 'auto' | 'light' | 'dark' | 'teal' | 'pink' | 'white'

const props = withDefaults(
  defineProps<{
    variant: MikuDecorVariant
    tone?: MikuDecorTone
    className?: string
  }>(),
  {
    tone: 'auto',
    className: '',
  },
)

const rawId = useId()
const uid = computed(() => `md-${rawId.replace(/[^a-zA-Z0-9_-]/g, '')}`)

const palette = computed(() => {
  switch (props.tone) {
    case 'white':
      return {
        primary: '#FFFFFF',
        secondary: '#BFFBF5',
        accent: '#FFD1E8',
        line: '#FFFFFF',
        inkOpacity: 0.72,
      }
    case 'dark':
      return {
        primary: '#7AF2E8',
        secondary: '#39C5BB',
        accent: '#FF66B2',
        line: '#9EECE6',
        inkOpacity: 0.68,
      }
    case 'light':
      return {
        primary: '#0E7C7B',
        secondary: '#39C5BB',
        accent: '#E12885',
        line: '#0E7C7B',
        inkOpacity: 0.56,
      }
    case 'teal':
      return {
        primary: '#39C5BB',
        secondary: '#7AF2E8',
        accent: '#0E7C7B',
        line: '#39C5BB',
        inkOpacity: 0.64,
      }
    case 'pink':
      return {
        primary: '#E12885',
        secondary: '#FF85C0',
        accent: '#7AF2E8',
        line: '#E12885',
        inkOpacity: 0.62,
      }
    default:
      return {
        primary: 'currentColor',
        secondary: '#39C5BB',
        accent: '#E12885',
        line: 'currentColor',
        inkOpacity: 0.58,
      }
  }
})
</script>

<template>
  <!-- Diagonal Prism Light Ribbons (18–24° acrylic specular overlay) -->
  <svg
    v-if="variant === 'diagonal-prism'"
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 320 140"
    fill="none"
    preserveAspectRatio="xMidYMid slice"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="`${uid}-p1`" x1="0%" y1="100%" x2="100%" y2="0%">
        <stop offset="0%" :stop-color="palette.secondary" stop-opacity="0" />
        <stop offset="35%" :stop-color="palette.secondary" stop-opacity="0.22" />
        <stop offset="56%" stop-color="#FFFFFF" stop-opacity="0.48" />
        <stop offset="76%" :stop-color="palette.accent" stop-opacity="0.16" />
        <stop offset="100%" :stop-color="palette.accent" stop-opacity="0" />
      </linearGradient>
      <linearGradient :id="`${uid}-p2`" x1="0%" y1="100%" x2="100%" y2="0%">
        <stop offset="0%" :stop-color="palette.primary" stop-opacity="0" />
        <stop offset="50%" stop-color="#FFFFFF" stop-opacity="0.34" />
        <stop offset="100%" :stop-color="palette.secondary" stop-opacity="0" />
      </linearGradient>
    </defs>
    <!-- Wide prismatic ribbon -->
    <polygon points="36,140 128,140 246,0 154,0" :fill="`url(#${uid}-p1)`" />
    <!-- Crisp secondary sliver -->
    <polygon points="148,140 172,140 290,0 266,0" :fill="`url(#${uid}-p2)`" />
    <!-- Razor highlight lines -->
    <line x1="128" y1="140" x2="246" y2="0" stroke="#FFFFFF" stroke-opacity="0.38" stroke-width="0.9" />
    <line x1="154" y1="0" x2="36" y2="140" :stroke="palette.secondary" stroke-opacity="0.26" stroke-width="0.7" />
    <!-- Tiny crystal glint -->
    <path d="M214 28 L216.2 33.8 L222 36 L216.2 38.2 L214 44 L211.8 38.2 L206 36 L211.8 33.8 Z" fill="#FFFFFF" fill-opacity="0.65" />
    <path d="M98 106 L102 110 L98 114 L94 110 Z" :fill="palette.accent" fill-opacity="0.45" />
  </svg>

  <!-- Vocaloid Equalizer & Harmonic Wave -->
  <svg
    v-else-if="variant === 'equalizer'"
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 220 72"
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="`${uid}-eq`" x1="0%" y1="100%" x2="0%" y2="0%">
        <stop offset="0%" :stop-color="palette.secondary" stop-opacity="0.14" />
        <stop offset="65%" :stop-color="palette.primary" stop-opacity="0.62" />
        <stop offset="100%" :stop-color="palette.accent" stop-opacity="0.72" />
      </linearGradient>
      <linearGradient :id="`${uid}-wave`" x1="0%" y1="0%" x2="100%" y2="0%">
        <stop offset="0%" :stop-color="palette.secondary" stop-opacity="0" />
        <stop offset="25%" :stop-color="palette.primary" stop-opacity="0.52" />
        <stop offset="72%" :stop-color="palette.secondary" stop-opacity="0.56" />
        <stop offset="100%" :stop-color="palette.accent" stop-opacity="0" />
      </linearGradient>
    </defs>
    <!-- Harmonic baseline & guide wave -->
    <line x1="8" y1="60" x2="212" y2="60" :stroke="palette.line" stroke-opacity="0.18" stroke-width="0.8" />
    <path
      d="M8 46 C30 16, 52 60, 78 32 C104 4, 128 56, 156 24 C174 4, 194 34, 212 18"
      :stroke="`url(#${uid}-wave)`"
      stroke-width="1.4"
      stroke-linecap="round"
    />
    <!-- Equalizer bars with floating peak caps -->
    <g :fill="`url(#${uid}-eq)`">
      <rect x="20" y="42" width="4" height="18" rx="2" />
      <rect x="30" y="28" width="4" height="32" rx="2" />
      <rect x="40" y="36" width="4" height="24" rx="2" />
      <rect x="50" y="20" width="4" height="40" rx="2" />
      <rect x="60" y="30" width="4" height="30" rx="2" />
      <rect x="70" y="44" width="4" height="16" rx="2" />
      <rect x="80" y="26" width="4" height="34" rx="2" />
      <rect x="90" y="14" width="4" height="46" rx="2" />
      <rect x="100" y="24" width="4" height="36" rx="2" />
      <rect x="110" y="34" width="4" height="26" rx="2" />
      <rect x="120" y="18" width="4" height="42" rx="2" />
      <rect x="130" y="28" width="4" height="32" rx="2" />
      <rect x="140" y="40" width="4" height="20" rx="2" />
      <rect x="150" y="22" width="4" height="38" rx="2" />
      <rect x="160" y="32" width="4" height="28" rx="2" />
      <rect x="170" y="46" width="4" height="14" rx="2" />
      <rect x="180" y="34" width="4" height="26" rx="2" />
    </g>
    <!-- Floating peak diamonds -->
    <g :fill="palette.accent" fill-opacity="0.72">
      <rect x="50" y="14" width="4" height="2.4" rx="1.2" />
      <rect x="90" y="8" width="4" height="2.4" rx="1.2" />
      <rect x="120" y="12" width="4" height="2.4" rx="1.2" />
      <rect x="150" y="16" width="4" height="2.4" rx="1.2" />
    </g>
    <!-- Right sparkle & diamond accent -->
    <path d="M196 14 L198 19 L203 21 L198 23 L196 28 L194 23 L189 21 L194 19 Z" :fill="palette.accent" fill-opacity="0.76" />
    <path d="M204 38 L207 41 L204 44 L201 41 Z" :fill="palette.secondary" fill-opacity="0.68" />
  </svg>

  <!-- Mini 4-bar Equalizer (for badges, capsules, active tabs) -->
  <svg
    v-else-if="variant === 'mini-eq'"
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 18 14"
    fill="none"
    aria-hidden="true"
  >
    <rect x="1" y="7" width="2.4" height="6" rx="1.2" :fill="palette.primary" fill-opacity="0.82" />
    <rect x="5.4" y="2.5" width="2.4" height="10.5" rx="1.2" :fill="palette.secondary" />
    <rect x="9.8" y="4.5" width="2.4" height="8.5" rx="1.2" :fill="palette.primary" fill-opacity="0.92" />
    <rect x="14.2" y="1.5" width="2.4" height="11.5" rx="1.2" :fill="palette.accent" />
  </svg>

  <!-- Translucent Curving Five-line Musical Staff Arc -->
  <svg
    v-else-if="variant === 'staff-arc'"
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 280 96"
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="`${uid}-staff`" x1="0%" y1="0%" x2="100%" y2="0%">
        <stop offset="0%" :stop-color="palette.line" stop-opacity="0" />
        <stop offset="22%" :stop-color="palette.line" stop-opacity="0.28" />
        <stop offset="76%" :stop-color="palette.secondary" stop-opacity="0.34" />
        <stop offset="100%" :stop-color="palette.accent" stop-opacity="0" />
      </linearGradient>
    </defs>
    <!-- 5 flowing staff lines -->
    <g :stroke="`url(#${uid}-staff)`" stroke-width="0.9" stroke-linecap="round">
      <path d="M4 58 C68 18, 148 80, 276 20" />
      <path d="M4 65 C68 25, 148 87, 276 27" />
      <path d="M4 72 C68 32, 148 94, 276 34" />
      <path d="M4 79 C68 39, 148 101, 276 41" />
      <path d="M4 86 C68 46, 148 108, 276 48" />
    </g>
    <!-- Beamed eighth notes -->
    <g :stroke="palette.primary" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" :stroke-opacity="palette.inkOpacity">
      <path d="M98 48 V26 L116 21 V43" />
      <path d="M98 31 L116 26" stroke-opacity="0.5" />
    </g>
    <ellipse cx="94.5" cy="49.5" rx="4.2" ry="3.1" transform="rotate(-18 94.5 49.5)" :fill="palette.primary" :fill-opacity="palette.inkOpacity" />
    <ellipse cx="112.5" cy="44.5" rx="4.2" ry="3.1" transform="rotate(-18 112.5 44.5)" :fill="palette.primary" :fill-opacity="palette.inkOpacity" />
    <!-- Single floating note -->
    <path d="M196 58 V36 L206 40" :stroke="palette.accent" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" stroke-opacity="0.68" />
    <ellipse cx="192.5" cy="59.5" rx="4" ry="2.9" transform="rotate(-18 192.5 59.5)" :fill="palette.accent" fill-opacity="0.68" />
    <!-- Micro crystal note glints -->
    <path d="M62 34 L63.8 38.2 L68 40 L63.8 41.8 L62 46 L60.2 41.8 L56 40 L60.2 38.2 Z" :fill="palette.secondary" fill-opacity="0.66" />
    <path d="M236 22 L239 25 L236 28 L233 25 Z" :fill="palette.primary" fill-opacity="0.55" />
    <circle cx="154" cy="64" r="1.8" :fill="palette.accent" fill-opacity="0.52" />
  </svg>

  <!-- Faceted Diamond Crystal & 4-point Sparkles -->
  <svg
    v-else-if="variant === 'diamond-sparkle'"
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 64 64"
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="`${uid}-dia`" x1="0%" y1="0%" x2="100%" y2="100%">
        <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.9" />
        <stop offset="45%" :stop-color="palette.secondary" stop-opacity="0.68" />
        <stop offset="100%" :stop-color="palette.accent" stop-opacity="0.72" />
      </linearGradient>
    </defs>
    <!-- Primary 4-point sparkle -->
    <path
      d="M28 8 L32.2 23.8 L48 28 L32.2 32.2 L28 48 L23.8 32.2 L8 28 L23.8 23.8 Z"
      :fill="`url(#${uid}-dia)`"
      :stroke="palette.primary"
      stroke-opacity="0.3"
      stroke-width="0.8"
    />
    <!-- Faceted hairline inside star -->
    <path d="M28 14 V42 M14 28 H42" stroke="#FFFFFF" stroke-opacity="0.55" stroke-width="0.7" />
    <!-- Secondary magenta star -->
    <path
      d="M49 41 L51 47 L57 49 L51 51 L49 57 L47 51 L41 49 L47 47 Z"
      :fill="palette.accent"
      fill-opacity="0.78"
    />
    <!-- Small cyan rhombic crystal -->
    <path d="M47 13 L51 17 L47 21 L43 17 Z" :fill="palette.secondary" fill-opacity="0.72" />
    <circle cx="16" cy="48" r="2" :fill="palette.primary" fill-opacity="0.48" />
  </svg>

  <!-- Stylized Twin-tail Hair-Ribbon / Geometric Crystal Bow -->
  <svg
    v-else-if="variant === 'ribbon-bow'"
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 84 44"
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="`${uid}-bow`" x1="0%" y1="0%" x2="100%" y2="100%">
        <stop offset="0%" :stop-color="palette.secondary" stop-opacity="0.82" />
        <stop offset="100%" :stop-color="palette.primary" stop-opacity="0.48" />
      </linearGradient>
    </defs>
    <!-- Hairclip inspired open twin-frame wings (Sekai / Miku geometric motif) -->
    <path
      d="M36 22 L12 8 L6 22 L18 32 Z"
      :fill="`url(#${uid}-bow)`"
      :stroke="palette.primary"
      stroke-width="1.2"
      stroke-linejoin="round"
      fill-opacity="0.34"
    />
    <path
      d="M48 22 L72 8 L78 22 L66 32 Z"
      :fill="`url(#${uid}-bow)`"
      :stroke="palette.primary"
      stroke-width="1.2"
      stroke-linejoin="round"
      fill-opacity="0.34"
    />
    <!-- Inner angled hairline accents -->
    <path d="M13 13 L30 22 M71 13 L54 22" stroke="#FFFFFF" stroke-opacity="0.52" stroke-width="0.9" stroke-linecap="round" />
    <!-- Trailing ribbon tails -->
    <path d="M38 26 L26 40 L33 38 L41 28" :fill="palette.accent" fill-opacity="0.55" />
    <path d="M46 26 L58 40 L51 38 L43 28" :fill="palette.accent" fill-opacity="0.42" />
    <!-- Faceted diamond core -->
    <path d="M42 13 L50 22 L42 31 L34 22 Z" :fill="palette.accent" fill-opacity="0.82" stroke="#FFFFFF" stroke-opacity="0.7" stroke-width="1" />
    <path d="M42 16 L46.5 22 L42 28 L37.5 22 Z" fill="#FFFFFF" fill-opacity="0.28" />
  </svg>

  <!-- Composite Stage Corner Vignette (Blue Archive / Sekai HUD + Prism + Eq) -->
  <svg
    v-else
    :class="['pointer-events-none select-none', className]"
    viewBox="0 0 220 120"
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="`${uid}-sc`" x1="100%" y1="100%" x2="0%" y2="0%">
        <stop offset="0%" :stop-color="palette.secondary" stop-opacity="0.36" />
        <stop offset="55%" :stop-color="palette.primary" stop-opacity="0.12" />
        <stop offset="100%" :stop-color="palette.primary" stop-opacity="0" />
      </linearGradient>
    </defs>
    <!-- Soft angled prism rays from corner -->
    <polygon points="108,120 220,120 220,18 164,18" :fill="`url(#${uid}-sc)`" />
    <line x1="104" y1="120" x2="210" y2="14" :stroke="palette.secondary" stroke-opacity="0.32" stroke-width="1" stroke-dasharray="3 4" />
    <line x1="126" y1="120" x2="220" y2="26" stroke="#FFFFFF" stroke-opacity="0.38" stroke-width="0.9" />
    <!-- Chamfered HUD corner frame -->
    <path d="M168 110 H200 L210 100 V68" :stroke="palette.primary" stroke-opacity="0.36" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" />
    <path d="M180 102 H196 L202 96 V80" :stroke="palette.accent" stroke-opacity="0.48" stroke-width="1" stroke-linecap="round" stroke-linejoin="round" />
    <!-- Subtle right-corner equalizer bars -->
    <g :fill="palette.primary" fill-opacity="0.28">
      <rect x="148" y="96" width="3.2" height="14" rx="1.6" />
      <rect x="155" y="88" width="3.2" height="22" rx="1.6" />
      <rect x="162" y="92" width="3.2" height="18" rx="1.6" />
      <rect x="169" y="82" width="3.2" height="28" rx="1.6" />
      <rect x="176" y="90" width="3.2" height="20" rx="1.6" />
    </g>
    <!-- Sparkle accents -->
    <path d="M190 42 L192.2 47.8 L198 50 L192.2 52.2 L190 58 L187.8 52.2 L182 50 L187.8 47.8 Z" :fill="palette.secondary" fill-opacity="0.72" />
    <path d="M138 78 L141 81 L138 84 L135 81 Z" :fill="palette.accent" fill-opacity="0.62" />
  </svg>
</template>
