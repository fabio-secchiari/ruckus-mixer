<script lang="ts">
  // Scheda «Voce»: scegli il canale e combina tono, vocoder, colore e spazio.
  import Knob from "./Knob.svelte";
  import Keys from "./Keys.svelte";
  import { api, errText, throttle } from "../lib/api";
  import { FX, VOICE_GROUPS, voiceSummary, type KnobDef, type VoiceGroup } from "../lib/fx";
  import { app, meters, toast } from "../lib/store.svelte";
  import type { FxSlot, InputStrip } from "../lib/types";

  const inputs = $derived(app.settings!.audio.inputs);
  let stripId = $state("");
  const strip: InputStrip | undefined = $derived(inputs.find((s) => s.id === stripId) ?? inputs.find((s) => s.voice) ?? inputs[0]);
  const slotIndex = $derived(strip ? strip.chain.findIndex((f) => f.kind === "voice") : -1);
  const fx = $derived(slotIndex >= 0 ? (strip!.chain[slotIndex] as FxSlot & { kind: "voice" }) : null);
  const bindings = $derived(app.settings!.hotkeys.profiles.find((p) => p.id === app.settings!.hotkeys.active)?.bindings ?? {});
  const level = $derived(strip ? Math.max(...(meters.strips[strip.id]?.db ?? [-100, -100])) : -100);

  const send = throttle((id: string, slot: number, f: FxSlot) => api.setStripFx(id, slot, f).catch((e) => toast(errText(e))));
  function apply(patch: Record<string, unknown>) {
    if (!strip || !fx) return;
    Object.assign(fx, patch);
    send(strip.id, slotIndex, { ...fx });
  }

  function pick(group: VoiceGroup, id: string) {
    const g = VOICE_GROUPS.find((x) => x.key === group)!;
    const next = { ...fx, [group]: id } as Record<string, string>;
    // Acceso se almeno un gruppo ha un effetto.
    const any = VOICE_GROUPS.some((x) => next[x.key] !== x.none);
    apply({ [group]: id, on: any || id !== g.none });
  }

  function clearAll() {
    apply({ tone: "normale", vocoder: "nessuno", color: "nessuno", space: "nessuno", on: false });
  }

  // Per provare gli effetti: manda il canale anche alle cuffie.
  function toggleListen() {
    if (!strip) return;
    strip.routes.monitor = !strip.routes.monitor;
    api.setStripRoutes(strip.id, { ...strip.routes });
  }

  const mixDef: KnobDef = FX.voice.controls[0] as KnobDef;
  const pitchDef: KnobDef = { type: "knob", key: "pitch", label: "Tono", min: -12, max: 12, step: 0.5, unit: "st", def: 0 };
  const val = (g: VoiceGroup) => (fx ? (fx as unknown as Record<string, string>)[g] : "");
</script>

