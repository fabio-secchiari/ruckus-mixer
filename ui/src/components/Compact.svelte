<script lang="ts">
  // Finestrella sempre in primo piano: mic, stop e i suoni con una scorciatoia.
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/api";
  import { app, meters } from "../lib/store.svelte";
  import { comboText, isModifier, keyName, sortCombo } from "../lib/keys";

  const bindings = $derived(app.settings?.hotkeys.profiles.find((p) => p.id === app.settings?.hotkeys.active)?.bindings ?? {});
  const pads = $derived(
    app.library.sounds
      .map((s) => ({ s, combo: bindings["sound:" + s.id] }))
      .sort((a, b) => (a.combo ? 0 : 1) - (b.combo ? 0 : 1) || comboText(a.combo).localeCompare(comboText(b.combo)))
      .slice(0, 12),
  );
  const mic = $derived(app.settings?.audio.inputs.find((s) => s.voice));
  const micDb = $derived(mic ? Math.max(...(meters.strips[mic.id]?.db ?? [-100, -100])) : -100);
  const shortKey = (c: string[] | undefined) => (c ? sortCombo(c).filter((k) => !isModifier(k)).map(keyName).join("") : "");
</script>

<div class="compact">
  <div class="bar" data-tauri-drag-region>
    <span data-tauri-drag-region>Ruckus</span>
    <button class="x" aria-label="Nascondi" onclick={() => getCurrentWindow().hide()}>×</button>
  </div>
  <div class="body">
    <div class="mic">
      <span>Mic</span>
      <div class="hbar"><i style:width="{(1 - Math.max(0, Math.min(1, (micDb + 60) / 60))) * 100}%"></i></div>
      <button class="btn mute small" aria-pressed={mic?.mute ?? false} onclick={() => api.toggleMicMute()}>Mute</button>
      <button class="btn small" class:accent={mic?.routes.monitor ?? false} aria-pressed={mic?.routes.monitor ?? false}
        title="Ascoltati in cuffia" onclick={() => api.toggleMicMonitor()}>Ascolto</button>
    </div>
    <div class="pads">
      {#each pads as { s, combo } (s.id)}
        <button class="pad" class:playing={meters.playing[s.id] !== undefined} onclick={() => api.play(s.id)}>
          <span>{s.name}</span><small class="mono">{shortKey(combo)}</small>
        </button>
      {/each}
    </div>
    <div class="foot">
      <button class="btn small" onclick={() => api.stopAll()}>Stop tutto</button>
      <button class="btn small" onclick={() => api.showMain()}>Apri Ruckus</button>
    </div>
  </div>
</div>

<style>
  .compact { height: 100vh; display: grid; grid-template-rows: auto 1fr; background: var(--panel); border: 1px solid var(--line-2); }
  .bar { display: flex; align-items: center; justify-content: space-between; padding: 4px 4px 4px 10px; background: var(--panel-2); border-bottom: 1px solid var(--line); font-size: 12px; color: var(--muted); }
  .x { border: 0; background: transparent; color: var(--muted); font-size: 18px; line-height: 1; padding: 2px 8px; border-radius: var(--r-ctl); }
  .x:hover { background: var(--line); color: var(--fg); }
  .body { padding: 10px; display: grid; gap: 8px; align-content: start; overflow: auto; }
  .mic { display: grid; grid-template-columns: auto 1fr auto auto; gap: 6px; align-items: center; font-size: 12px; }
  /* Il gradiente sta sulla barra intera; la parte non raggiunta è coperta da destra. */
  .hbar { position: relative; height: 6px; border-radius: 3px; overflow: hidden; background: linear-gradient(90deg, var(--ok) 0 70%, var(--warn) 70% 90%, var(--hot) 90%); }
  .hbar i { position: absolute; top: 0; right: 0; bottom: 0; background: var(--led-off); }
  .pads { display: grid; grid-template-columns: repeat(3, 1fr); gap: 5px; }
  .pad { border: 1px solid var(--line); background: var(--panel-2); border-radius: var(--r-ctl); padding: 6px; font-size: 11px; text-align: left; line-height: 1.2; min-height: 46px; display: grid; align-content: space-between; overflow: hidden; }
  .pad small { color: var(--dim); font-size: 10px; }
  .pad.playing { border-color: var(--accent); background: var(--accent-soft); }
  .foot { display: flex; gap: 6px; justify-content: space-between; }
</style>
