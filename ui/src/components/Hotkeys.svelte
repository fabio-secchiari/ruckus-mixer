<script lang="ts">
  import Keys from "./Keys.svelte";
  import { api, errText } from "../lib/api";
  import { app, ui, toast } from "../lib/store.svelte";
  import { actionLabel, startRecording, stopRecording } from "../lib/record";
  import { keyName, sortCombo } from "../lib/keys";
  import { VOICE_GROUPS } from "../lib/fx";
  import type { HotkeyOptions } from "../lib/types";

  const hk = $derived(app.settings!.hotkeys);
  const profile = $derived(hk.profiles.find((p) => p.id === hk.active) ?? hk.profiles[0]);
  const GENERAL = ["stop_all", "mute_mic", "listen_mic", "toggle_compact", "next_profile", "show_window"];
  const VOICE_ACTIONS = [
    "voice:off",
    ...VOICE_GROUPS.flatMap((g) => g.options.filter((o) => o.id !== g.none).map((o) => `voice:${g.key}:${o.id}`)),
  ];
  const SUBS: Record<string, string> = {
    mute_mic: "on/off, anche dal menu della tray",
    listen_mic: "senti la tua voce con gli effetti nelle cuffie; ripremi per smettere",
    toggle_compact: "una finestrella con i pad sopra le altre",
    next_profile: "passa al profilo di scorciatoie successivo",
  };
  const groups = $derived.by(() => {
    const byCat = new Map<string, { action: string; name: string }[]>();
    for (const s of app.library.sounds) {
      if (!byCat.has(s.category)) byCat.set(s.category, []);
      byCat.get(s.category)!.push({ action: "sound:" + s.id, name: s.name });
    }
    return [...byCat.entries()];
  });

  let renaming = $state(false);
  let newName = $state("");
  let confirmDelete = $state(false);

  // Tasti premuti ora: dall'hook globale se c'è (anche con altre finestre in primo piano), altrimenti dalla finestra.
  let localDown = $state<string[]>([]);
  const down = $derived(app.hotkeysGlobal ? ui.keysDown : localDown);
  $effect(() => {
    ui.keysDown = [];
    api.setKeyMonitor(true).catch(() => {});
    const kd = (e: KeyboardEvent) => { if (!localDown.includes(e.code)) localDown = [...localDown, e.code]; };
    const ku = (e: KeyboardEvent) => (localDown = localDown.filter((c) => c !== e.code));
    const blur = () => (localDown = []);
    window.addEventListener("keydown", kd);
    window.addEventListener("keyup", ku);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", kd);
      window.removeEventListener("keyup", ku);
      window.removeEventListener("blur", blur);
      api.setKeyMonitor(false).catch(() => {});
      stopRecording();
    };
  });

  function setOpt(patch: Partial<HotkeyOptions>) {
    const o = { ...hk.options, ...patch };
    hk.options = o;
    api.setHotkeyOptions(o);
  }

  async function addProfile() {
    await api.addProfile("", true);
    toast("Nuovo profilo creato come copia di quello attivo");
  }

  async function saveName() {
    await api.renameProfile(profile.id, newName);
    renaming = false;
  }

  async function del() {
    try {
      await api.deleteProfile(profile.id);
    } catch (e) {
      toast(errText(e));
    }
    confirmDelete = false;
  }

  const hit = (action: string) => ui.lastHit.action === action && performance.now() - ui.lastHit.t < 700;
</script>