<div class="voice">
  <section class="panel top" aria-label="Canale">
    <div class="channels" role="group" aria-label="Canale a cui applicare gli effetti">
      {#each inputs as s (s.id)}
        <button aria-pressed={strip?.id === s.id} onclick={() => (stripId = s.id)}>{s.name}</button>
      {/each}
    </div>
    {#if strip && fx}
      <div class="state">
        <span class="led" class:on={fx.on}></span>
        <span class="summary">{fx.on ? voiceSummary(fx) : "Effetti spenti"}</span>
      </div>
      <div class="meter" aria-hidden="true"><i style:width="{Math.max(0, Math.min(1, (level + 60) / 60)) * 100}%"></i></div>
      <div class="actions">
        <button class="btn" aria-pressed={strip.routes.monitor} class:accent={strip.routes.monitor} onclick={toggleListen}>
          {strip.routes.monitor ? "Ti senti in cuffia" : "Ascoltati in cuffia"}
        </button>
        <button class="btn" onclick={clearAll}>Togli tutto</button>
      </div>
    {/if}
  </section>

  {#if fx && strip}
    <div class="groups">
      {#each VOICE_GROUPS as g (g.key)}
        <section class="panel group" class:wide={g.options.length > 6} aria-label={g.label}>
          <span class="label">{g.label}</span>
          {#if g.key === "vocoder"}<small class="hint">Canzoni: dì le parole, ogni sillaba prende la nota successiva. Dopo una pausa si riparte da capo.</small>{/if}
          <div class="tiles">
            {#each g.options as o (o.id)}
              {@const action = `voice:${g.key}:${o.id}`}
              <button class="tile" class:none={o.id === g.none} aria-pressed={val(g.key) === o.id} onclick={() => pick(g.key, o.id)}>
                <b>{o.label}</b>
                {#if o.note}<small>{o.note}</small>{/if}
                {#if o.id !== g.none && bindings[action]}<span class="keys"><Keys combo={bindings[action]} /></span>{/if}
              </button>
            {/each}
          </div>
        </section>
      {/each}
      <section class="panel group knobs" aria-label="Regolazioni">
        <span class="label">Regolazioni</span>
        <div class="knobrow">
          <Knob def={mixDef} value={fx.mix} onchange={(v) => apply({ mix: v })} />
          <Knob def={pitchDef} value={fx.pitch} onchange={(v) => apply({ pitch: v })} />
        </div>
        <p>Mix: quanto della voce originale resta. Tono: vale per «Solo tono». Le scorciatoie si assegnano nella scheda Scorciatoie, gruppo Voce; valgono per i microfoni.</p>
      </section>
    </div>
  {:else}
    <p class="dim">Questo canale non ha l'effetto Voce.</p>
  {/if}
</div>

<style>
  .voice { display: grid; gap: 14px; }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 18px; }
  .channels { display: flex; flex-wrap: wrap; gap: 2px; background: var(--well); border-radius: var(--r-box); padding: 3px; }
  .channels button { border: 0; background: transparent; padding: 7px 14px; border-radius: var(--r-ctl); font-size: 13px; color: var(--muted); }
  .channels button[aria-pressed="true"] { background: var(--panel-2); color: var(--fg); box-shadow: inset 0 0 0 1px var(--line-2); }
  .state { display: flex; align-items: center; gap: 8px; min-width: 0; flex: 1 1 200px; }
  .led { width: 10px; height: 10px; border-radius: 50%; background: var(--led-off); flex: none; }
  .led.on { background: var(--accent); box-shadow: 0 0 10px var(--accent); }
  .summary { font-family: var(--f-display); font-weight: 700; font-size: 16px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meter { width: 160px; height: 6px; border-radius: 3px; overflow: hidden; background: var(--led-off); }
  .meter i { display: block; height: 100%; background: var(--ok); }
  .actions { display: flex; gap: 6px; }
  .groups { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 14px; align-items: start; }
  .group { display: grid; gap: 10px; }
  /* Il vocoder ha molte canzoni: su schermi larghi prende due colonne, così la scheda non scorre. */
  @media (min-width: 900px) { .group.wide { grid-column: span 2; } }
  .hint { color: var(--muted); font-size: 11.5px; line-height: 1.35; margin-top: -4px; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(118px, 1fr)); gap: 6px; }
  .tile {
    position: relative; display: grid; gap: 3px; align-content: start; text-align: left; min-height: 64px; padding: 9px 10px;
    border: 1px solid var(--line); background: var(--panel-2); border-radius: var(--r-box); color: var(--fg);
  }
  .tile b { font-size: 13.5px; font-weight: 600; }
  .tile small { font-size: 11.5px; color: var(--dim); line-height: 1.3; }
  .tile.none b { color: var(--muted); font-weight: 500; }
  .tile:hover { border-color: var(--line-2); }
  .tile[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-soft); box-shadow: inset 0 0 0 1px var(--accent); }
  .tile[aria-pressed="true"].none { border-color: var(--line-2); background: var(--well); box-shadow: none; }
  .keys { margin-top: 4px; }
  .knobrow { display: flex; gap: 22px; }
  .knobs p { margin: 0; font-size: 12px; color: var(--muted); }
</style>
