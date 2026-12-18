<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Themes from "./Themes.svelte";
  import { autoLabel, isLinux, micName, systemDefault } from "../lib/platform";
  import { update, checkForUpdate, installUpdate } from "../lib/update.svelte";
  import { api, errText } from "../lib/api";
  import { app, toast, refreshDevices } from "../lib/store.svelte";
  import type { BusId } from "../lib/types";

  const audio = $derived(app.settings!.audio);
  const LAT = [10, 15, 20, 30, 50];
  const REPO = "https://github.com/fabio-secchiari/ruckus-mixer";
  const VB = "https://vb-audio.com/Cable/";

  async function setDevice(bus: BusId, v: string) {
    app.settings!.audio[bus].device = v || null;
    await api.setBusDevice(bus, v || null);
  }

  async function setLatency(ms: number) {
    app.settings!.audio.latency_ms = ms;
    await api.setLatency(ms);
  }

  async function setExclusive() {
    const v = !audio.exclusive_virtual_mic;
    app.settings!.audio.exclusive_virtual_mic = v;
    await api.setExclusiveVirtualMic(v);
  }

  async function autostart() {
    try {
      app.autostart = await api.setAutostart(!app.autostart);
    } catch (e) {
      toast(errText(e));
    }
  }

  function closeToTray() {
    const v = !app.settings!.app.close_to_tray;
    app.settings!.app.close_to_tray = v;
    api.setCloseToTray(v);
  }
</script>

