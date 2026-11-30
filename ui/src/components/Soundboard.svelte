<script lang="ts">
  import Keys from "./Keys.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errText, throttle } from "../lib/api";
  import { app, meters, ui, toast } from "../lib/store.svelte";
  import { startRecording, stopRecording } from "../lib/record";
  import { fmtDb } from "../lib/fx";
  import type { PlayMode, SoundInfo } from "../lib/types";

  const ALL = "__tutte__";
  let category = $state(ALL);
  let query = $state("");

  const MODE_LABEL: Record<PlayMode, string> = { once: "una volta", loop: "loop", hold: "tieni premuto" };

  const categories = $derived([...new Set(app.library.sounds.map((s) => s.category))]);
  const bindings = $derived(app.settings!.hotkeys.profiles.find((p) => p.id === app.settings!.hotkeys.active)?.bindings ?? {});
  const visible = $derived(
    app.library.sounds.filter(
      (s) =>
        (category === ALL || s.category === category) &&
        (!query || (s.name + " " + s.file + " " + s.category).toLowerCase().includes(query.toLowerCase())),
    ),
  );
  const selected = $derived(app.library.sounds.find((s) => s.id === ui.selectedSound) ?? null);
  const soundCfg = (id: string) => app.settings!.library.sounds[id] ?? { volume_db: 0, mode: "once" as PlayMode };
  const sbStrip = $derived(app.settings!.audio.inputs.find((s) => s.source.type === "soundboard"));

  $effect(() => {
    if (category !== ALL && !categories.includes(category)) category = ALL;
  });

  const fmtDur = (d: number | null) => (d == null ? "…" : d < 60 ? d.toFixed(d < 10 ? 1 : 0).replace(".", ",") + " s" : `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}`);

  function press(s: SoundInfo) {
    ui.selectedSound = s.id;
    if (s.error) return toast(`«${s.name}» non si può leggere: ${s.error}`);
    api.play(s.id);
  }

  const saveSound = throttle((id: string, volume: number, mode: PlayMode) => api.setSoundSettings(id, volume, mode), 80);
  function updateSound(id: string, patch: Partial<{ volume_db: number; mode: PlayMode }>) {
    const cur = { ...soundCfg(id), ...patch };
    app.settings!.library.sounds[id] = cur;
    saveSound(id, cur.volume_db, cur.mode);
  }

  async function chooseFolder() {
    const dir = await open({ directory: true, multiple: false, defaultPath: app.library.root ?? undefined, title: "Cartella della soundboard" });
    if (typeof dir === "string") {
      await api.setLibraryRoot(dir);
      app.settings!.library.root = dir;
    }
  }

  async function autoAssign() {
    const cat = category === ALL ? categories[0] : category;
    if (!cat) return;
    const n = await api.autoAssign(cat);
    toast(n ? `Assegnati ${n} suoni di «${cat}» a Ctrl destro + tastierino` : `Nessun suono libero in «${cat}» o tasti del tastierino già tutti usati`);
  }

  function toggleRoute(k: "monitor" | "virtual_mic") {
    const s = sbStrip!;
    s.routes[k] = !s.routes[k];
    api.setStripRoutes(s.id, { ...s.routes }).catch((e) => toast(errText(e)));
  }
</script>

