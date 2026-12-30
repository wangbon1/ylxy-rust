<script setup lang="ts">
defineProps<{
  name: string
  className?: string
}>()
</script>

<template>
  <!-- Timetable -->
  <svg
    v-if="name === 'timetable'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <rect x="3" y="4.5" width="18" height="16" rx="4" fill="currentColor" fill-opacity="0.12" />
    <path d="M3.4 9.6h17.2" stroke-opacity="0.75" />
    <path d="M8 2.7v3.6M16 2.7v3.6" />
    <rect x="6.8" y="12.6" width="4" height="3.6" rx="1.1" fill="currentColor" stroke="none" />
    <path d="M13.2 13.4h4M13.2 16h2.6" stroke-width="1.6" stroke-opacity="0.82" />
    <circle cx="17.8" cy="7.1" r="0.9" fill="#E12885" stroke="none" />
  </svg>

  <!-- Academic / Grades -->
  <svg
    v-else-if="name === 'academic'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path d="M2.5 9.4 12 4.3l9.5 5.1-9.5 5.1-9.5-5.1Z" fill="currentColor" fill-opacity="0.16" />
    <path d="M6.4 12v4.6c0 1.45 2.5 2.9 5.6 2.9s5.6-1.45 5.6-2.9V12" />
    <path d="M12 7.1 17.5 9.9" stroke-width="1.2" stroke-opacity="0.45" />
    <path d="M20.5 10.1v5.2" />
    <path d="M20.5 14.9 22 16.4 20.5 17.9 19 16.4Z" fill="#E12885" stroke="none" />
  </svg>

  <!-- Portal / Notifications -->
  <svg
    v-else-if="name === 'portal'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path
      d="M18 9.2A6 6 0 1 0 6 9.2c0 4.9-2 6.6-2 6.6h16s-2-1.7-2-6.6Z"
      fill="currentColor"
      fill-opacity="0.13"
    />
    <path d="M9.7 18.7a2.5 2.5 0 0 0 4.6 0" />
    <path d="M8.6 9.2a3.4 3.4 0 0 1 3.4-3.4" stroke-width="1.25" stroke-opacity="0.5" />
    <path d="M17.8 3.2 19 5.3 21.2 6.5 19 7.7 17.8 9.8 16.6 7.7 14.4 6.5 16.6 5.3Z" fill="#E12885" stroke="none" />
  </svg>

  <!-- Light Apps Grid -->
  <svg
    v-else-if="name === 'apps'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <rect x="3.5" y="3.5" width="7" height="7" rx="2.2" fill="currentColor" fill-opacity="0.18" />
    <path d="M17 3.3 20.7 7 17 10.7 13.3 7Z" fill="currentColor" fill-opacity="0.12" />
    <rect x="3.5" y="13.5" width="7" height="7" rx="2.2" />
    <rect x="13.5" y="13.5" width="7" height="7" rx="2.2" fill="currentColor" fill-opacity="0.18" />
    <circle cx="17" cy="7" r="1.1" fill="#E12885" stroke="none" />
  </svg>

  <svg
    v-else-if="name === 'contacts'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <rect x="5" y="3" width="15" height="18" rx="3" fill="currentColor" fill-opacity=".12" />
    <path d="M3 7h4M3 12h4M3 17h4" />
    <circle cx="12.7" cy="9" r="2.3" />
    <path d="M8.8 17c.4-2.4 1.8-3.6 3.9-3.6s3.5 1.2 3.9 3.6" />
  </svg>
  <!-- Settings -->
  <svg
    v-else-if="name === 'settings'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <circle cx="12" cy="12" r="3.1" fill="currentColor" fill-opacity="0.2" />
    <circle cx="12" cy="12" r="5.6" stroke-width="1.1" stroke-opacity="0.28" />
    <path d="M19.4 13.4a7.7 7.7 0 0 0 0-2.8l1.8-1.4-1.7-3-2.2.8a7.6 7.6 0 0 0-2.4-1.4L14.5 3h-3.4l-.4 2.6a7.6 7.6 0 0 0-2.4 1.4l-2.2-.8-1.7 3 1.8 1.4a7.7 7.7 0 0 0 0 2.8l-1.8 1.4 1.7 3 2.2-.8c.7.6 1.5 1.1 2.4 1.4l.4 2.6h3.4l.4-2.6c.9-.3 1.7-.8 2.4-1.4l2.2.8 1.7-3-1.8-1.4Z" />
  </svg>

  <!-- Sun (Light sky mode) -->
  <svg
    v-else-if="name === 'sun'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <circle cx="12" cy="12" r="4.1" fill="currentColor" fill-opacity="0.2" />
    <path d="M12 2.6v2.2M12 19.2v2.2M4.8 4.8l1.6 1.6M17.6 17.6l1.6 1.6M2.6 12h2.2M19.2 12h2.2M4.8 19.2l1.6-1.6M17.6 6.4l1.6-1.6" />
    <path d="M10.4 10.6a2.3 2.3 0 0 1 2.6-1.2" stroke-width="1.15" stroke-opacity="0.55" />
  </svg>

  <!-- Moon (Night stage mode) -->
  <svg
    v-else-if="name === 'moon'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.75"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path d="M19.6 14.5A8 8 0 0 1 9.5 4.4a8 8 0 1 0 10.1 10.1Z" fill="currentColor" fill-opacity="0.2" />
    <path d="M17.5 3.6 18.2 5.4 20 6.1 18.2 6.8 17.5 8.6 16.8 6.8 15 6.1 16.8 5.4Z" fill="#E12885" stroke="none" />
    <circle cx="20.2" cy="10.2" r="0.9" fill="currentColor" fill-opacity="0.65" stroke="none" />
  </svg>

  <!-- Refresh -->
  <svg
    v-else-if="name === 'refresh'"
    :class="className"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.9"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path d="M19.8 10.8a8 8 0 0 0-13.9-4.5L3.8 8.2" />
    <path d="M3.8 4.2v4h4" />
    <path d="M4.2 13.2a8 8 0 0 0 13.9 4.5l2.1-1.9" />
    <path d="M20.2 19.8v-4h-4" />
  </svg>

  <!-- Brand Mark (stylized headphone arc + faceted note + magenta crystal star) -->
  <svg
    v-else-if="name === 'brand'"
    :class="className"
    viewBox="0 0 32 32"
    fill="none"
    aria-hidden="true"
  >
    <!-- Headphone outer arc -->
    <path
      d="M7.5 17.2C7.5 11.4 11.3 6.8 16 6.8s8.5 4.6 8.5 10.4"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-opacity="0.92"
    />
    <!-- Ear cushion ticks -->
    <rect x="6" y="15.8" width="2.8" height="5.6" rx="1.4" fill="currentColor" fill-opacity="0.4" />
    <rect x="23.2" y="15.8" width="2.8" height="5.6" rx="1.4" fill="currentColor" fill-opacity="0.4" />
    <!-- Faceted beamed musical note -->
    <path
      d="M14.4 22.8V12.5l7.4-1.8v8.6"
      stroke="currentColor"
      stroke-width="2.1"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path d="M14.4 15.2l7.4-1.8" stroke="currentColor" stroke-width="1.2" stroke-opacity="0.45" stroke-linecap="round" />
    <ellipse cx="12" cy="23" rx="2.7" ry="2.2" transform="rotate(-14 12 23)" fill="currentColor" />
    <ellipse cx="19.5" cy="19.8" rx="2.5" ry="2.1" transform="rotate(-14 19.5 19.8)" fill="currentColor" />
    <!-- Prismatic 4-point magenta crystal accent -->
    <path d="M24.6 5.2 25.7 8.1 28.6 9.2 25.7 10.3 24.6 13.2 23.5 10.3 20.6 9.2 23.5 8.1Z" fill="#E12885" />
    <circle cx="9.6" cy="9.4" r="1.1" fill="currentColor" fill-opacity="0.55" />
  </svg>

  <!-- Equalizer / Vocaloid Wave Decorative Motif -->
  <svg
    v-else-if="name === 'mikuWave'"
    :class="className"
    viewBox="0 0 180 68"
    fill="none"
    aria-hidden="true"
  >
    <path
      d="M4 44 C24 14, 44 58, 66 30 C88 2, 110 54, 134 24 C148 8, 162 20, 174 12"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-opacity="0.46"
      stroke-linecap="round"
    />
    <path
      d="M4 50 C28 32, 50 56, 76 38 C102 20, 126 52, 152 34 C162 26, 168 30, 174 26"
      stroke="#E12885"
      stroke-width="1"
      stroke-opacity="0.28"
      stroke-linecap="round"
      stroke-dasharray="2.5 3.5"
    />
    <g fill="currentColor">
      <rect x="16" y="36" width="3.8" height="18" rx="1.9" fill-opacity="0.32" />
      <rect x="25" y="22" width="3.8" height="32" rx="1.9" fill-opacity="0.44" />
      <rect x="34" y="30" width="3.8" height="24" rx="1.9" fill-opacity="0.3" />
      <rect x="43" y="14" width="3.8" height="40" rx="1.9" fill-opacity="0.5" />
      <rect x="52" y="26" width="3.8" height="28" rx="1.9" fill-opacity="0.36" />
      <rect x="61" y="38" width="3.8" height="16" rx="1.9" fill-opacity="0.26" />
      <rect x="70" y="20" width="3.8" height="34" rx="1.9" fill-opacity="0.42" />
      <rect x="79" y="10" width="3.8" height="44" rx="1.9" fill-opacity="0.54" />
      <rect x="88" y="24" width="3.8" height="30" rx="1.9" fill-opacity="0.38" />
      <rect x="97" y="34" width="3.8" height="20" rx="1.9" fill-opacity="0.28" />
      <rect x="106" y="20" width="3.8" height="34" rx="1.9" fill-opacity="0.44" />
      <rect x="115" y="30" width="3.8" height="24" rx="1.9" fill-opacity="0.32" />
      <rect x="124" y="40" width="3.8" height="14" rx="1.9" fill-opacity="0.24" />
    </g>
    <rect x="43" y="9" width="3.8" height="2.4" rx="1.2" fill="#E12885" fill-opacity="0.72" />
    <rect x="79" y="5" width="3.8" height="2.4" rx="1.2" fill="#E12885" fill-opacity="0.8" />
    <path d="M148 15 L150 20 L155 22 L150 24 L148 29 L146 24 L141 22 L146 20 Z" fill="#E12885" fill-opacity="0.78" />
    <path d="M164 36 L167 39 L164 42 L161 39 Z" fill="currentColor" fill-opacity="0.62" />
  </svg>

  <!-- LightApp icons -->
  <svg v-else-if="name === 'globe'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <circle cx="12" cy="12" r="8.5" fill="currentColor" fill-opacity="0.14" />
    <path d="M3.8 12h16.4M12 3.5c2.6 2.8 2.6 14.2 0 17M12 3.5c-2.6 2.8-2.6 14.2 0 17" />
    <circle cx="17.8" cy="6.2" r="1.1" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'book'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M4.5 5.5A2.5 2.5 0 0 1 7 3h12.5v16H7a2.5 2.5 0 0 0-2.5 2.5V5.5Z" fill="currentColor" fill-opacity="0.14" />
    <path d="M4.5 18.5A2.5 2.5 0 0 1 7 16h12.5" />
    <path d="M9 7.5h6M9 10.8h4" stroke-opacity="0.8" />
    <path d="M16 3v4.5l1.5-1 1.5 1V3" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'card'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="3" y="5.5" width="18" height="13" rx="3" fill="currentColor" fill-opacity="0.14" />
    <path d="M3.5 9.8h17" />
    <path d="M7.2 14.5h4.2" />
    <path d="M16.5 13 18 14.5 16.5 16 15 14.5Z" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'library'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M3.5 9.5 12 4.3l8.5 5.2H3.5Z" fill="currentColor" fill-opacity="0.16" />
    <path d="M6.2 12v6M10.1 12v6M13.9 12v6M17.8 12v6M3.5 19.6h17" />
    <circle cx="12" cy="7.4" r="0.95" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'wrench'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M14.7 6.3a4 4 0 0 0 5 5L12 19a2.8 2.8 0 0 1-4-4l6.7-8.7Z" fill="currentColor" fill-opacity="0.14" />
    <path d="M16.5 3.5a4 4 0 0 0-3.2 6.4" />
    <circle cx="9.8" cy="17.1" r="0.9" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'calendar'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="3.5" y="5" width="17" height="15.5" rx="3.5" fill="currentColor" fill-opacity="0.14" />
    <path d="M8 3.2v3.3M16 3.2v3.3M4 10h16" />
    <path d="M12 12.9 13.7 14.6 12 16.3 10.3 14.6Z" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'mail'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="3" y="5.5" width="18" height="13" rx="3" fill="currentColor" fill-opacity="0.14" />
    <path d="m4.5 7 7.5 5.8L19.5 7" />
    <circle cx="18.2" cy="7.5" r="1.2" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'door'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M5 20V5.5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2V20" fill="currentColor" fill-opacity="0.14" />
    <path d="M3 20h18" />
    <path d="M14.8 10.6 16.2 12 14.8 13.4 13.4 12Z" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'sparkles'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M12 3.2 14 8.8 19.6 10.8 14 12.8 12 18.4 10 12.8 4.4 10.8 10 8.8 12 3.2Z" fill="currentColor" fill-opacity="0.18" />
    <path d="M18.6 17.2 19.4 19.2 21.4 20 19.4 20.8 18.6 22.8 17.8 20.8 15.8 20 17.8 19.2 18.6 17.2Z" fill="#E12885" stroke="none" />
  </svg>
  <svg v-else-if="name === 'shield'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M12 3 4.8 6v5.7c0 4.5 3.1 8 7.2 9.3 4.1-1.3 7.2-4.8 7.2-9.3V6L12 3Z" fill="currentColor" fill-opacity="0.16" />
    <path d="m9 12.2 2.1 2.1 4.1-4.3" />
    <path d="M12 5.4v2" stroke-width="1.15" stroke-opacity="0.4" />
  </svg>
  <!-- Optional small accent icons -->
  <svg v-else-if="name === 'note'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M10 17.5V6.2l9-2.2v11.2" />
    <ellipse cx="7.4" cy="17.8" rx="2.7" ry="2.2" transform="rotate(-14 7.4 17.8)" fill="currentColor" fill-opacity="0.22" />
    <ellipse cx="16.4" cy="15.5" rx="2.7" ry="2.2" transform="rotate(-14 16.4 15.5)" fill="currentColor" fill-opacity="0.22" />
  </svg>
  <svg v-else-if="name === 'star'" :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true">
    <path d="M12 3.2 14.3 9.7 20.8 12 14.3 14.3 12 20.8 9.7 14.3 3.2 12 9.7 9.7 12 3.2Z" fill="currentColor" fill-opacity="0.18" />
  </svg>
  <!-- Default fallback icon -->
  <svg v-else :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="4" y="4" width="16" height="16" rx="4.5" fill="currentColor" fill-opacity="0.15" />
    <path d="M12 7.2 13.5 10.5 16.8 12 13.5 13.5 12 16.8 10.5 13.5 7.2 12 10.5 10.5 12 7.2Z" fill="currentColor" fill-opacity="0.22" />
  </svg>
</template>