{#snippet row(action: string, name: string, sub?: string)}
  <tr class:hit={hit(action)}>
    <td><div class="act">{name}</div>{#if sub}<div class="sub">{sub}</div>{/if}</td>
    <td>
      {#if ui.recording === action}
        <span class="rec-on">premi la combinazione… (Esc annulla)</span>
      {:else}
        <Keys combo={profile.bindings[action]} />
      {/if}
    </td>
    <td class="btns">
      {#if ui.recording === action}
        <button class="rec on" onclick={stopRecording}>Annulla</button>
      {:else}
        <button class="rec" onclick={() => startRecording(action)}>Cambia</button>
        {#if profile.bindings[action]}<button class="rec" onclick={() => api.setBinding(action, null)}>Togli</button>{/if}
      {/if}
    </td>
  </tr>
{/snippet}

<div class="keys">
  <section class="panel main" aria-label="Scorciatoie">
    <div class="profiles">
      {#each hk.profiles as p (p.id)}
        <button class="profile" aria-pressed={p.id === profile.id} onclick={() => api.setActiveProfile(p.id)}>
          <b>{p.name}</b><small>{Object.keys(p.bindings).length} scorciatoie</small>
        </button>
      {/each}
      <button class="profile" onclick={addProfile}><b>+ Nuovo</b><small>copia di quello attivo</small></button>
    </div>
    <div class="profile-actions">
      {#if renaming}
        <form onsubmit={(e) => { e.preventDefault(); saveName(); }}>
          <input class="field" bind:value={newName} maxlength="32" aria-label="Nome del profilo" />
          <button class="btn accent small" type="submit">Salva</button>
          <button class="btn small" type="button" onclick={() => (renaming = false)}>Annulla</button>
        </form>
      {:else}
        <button class="btn small" onclick={() => { newName = profile.name; renaming = true; }}>Rinomina profilo</button>
        {#if hk.profiles.length > 1}
          {#if confirmDelete}
            <span class="dim">Eliminare «{profile.name}»?</span>
            <button class="btn small mute" aria-pressed="true" onclick={del}>Elimina</button>
            <button class="btn small" onclick={() => (confirmDelete = false)}>No</button>
          {:else}
            <button class="btn small" onclick={() => (confirmDelete = true)}>Elimina profilo</button>
          {/if}
        {/if}
      {/if}
    </div>
    <div class="tablewrap">
      <table>
        <thead><tr><th>Azione</th><th>Scorciatoia</th><th></th></tr></thead>
        <tbody>
          <tr class="group"><td colspan="3">Generali</td></tr>
          {#each GENERAL as a}{@render row(a, actionLabel(a), SUBS[a])}{/each}
          <tr class="group"><td colspan="3">Voce</td></tr>
          {#each VOICE_ACTIONS as a}{@render row(a, actionLabel(a), a === "voice:off" ? undefined : "ripremi per spegnere")}{/each}
          {#each groups as [cat, items]}
            <tr class="group"><td colspan="3">Suoni · {cat}</td></tr>
            {#each items as it}{@render row(it.action, it.name)}{/each}
          {/each}
        </tbody>
      </table>
    </div>
  </section>

  <aside class="side">
    <section class="panel card" aria-label="Tasti premuti">
      <span class="label">Tasti premuti ora</span>
      <div class="pressed">
        {#if down.length}
          {#each sortCombo(down) as k, i}{#if i}<span class="plus">+</span>{/if}<kbd>{keyName(k)}</kbd>{/each}
        {:else}<span class="dim mono">premi qualcosa…</span>{/if}
      </div>
      <p>Distingue destra e sinistra per Ctrl, Alt, Shift e Win, e i numeri del tastierino da quelli sopra le lettere.</p>
      {#if !app.hotkeysGlobal}<p class="warn">{app.hotkeysNote ?? "Scorciatoie globali non attive: funzionano solo con la finestra di Ruckus in primo piano."}</p>{/if}
    </section>
    <section class="panel card" aria-label="Comportamento">
      <span class="label">Comportamento</span>
      <div>
        <div class="opt"><div><b>Scorciatoie attive</b><span class="sub">Anche in gioco, a schermo intero</span></div>
          <button class="toggle" aria-label="Scorciatoie attive" aria-pressed={hk.options.enabled} onclick={() => setOpt({ enabled: !hk.options.enabled })}></button></div>
        {#if app.hotkeysCanBlock}
        <div class="opt"><div><b>Non passare il tasto al gioco</b><span class="sub">Il tasto finale della scorciatoia arriva solo a Ruckus</span></div>
          <button class="toggle" aria-label="Non passare il tasto al gioco" aria-pressed={hk.options.swallow} onclick={() => setOpt({ swallow: !hk.options.swallow })}></button></div>
        {/if}
        <div class="opt"><div><b>Modo</b><span class="sub">Sequenza: premi e rilasci Ctrl dx, poi il numero entro {(hk.options.sequence_timeout_ms / 1000).toString().replace(".", ",")} s</span></div>
          <div class="segsmall">
            <button aria-pressed={hk.options.mode === "chord"} onclick={() => setOpt({ mode: "chord" })}>Accordo</button>
            <button aria-pressed={hk.options.mode === "sequence"} onclick={() => setOpt({ mode: "sequence" })}>Sequenza</button>
          </div></div>
      </div>
    </section>
  </aside>
</div>

<style>
  .keys { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: 14px; align-items: start; }
  .main { display: grid; gap: 12px; }
  .profiles { display: flex; flex-wrap: wrap; gap: 6px; }
  .profile { border: 1px solid var(--line); background: var(--panel-2); border-radius: var(--r-ctl); padding: 7px 12px; text-align: left; display: grid; gap: 1px; }
  .profile b { font-size: 13px; font-weight: 600; }
  .profile small { font-size: 11px; color: var(--dim); }
  .profile[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-soft); }
  .profile-actions, .profile-actions form { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; font-size: 12.5px; }
  .tablewrap { overflow: auto; border: 1px solid var(--line); border-radius: var(--r-box); max-height: calc(100vh - 260px); }
  table { width: 100%; border-collapse: collapse; min-width: 520px; }
  th, td { text-align: left; padding: 8px 12px; border-bottom: 1px solid var(--line); font-size: 13px; }
  th { position: sticky; top: 0; background: var(--panel-2); z-index: 1; font-family: var(--f-display); font-stretch: 112%; font-weight: 700; font-size: 10.5px; letter-spacing: 0.1em; text-transform: uppercase; color: var(--muted); }
  tr:last-child td { border-bottom: 0; }
  tr.group td { background: var(--well); font-family: var(--f-display); font-stretch: 112%; font-weight: 700; font-size: 10.5px; letter-spacing: 0.1em; text-transform: uppercase; color: var(--dim); padding: 6px 12px; }
  tr.hit td { animation: hit 0.7s; }
  @keyframes hit { 0% { background: color-mix(in srgb, var(--accent) 28%, transparent); } 100% { background: transparent; } }
  .act { font-weight: 500; }
  .sub { font-size: 11.5px; color: var(--dim); }
  .btns { text-align: right; white-space: nowrap; }
  .rec { border: 1px solid var(--line); background: var(--well); border-radius: var(--r-ctl); padding: 4px 10px; font-size: 12px; color: var(--muted); margin-left: 4px; }
  .rec:hover { color: var(--fg); border-color: var(--line-2); }
  .rec.on { border-color: var(--accent); color: var(--accent); }
  .rec-on { color: var(--accent); font-size: 12px; animation: pulse 1s infinite; }
  @keyframes pulse { 50% { opacity: 0.55; } }
  .side { display: grid; gap: 14px; align-content: start; }
  .card { display: grid; gap: 10px; }
  .card p { margin: 0; font-size: 12.5px; color: var(--muted); }
  .card p.warn { color: var(--warn); }
  .pressed { min-height: 34px; display: flex; flex-wrap: wrap; align-items: center; gap: 4px; padding: 6px 10px; background: var(--well); border: 1px solid var(--line); border-radius: var(--r-ctl); }
  .plus { color: var(--dim); font-size: 11px; }
  @media (max-width: 1000px) { .keys { grid-template-columns: minmax(0, 1fr); } }
</style>
