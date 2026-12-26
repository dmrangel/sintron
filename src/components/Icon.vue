<script setup lang="ts">
// Ícones próprios, traço simples (24×24).
const paths: Record<string, string> = {
  home: "M4 11l8-7 8 7v9h-5v-6H9v6H4z",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5",
  heart: "M12 20S4 15 4 9.5A4.5 4.5 0 0 1 12 7a4.5 4.5 0 0 1 8 2.5C20 15 12 20 12 20z",
  list: "M4 6h16M4 12h16M4 18h10",
  disc: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4z",
  queue: "M4 6h16M4 11h16M4 16h8M16 14v6l5-3z",
  dj: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 3c0 5 3 9 9 9M8 12a4 4 0 0 0 4 4",
  eq: "M6 4v7M6 15v5M12 4v3M12 11v9M18 4v9M18 17v3M4 13h4M10 9h4M16 15h4",
  gear: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
  back: "M20 12H4M11 5l-7 7 7 7",
  check: "M5 12.5l5 5 9-10",
  expand: "M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7",
  collapse: "M20 10h-6V4M14 10l6-6M4 14h6v6M10 14l-6 6",
  chevron: "M6 9l6 6 6-6",
  grip: "M5 9h14M5 15h14",
  logout: "M10 4H5v16h5M15 8l4 4-4 4M19 12H10",
  log: "M4 5h16v14H4zM8 10l2 2-2 2M12.5 14.5H16",
  copy: "M9 9h11v11H9zM15 9V4H4v11h5",
  plus: "M12 5v14M5 12h14",
  shuffle: "M4 7h3l10 10h3M4 17h3l3-3M14 10l3-3h3M18 5l2 2-2 2M18 15l2 2-2 2",
  repeat: "M5 11V8h13M16 5l3 3-3 3M19 13v3H6M8 19l-3-3 3-3",
  volume: "M4 9v6h4l5 4V5L8 9zM16.5 9a4 4 0 0 1 0 6",
  lyrics: "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM6 11a6 6 0 0 0 12 0M12 17v4M9 21h6",
  user: "M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM5 20c0-4 3-6 7-6s7 2 7 6",
};
const solid: Record<string, string> = {
  play: "M7 5v14l12-7z",
  pause: "M6 5h4v14H6zM14 5h4v14h-4z",
  prev: "M6 5h2v14H6zM20 5v14L9 12z",
  next: "M16 5h2v14h-2zM4 5v14l11-7z",
};
defineProps<{ name: string; filled?: boolean }>();
</script>

<template>
  <svg viewBox="0 0 24 24" class="h-5 w-5 shrink-0" aria-hidden="true">
    <path v-if="solid[name]" :d="solid[name]" fill="currentColor" />
    <path
      v-else
      :d="paths[name]"
      :fill="filled ? 'currentColor' : 'none'"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
</template>