<div class="settings">
  <section class="panel card audio" aria-label="Audio">
    <span class="label">Audio</span>
    {#if app.status.problems.length}
      <ul class="problems">
        {#each app.status.problems as p}<li>{p}</li>{/each}
      </ul>
    {/if}
    {#if !app.devices.vb_cable && isLinux()}
      <div class="guide">
        <b>Microfono virtuale non disponibile</b>
        <p>Su Linux Ruckus lo crea da solo, ma servono PulseAudio o PipeWire (con pipewire-pulse) e i comandi <span class="mono">pactl</span> e <span class="mono">parec</span>.</p>
        <ol>
          <li>Rocky, Fedora: <span class="mono">sudo dnf install pulseaudio-utils</span>. Ubuntu, Debian: <span class="mono">sudo apt install pulseaudio-utils</span>.</li>
          <li>Poi premi <i>Riavvia audio</i> qui sotto.</li>
        </ol>
      </div>
    {:else if !app.devices.vb_cable}
      <div class="guide">
        <b>VB-CABLE non è installato</b>
        <p>Serve per creare il microfono virtuale che Discord e i giochi possono usare. È gratuito e non mostra popup.</p>
        <ol>
          <li>Scarica il pacchetto da <button class="link" onclick={() => openUrl(VB)}>vb-audio.com/Cable</button> ed estrai lo zip.</li>
          <li>Tasto destro su <span class="mono">VBCABLE_Setup_x64.exe</span> → <i>Esegui come amministratore</i> → <i>Install Driver</i>.</li>
          <li>Riavvia il PC, poi premi <i>Riavvia audio</i> qui sotto.</li>
        </ol>
      </div>
    {/if}
    <label class="opt">
      <div><b>Cuffie</b><span class="sub">Dove senti tu il mix delle cuffie</span></div>
      <select class="field" value={audio.monitor.device ?? ""} onfocus={refreshDevices} onchange={(e) => setDevice("monitor", e.currentTarget.value)}>
        <option value="">{systemDefault()}</option>
        {#each app.devices.outputs as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
      </select>
    </label>
    <label class="opt">
      <div><b>Mic virtuale</b><span class="sub">{isLinux() ? "«Ruckus-Mic-Virtuale», creato da Ruckus" : "«CABLE Input» o «Altoparlanti (VB-Audio Virtual Cable)»"}</span></div>
      <select class="field" value={audio.virtual_mic.device ?? ""} onfocus={refreshDevices} onchange={(e) => setDevice("virtual_mic", e.currentTarget.value)}>
        <option value="">{autoLabel()}</option>
        {#each app.devices.outputs as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
      </select>
    </label>
    {#if !isLinux()}
      <div class="opt">
        <div><b>Nascondi la voce allo stream</b><span class="sub">
          {#if !audio.exclusive_virtual_mic}Spento: se condividi lo schermo intero su Discord, chi guarda può sentirti due volte.
          {:else if app.status.running && !app.status.virtual_exclusive}VB-CABLE non accetta la modalità esclusiva: controlla in Windows → Audio → CABLE Input → Proprietà → Avanzate.
          {:else}Il mic virtuale usa la modalità esclusiva: la condivisione dello schermo non cattura la tua voce una seconda volta.{/if}
        </span></div>
        <button class="toggle" aria-label="Nascondi la voce allo stream" aria-pressed={audio.exclusive_virtual_mic} onclick={setExclusive}></button>
      </div>
    {/if}
    <div class="opt">
      <div><b>Margine dei buffer</b><span class="sub">Più basso = meno ritardo. Se senti scatti, alzalo.</span></div>
      <div class="segsmall">
        {#each LAT as ms}<button aria-pressed={audio.latency_ms === ms} onclick={() => setLatency(ms)}>{ms} ms</button>{/each}
      </div>
    </div>
    <div class="opt">
      <div><b>Stato</b><span class="sub mono">
        {app.status.running ? `in funzione · orologio: ${app.status.clock_device ?? "?"} · ~${Math.round(app.status.latency_ms)} ms dal mic al mic virtuale` : "fermo"}
      </span></div>
      <button class="btn" onclick={() => api.restartAudio()}>Riavvia audio</button>
    </div>
  </section>

  <section class="panel card" aria-label="Discord e giochi">
    <span class="label">Come usarlo in Discord, nei giochi e in OBS</span>
    <ol class="steps">
      <li>Discord → Impostazioni → Voce e video → <b>Dispositivo di input</b>: «{micName()}».</li>
      <li>Sempre lì: spegni la <b>riduzione del rumore</b> di Discord (la fa già Ruckus) e metti la sensibilità in automatico o la modalità Push to talk.</li>
      <li>Nei giochi (es. Rainbow Six Siege → Audio → Chat vocale) scegli lo stesso «{micName()}» come microfono.</li>
      <li>In OBS aggiungi una sorgente <b>{isLinux() ? "Acquisizione ingresso audio (PulseAudio)" : "Cattura ingresso audio"}</b> su «{micName()}».</li>
    </ol>
  </section>

  <section class="panel card" aria-label="Applicazione">
    <span class="label">Applicazione</span>
    <div class="opt"><div><b>Avvia all'accensione</b><span class="sub">Parte nascosto nella tray, pronto per le scorciatoie</span></div>
      <button class="toggle" aria-label="Avvia all'accensione" aria-pressed={app.autostart} onclick={autostart}></button></div>
    <div class="opt"><div><b>La X nasconde nella tray</b><span class="sub">Per chiudere davvero: tasto destro sull'icona → Esci</span></div>
      <button class="toggle" aria-label="La X nasconde nella tray" aria-pressed={app.settings!.app.close_to_tray} onclick={closeToTray}></button></div>
    <div class="opt">
      <div><b>Aggiornamenti automatici</b><span class="sub">
        {#if !app.updater}Attivi nella versione installata da una release (su Linux solo l'AppImage).
        {:else if update.status === "available"}Disponibile la versione {update.version}.
        {:else if update.status === "none"}Hai l'ultima versione.
        {:else if update.status === "checking"}Controllo in corso…
        {:else if update.status === "error"}Ultimo controllo non riuscito.
        {:else}Ruckus controlla da solo all'avvio se c'è una versione nuova.{/if}
      </span></div>
      <div class="row">
        {#if update.status === "available"}
          <button class="btn accent" onclick={installUpdate}>Aggiorna</button>
        {:else}
          <button class="btn" disabled={!app.updater || update.status === "checking"} onclick={() => checkForUpdate(false)}>Controlla ora</button>
        {/if}
        <button class="toggle" aria-label="Controlla da solo all'avvio" title="Controlla da solo all'avvio" disabled={!app.updater}
          aria-pressed={app.settings!.app.auto_update}
          onclick={() => { const v = !app.settings!.app.auto_update; app.settings!.app.auto_update = v; api.setAutoUpdate(v); }}></button>
      </div>
    </div>
    <div class="opt"><div><b>Ruckus {app.version}</b><span class="sub">Software libero, licenza GPL-3.0</span></div>
      <button class="btn" onclick={() => openUrl(REPO)}>GitHub</button></div>
  </section>
  <Themes />
</div>

<style>
  .settings { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr); gap: 14px; align-items: start; }
  .audio { grid-row: span 2; }
  .row { display: flex; gap: 8px; align-items: center; }
  .card { display: grid; gap: 4px; }
  .audio .opt { grid-template-columns: minmax(170px, 1fr) minmax(0, 1.5fr); }
  .audio .opt > :last-child { justify-self: end; }
  .opt select { width: 100%; max-width: 340px; }
  .problems { margin: 4px 0; padding: 8px 12px 8px 28px; background: var(--hot-soft); border: 1px solid color-mix(in srgb, var(--hot) 35%, transparent); border-radius: var(--r-ctl); font-size: 13px; }
  .guide { margin: 4px 0 8px; padding: 10px 12px; border-left: 2px solid var(--accent); background: var(--well); border-radius: 0 6px 6px 0; font-size: 13px; }
  .guide p { margin: 4px 0; color: var(--muted); }
  .guide ol, .steps { margin: 6px 0 0; padding-left: 20px; display: grid; gap: 6px; font-size: 13px; color: var(--muted); }
  .steps b, .guide b { color: var(--fg); font-weight: 600; }
  @media (max-width: 900px) { .settings { grid-template-columns: minmax(0, 1fr); } .audio { grid-row: auto; } }
</style>