<div class="board">
  <section class="panel main" aria-label="Suoni">
    <div class="toolbar">
      <div class="tabs" role="tablist" aria-label="Categorie">
        <button role="tab" aria-selected={category === ALL} onclick={() => (category = ALL)}>Tutte <span class="n">{app.library.sounds.length}</span></button>
        {#each categories as c}
          <button role="tab" aria-selected={category === c} onclick={() => (category = c)}>
            {c} <span class="n">{app.library.sounds.filter((s) => s.category === c).length}</span>
          </button>
        {/each}
      </div>
      <input class="field search" type="search" placeholder="Cerca suono…" aria-label="Cerca suono" bind:value={query} />
      <button class="btn" onclick={() => api.stopAll()}>Stop tutto</button>
    </div>

    {#if app.library.loading && app.library.sounds.length === 0}
      <p class="empty">Carico i suoni…</p>
    {:else if app.library.sounds.length === 0}
      <div class="empty">
        <h3>La soundboard è vuota</h3>
        <p>Metti file <b>mp3, wav, ogg, flac</b> o <b>m4a</b> nella cartella qui sotto. Ogni sottocartella diventa una categoria. Ruckus se ne accorge da solo in un paio di secondi.</p>
        <p class="mono path">{app.library.root ?? "nessuna cartella"}</p>
        <div class="row">
          <button class="btn accent" onclick={() => api.openLibraryFolder().catch((e) => toast(errText(e)))}>Apri la cartella</button>
          <button class="btn" onclick={chooseFolder}>Scegli un'altra cartella</button>
        </div>
      </div>
    {:else}
      <div class="pads">
        {#each visible as s (s.id)}
          {@const cfg = soundCfg(s.id)}
          {@const prog = meters.playing[s.id]}
          <button
            class="pad"
            class:playing={prog !== undefined}
            class:sel={ui.selectedSound === s.id}
            class:broken={!!s.error}
            onpointerdown={() => { if (cfg.mode === "hold") press(s); }}
            onpointerup={() => { if (cfg.mode === "hold") api.release(s.id); }}
            onpointerleave={() => { if (cfg.mode === "hold" && prog !== undefined) api.release(s.id); }}
            onclick={() => { if (cfg.mode !== "hold") press(s); }}
            oncontextmenu={(e) => { e.preventDefault(); ui.selectedSound = s.id; }}
          >
            <span class="glow"></span>
            <span class="name">{s.name}</span>
            <span class="meta"><span class="mono file">{s.file} · {fmtDur(s.duration)}</span><span class="mode">{MODE_LABEL[cfg.mode]}{cfg.volume_db ? " · " + fmtDb(cfg.volume_db, 0) + " dB" : ""}</span></span>
            <span class="keys"><Keys combo={bindings["sound:" + s.id]} /></span>
            <span class="prog" style:width="{(prog ?? 0) * 100}%"></span>
          </button>
        {/each}
      </div>
      {#if visible.length === 0}<p class="empty">Nessun suono corrisponde a «{query}».</p>{/if}
    {/if}
  </section>

  <aside class="side">
    <section class="panel card" aria-label="Suono selezionato">
      <span class="label">Suono selezionato</span>
      {#if selected}
        {@const cfg = soundCfg(selected.id)}
        <div class="selname">{selected.name}<span class="dim mono">{selected.id}</span></div>
        <div class="field-row">
          <span>Volume</span>
          <input type="range" min="-30" max="12" step="0.5" value={cfg.volume_db} aria-label="Volume del suono"
            oninput={(e) => updateSound(selected.id, { volume_db: +e.currentTarget.value })} />
          <span class="mono">{fmtDb(cfg.volume_db)} dB</span>
        </div>
        <div class="segsmall" role="group" aria-label="Modalità">
          {#each Object.entries(MODE_LABEL) as [m, lab]}
            <button aria-pressed={cfg.mode === m} onclick={() => updateSound(selected.id, { mode: m as PlayMode })}>{lab}</button>
          {/each}
        </div>
        <div class="field-row">
          <span>Tasto</span>
          {#if ui.recording === "sound:" + selected.id}
            <span class="rec-on">premi la combinazione… (Esc annulla)</span>
            <button class="btn small" onclick={stopRecording}>Annulla</button>
          {:else}
            <Keys combo={bindings["sound:" + selected.id]} />
            <button class="btn small" onclick={() => startRecording("sound:" + selected.id)}>Cambia</button>
            {#if bindings["sound:" + selected.id]}<button class="btn small" onclick={() => api.setBinding("sound:" + selected.id, null)}>Togli</button>{/if}
          {/if}
        </div>
      {:else}
        <p>Clic destro su un pad per regolarne volume, modalità e tasto senza suonarlo.</p>
      {/if}
    </section>

    <section class="panel card" aria-label="Libreria">
      <span class="label">Libreria</span>
      <p class="mono path" title={app.library.root ?? ""}>{app.library.root ?? "nessuna cartella"}</p>
      <div class="row">
        <button class="btn" onclick={() => api.openLibraryFolder().catch((e) => toast(errText(e)))}>Apri</button>
        <button class="btn" onclick={chooseFolder}>Cambia</button>
        <button class="btn" onclick={() => api.rescanLibrary()}>Ricarica</button>
      </div>
      <button class="btn" onclick={autoAssign} disabled={!categories.length}>Assegna tasti a «{category === ALL ? (categories[0] ?? "…") : category}»</button>
      <div class="opt">
        <div><b>Ripremere ferma il suono</b><span class="sub">Altrimenti ogni pressione aggiunge una copia (spam)</span></div>
        <button class="toggle" aria-label="Ripremere ferma il suono" aria-pressed={app.settings!.library.press_again_stops}
          onclick={() => { const v = !app.settings!.library.press_again_stops; app.settings!.library.press_again_stops = v; api.setPressAgainStops(v); }}></button>
      </div>
    </section>

    {#if sbStrip}
      <section class="panel card" aria-label="Uscita soundboard">
        <span class="label">Uscita soundboard</span>
        <div class="routes">
          <button class="route" aria-pressed={sbStrip.routes.monitor} onclick={() => toggleRoute("monitor")}><span>→ Cuffie</span><span class="sw"></span></button>
          <button class="route" aria-pressed={sbStrip.routes.virtual_mic} onclick={() => toggleRoute("virtual_mic")}><span>→ Mic virtuale</span><span class="sw"></span></button>
        </div>
        <p>Il normalizzatore del canale soundboard porta ogni suono allo stesso volume percepito.</p>
      </section>
    {/if}
  </aside>
</div>

<style>
  .board { display: grid; grid-template-columns: minmax(0, 1fr) 300px; gap: 14px; align-items: start; }
  .main { display: grid; gap: 12px; align-content: start; }
  .toolbar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .tabs { display: flex; flex-wrap: wrap; gap: 2px; background: var(--well); border-radius: var(--r-box); padding: 3px; flex: 1 1 auto; min-width: 0; }
  .tabs button { border: 0; background: transparent; padding: 6px 12px; border-radius: var(--r-ctl); font-size: 13px; color: var(--muted); }
  .tabs button[aria-selected="true"] { background: var(--panel-2); color: var(--fg); box-shadow: inset 0 0 0 1px var(--line-2); }
  .tabs .n { font-family: var(--f-mono); font-size: 11px; color: var(--dim); margin-left: 3px; }
  .search { flex: 0 1 200px; }
  .pads { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 8px; }
  .pad {
    position: relative; overflow: hidden; border: 1px solid var(--line); background: var(--panel-2); border-radius: var(--r-box);
    padding: 10px 10px 9px; text-align: left; display: grid; gap: 6px; min-height: 96px; align-content: start;
    transition: border-color 0.12s, transform 0.08s;
  }
  .pad:hover { border-color: var(--line-2); }
  .pad:active { transform: translateY(1px); }
  .pad.sel { box-shadow: inset 0 0 0 1px var(--line-2); }
  .pad.playing { border-color: var(--accent); }
  .pad.broken { opacity: 0.5; }
  .glow { position: absolute; inset: 0; background: var(--accent-soft); opacity: 0; transition: opacity 0.2s; pointer-events: none; }
  .pad.playing .glow { opacity: 1; }
  .name { font-weight: 600; font-size: 14px; line-height: 1.2; position: relative; }
  .meta { display: grid; gap: 2px; font-size: 11px; color: var(--dim); position: relative; min-width: 0; }
  .file { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mode { font-family: var(--f-display); font-stretch: 112%; font-weight: 700; font-size: 9.5px; letter-spacing: 0.08em; text-transform: uppercase; color: var(--muted); }
  .keys { position: relative; min-height: 20px; }
  .prog { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--accent); }
  .empty { color: var(--muted); max-width: 60ch; display: grid; gap: 8px; padding: 12px 4px; }
  .empty h3 { margin: 0; color: var(--fg); font-family: var(--f-display); font-size: 16px; }
  .empty p { margin: 0; }
  .path { font-size: 12px; color: var(--fg); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; margin: 0; }
  .row { display: flex; gap: 6px; flex-wrap: wrap; }
  .side { display: grid; gap: 14px; align-content: start; }
  .card { display: grid; gap: 10px; }
  .card p { margin: 0; font-size: 12.5px; color: var(--muted); }
  .selname { font-weight: 600; display: grid; gap: 2px; }
  .selname .mono { font-size: 11px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .field-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: 12.5px; }
  .field-row input[type="range"] { flex: 1; accent-color: var(--accent); min-width: 80px; }
  .rec-on { color: var(--accent); font-size: 12px; }
  .routes { display: grid; gap: 5px; }
  .route {
    display: flex; align-items: center; justify-content: space-between; gap: 6px; border: 1px solid var(--line); background: transparent;
    border-radius: var(--r-ctl); padding: 5px 8px; font-size: 12px; color: var(--muted); text-align: left;
  }
  .route .sw { width: 24px; height: 13px; border-radius: 7px; background: var(--led-off); position: relative; }
  .route .sw::after { content: ""; position: absolute; top: 2px; left: 2px; width: 9px; height: 9px; border-radius: 50%; background: var(--dim); transition: transform 0.15s; }
  .route[aria-pressed="true"] { color: var(--fg); border-color: var(--accent-line); background: var(--accent-soft); }
  .route[aria-pressed="true"] .sw::after { transform: translateX(11px); background: var(--accent); }
  @media (max-width: 1000px) { .board { grid-template-columns: minmax(0, 1fr); } }
</style>
