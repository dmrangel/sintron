<script setup lang="ts">
import { ref } from "vue";
import { attempt } from "../library";
import { player } from "../player";
import Icon from "./Icon.vue";

const opened = ref(false);
const time = (at: number) => new Date(at).toLocaleTimeString("pt-BR");
const isError = (t: string) => /error|erro|falha|fechou|não |sem token|not_ready/i.test(t);
const copy = () => attempt(() => navigator.clipboard.writeText(player.logs.map((l) => `${time(l.at)} ${l.text}`).join("\n")), "Registro copiado");
</script>

<template>
  <section class="overflow-hidden rounded-app-lg bg-app-card">
    <button class="flex w-full items-center gap-3 p-5 text-left hover:bg-app-card-raised" :aria-expanded="opened" aria-controls="player-log" @click="opened = !opened">
      <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-app bg-app-accent-soft text-app-accent"><Icon name="log" /></span>
      <span class="flex-1">
        <span class="block font-semibold text-app-text-strong">Registro do player</span>
        <span class="block text-sm text-app-text-muted">Útil para descobrir por que algo não tocou</span>
      </span>
      <span class="text-sm tabular-nums text-app-text-muted">{{ player.logs.length }}</span>
      <Icon name="chevron" class="text-app-text-muted transition-transform duration-200" :class="{ 'rotate-180': opened }" />
    </button>
    <div id="player-log" class="grid transition-[grid-template-rows] duration-200" :class="opened ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]'" :inert="!opened">
      <div class="overflow-hidden">
        <div class="border-t border-app-border p-5">
          <p v-if="!player.logs.length" class="text-sm text-app-text-muted">Nada registrado desde que o app abriu.</p>
          <template v-else>
            <ul class="max-h-60 overflow-y-auto rounded-app bg-app-panel p-3 text-xs select-text">
              <li v-for="(l, i) in player.logs" :key="i" class="flex gap-3 py-0.5">
                <time class="shrink-0 tabular-nums text-app-text-muted">{{ time(l.at) }}</time>
                <span class="min-w-0 break-words" :class="isError(l.text) ? 'text-app-danger' : 'text-app-text'">{{ l.text }}</span>
              </li>
            </ul>
            <button class="mt-3 flex items-center gap-2 rounded-app bg-app-card-raised px-3 py-1.5 text-sm font-medium text-app-text-strong" @click="copy"><Icon name="copy" /> Copiar</button>
          </template>
        </div>
      </div>
    </div>
  </section>
</template>
