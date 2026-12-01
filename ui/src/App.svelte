<script lang="ts">
  import Mixer from "./components/Mixer.svelte";
  import Soundboard from "./components/Soundboard.svelte";
  import Hotkeys from "./components/Hotkeys.svelte";
  import Settings from "./components/Settings.svelte";
  import Voice from "./components/Voice.svelte";
  import Compact from "./components/Compact.svelte";
  import { api } from "./lib/api";
  import { cableLabel } from "./lib/platform";
  import { update, checkForUpdate, installUpdate } from "./lib/update.svelte";
  import { app, meters, ui, init, type View } from "./lib/store.svelte";

  const compact = location.hash === "#compact";
  init().then(() => {
    // Controllo silenzioso qualche secondo dopo l'avvio, solo nella finestra principale.
    if (!compact && app.updater && app.settings?.app.auto_update) setTimeout(() => checkForUpdate(true), 5000);
  });

  const TABS: [View, string][] = [
    ["mixer", "Mixer"],
    ["voice", "Voce"],
    ["board", "Soundboard"],
    ["keys", "Scorciatoie"],
    ["settings", "Impostazioni"],
  ];
  const hk = $derived(app.settings?.hotkeys);
  const vbOk = $derived(!!app.devices.vb_cable && app.status.running);
</script>

{#if compact}
  {#if app.ready}<Compact />{/if}
{:else}
  <div class="app">
    <header class="top">
      <div class="brand">
        <svg width="26" height="26" viewBox="0 0 26 26" aria-hidden="true">
          <rect x="1" y="1" width="24" height="24" rx="6" style="fill: var(--panel-2); stroke: var(--line-2)" />
          <line x1="8" y1="6" x2="8" y2="20" style="stroke: var(--dim)" stroke-width="1.5" />
          <line x1="13" y1="6" x2="13" y2="20" style="stroke: var(--dim)" stroke-width="1.5" />
          <line x1="18" y1="6" x2="18" y2="20" style="stroke: var(--dim)" stroke-width="1.5" />
          <rect x="5.5" y="14" width="5" height="3" rx="1" style="fill: var(--accent)" />
          <rect x="10.5" y="8" width="5" height="3" rx="1" style="fill: var(--accent)" />
          <rect x="15.5" y="11" width="5" height="3" rx="1" style="fill: var(--accent)" />
        </svg>
        <span class="name">RUCKUS</span>
      </div>
      <div class="tabs" role="tablist" aria-label="Sezioni">
        {#each TABS as [v, label]}
          <button class="tab" role="tab" aria-selected={ui.view === v} onclick={() => (ui.view = v)}>{label}</button>
        {/each}
      </div>
      <div class="right">
        {#if update.status === "available"}
          <button class="chip upd" onclick={installUpdate} title={update.notes}>Aggiorna a {update.version}</button>
        {:else if update.status === "downloading"}
          <span class="chip upd">Scarico… {Math.round(update.progress * 100)}%</span>
        {:else if update.status === "installing"}
          <span class="chip upd">Installo…</span>
        {/if}
        <button class="chip" class:bad={!vbOk} onclick={() => (ui.view = "settings")}>
          <span class="dot"></span>{app.devices.vb_cable ? (app.status.running ? `${cableLabel()} attivo` : "Audio fermo") : `${cableLabel()} mancante`}
        </button>
        {#if hk}
          <label class="chip">Profilo
            <select aria-label="Profilo scorciatoie" value={hk.active} onchange={(e) => api.setActiveProfile(e.currentTarget.value)}>
              {#each hk.profiles as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
            </select>
          </label>
        {/if}
      </div>
    </header>

    <main>
      {#if app.error}
        <div class="panel fatal"><b>Ruckus non riesce a parlare con il motore audio.</b><p class="mono">{app.error}</p></div>
      {:else if !app.ready}
        <p class="dim">Avvio…</p>
      {:else if ui.view === "mixer"}
        <Mixer />
      {:else if ui.view === "voice"}
        <Voice />
      {:else if ui.view === "board"}
        <Soundboard />
      {:else if ui.view === "keys"}
        <Hotkeys />
      {:else}
        <Settings />
      {/if}
    </main>

    <footer class="status mono">
      <span>48 kHz</span>
      <span>latenza <b>~{Math.round(app.status.latency_ms)} ms</b></span>
      <span>mixer <b>{(meters.load * 100).toFixed(1).replace(".", ",")}%</b></span>
      {#if app.status.clock_device}<span class="ok">mic virtuale → {app.status.virtual_mic_device ?? "—"}</span>{/if}
      {#if app.status.problems.length}<button class="warn" onclick={() => (ui.view = "settings")}>{app.status.problems.length} problema/i: apri impostazioni</button>{/if}
    </footer>
  </div>
{/if}

{#if ui.toast}<div class="toast" role="status">{ui.toast}</div>{/if}

<style>
  .app { height: 100vh; display: grid; grid-template-rows: auto 1fr auto; gap: 12px; padding: 14px 16px 10px; }
  main { overflow: auto; min-height: 0; padding-bottom: 6px; }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 20px; background: var(--panel); border: 1px solid var(--line); border-radius: var(--r-panel); padding: 8px 12px; }
  .brand { display: flex; align-items: center; gap: 10px; }
  .name { font-family: var(--f-display); font-stretch: 125%; font-weight: 800; font-size: 18px; letter-spacing: 0.04em; }
  .tabs { display: flex; gap: 2px; background: var(--well); border-radius: var(--r-box); padding: 3px; }
  .tab { border: 0; background: transparent; padding: 7px 14px; border-radius: var(--r-ctl); font-family: var(--f-display); font-stretch: 112%; font-weight: 600; font-size: 13px; color: var(--muted); }
  .tab[aria-selected="true"] { background: var(--panel-2); color: var(--fg); box-shadow: inset 0 0 0 1px var(--line-2); }
  .tab:hover { color: var(--fg); }
  .right { margin-left: auto; display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .chip { display: inline-flex; align-items: center; gap: 7px; border: 1px solid var(--line); background: var(--panel-2); border-radius: 999px; padding: 4px 11px; font-size: 12.5px; color: var(--muted); }
  .chip select { background: transparent; border: 0; color: var(--fg); font-size: 12.5px; padding: 0; }
  .chip select option { background: var(--panel); }
  .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 8px var(--ok); }
  .chip.bad .dot { background: var(--hot); box-shadow: 0 0 8px var(--hot); }
  .chip.bad { color: var(--fg); }
  .chip.upd { border-color: var(--accent); background: var(--accent-soft); color: var(--fg); }
  .status { display: flex; flex-wrap: wrap; gap: 4px 18px; align-items: center; font-size: 11.5px; color: var(--dim); padding: 0 4px; }
  .status b { color: var(--muted); font-weight: 400; }
  .status .ok { color: var(--ok); }
  .status .warn { border: 0; background: none; color: var(--warn); font: inherit; padding: 0; text-decoration: underline; }
  .fatal { max-width: 640px; }
  .toast { position: fixed; left: 50%; bottom: 18px; transform: translateX(-50%); background: var(--panel-2); border: 1px solid var(--line-2); border-radius: var(--r-box); padding: 9px 14px; font-size: 13px; box-shadow: 0 10px 30px var(--shadow); z-index: 20; max-width: calc(100% - 32px); }
</style>
