<script lang="ts">
  import Knob from "./Knob.svelte";
  import { FX, type KnobDef } from "../lib/fx";
  import { api, throttle, errText } from "../lib/api";
  import { app, meters, ui, toast, removeInput } from "../lib/store.svelte";
  import type { BusId, FxSlot } from "../lib/types";

  const sel = $derived(ui.selected);
  const bus = $derived(sel.startsWith("bus:") ? (sel.slice(4) as BusId) : null);
  const strip = $derived(bus ? null : (app.settings!.audio.inputs.find((s) => s.id === sel) ?? null));
  const target = $derived(bus ? app.settings!.audio[bus] : strip);
  const gateOpen = $derived(strip ? (meters.strips[strip.id]?.gate ?? null) : null);

  let renaming = $state(false);
  let newName = $state("");
  let confirmRemove = $state(false);
  $effect(() => {
    void sel;
    renaming = false;
    confirmRemove = false;
  });

  const senders = new Map<string, (fx: FxSlot) => void>();
  function sender(slot: number) {
    const k = `${sel}:${slot}`;
    if (!senders.has(k)) {
      const id = sel;
      senders.set(
        k,
        throttle((fx: FxSlot) => {
          const p = id.startsWith("bus:") ? api.setBusFx(id.slice(4) as BusId, slot, fx) : api.setStripFx(id, slot, fx);
          p.catch((e) => toast(errText(e)));
        }),
      );
    }
    return senders.get(k)!;
  }

  function update(slot: number, patch: Partial<Record<string, unknown>>) {
    const fx = target!.chain[slot];
    Object.assign(fx, patch);
    sender(slot)({ ...fx });
  }

  async function rename() {
    if (!strip) return;
    try {
      await api.renameStrip(strip.id, newName);
      strip.name = newName.trim();
      renaming = false;
    } catch (e) {
      toast(errText(e));
    }
  }

  async function remove() {
    if (strip) await removeInput(strip.id);
  }

  const valueOf = (fx: FxSlot, key: string) => (fx as unknown as Record<string, number>)[key];
</script>

{#if target}
  <section class="rack panel" aria-label="Effetti">
    <div class="rack-head">
      {#if renaming}
        <form class="rename" onsubmit={(e) => { e.preventDefault(); rename(); }}>
          <input class="field" bind:value={newName} maxlength="24" aria-label="Nuovo nome del canale" />
          <button class="btn accent small" type="submit">Salva</button>
          <button class="btn small" type="button" onclick={() => (renaming = false)}>Annulla</button>
        </form>
      {:else}
        <h2>Effetti · <span>{target.name}</span></h2>
      {/if}
      <div class="actions">
        {#if strip && !renaming}
          <button class="btn small" onclick={() => { newName = strip.name; renaming = true; }}>Rinomina</button>
          {#if strip.source.type !== "soundboard"}
            {#if confirmRemove}
              <span class="dim">Togliere «{strip.name}»?</span>
              <button class="btn small mute" aria-pressed="true" onclick={remove}>Togli</button>
              <button class="btn small" onclick={() => (confirmRemove = false)}>No</button>
            {:else}
              <button class="btn small" onclick={() => (confirmRemove = true)}>Togli canale</button>
            {/if}
          {/if}
        {/if}
      </div>
    </div>
    <div class="chain">
      <span class="label io">{bus ? "MIX" : "IN"}</span>
      {#each target.chain as fx, i (i)}
        {@const d = FX[fx.kind]}
        <span class="arrow">→</span>
        <div class="pedal" class:off={!fx.on}>
          <div class="top">
            <b>{d.name}</b>
            <button class="power" aria-pressed={fx.on} aria-label="Attiva {d.name}" onclick={() => update(i, { on: !fx.on })}></button>
          </div>
          <div class="body">
            {#each d.controls as c}
              {#if c.type === "knob"}
                <Knob def={c as KnobDef} value={valueOf(fx, c.key)} onchange={(v) => update(i, { [c.key]: v })} />
              {:else if c.type === "grid"}
                <!-- Scegliere un preset accende anche l'effetto. -->
                <div class="grid" role="group" aria-label={d.name}>
                  {#each c.options as [val, lab]}
                    <button aria-pressed={(fx as unknown as Record<string, string>)[c.key] === val} onclick={() => update(i, { [c.key]: val, on: true })}>{lab}</button>
                  {/each}
                </div>
              {:else}
                <div class="seg">
                  {#each c.options as [val, lab]}
                    <button aria-pressed={(fx as unknown as Record<string, string>)[c.key] === val} onclick={() => update(i, { [c.key]: val })}>{lab}</button>
                  {/each}
                </div>
              {/if}
            {/each}
            {#if fx.kind === "gate" && fx.on}
              <div class="gatestate" class:open={gateOpen === true}><i></i><span class="label">{gateOpen ? "Aperto" : "Chiuso"}</span></div>
            {/if}
          </div>
          <div class="foot">{d.foot(fx)}</div>
        </div>
      {/each}
      <span class="arrow">→</span>
      <span class="label io">{bus ? "OUT" : "MIX"}</span>
    </div>
  </section>
{/if}

<style>
  .rack-head { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px 16px; align-items: center; margin-bottom: 12px; min-height: 30px; }
  h2 { margin: 0; font-family: var(--f-display); font-stretch: 110%; font-weight: 700; font-size: 16px; }
  h2 span { color: var(--accent); }
  .actions, .rename { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; font-size: 12.5px; }
  .chain { display: flex; gap: 8px; align-items: stretch; overflow-x: auto; padding-bottom: 4px; }
  .arrow, .io { align-self: center; color: var(--dim); font-family: var(--f-mono); flex: none; }
  .pedal { flex: 0 0 auto; min-width: 200px; background: var(--panel-2); border: 1px solid var(--line); border-radius: var(--r-box); display: grid; grid-template-rows: auto 1fr auto; transition: opacity 0.15s; }
  .pedal.off { opacity: 0.55; }
  .top { display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-bottom: 1px solid var(--line); }
  .top b { font-family: var(--f-display); font-weight: 700; font-size: 13px; flex: 1; }
  .power { width: 30px; height: 18px; border-radius: 9px; border: 1px solid var(--line-2); background: var(--well); position: relative; padding: 0; }
  .power::after { content: ""; position: absolute; top: 3px; left: 3px; width: 10px; height: 10px; border-radius: 50%; background: var(--dim); transition: transform 0.15s, background 0.15s; }
  .power[aria-pressed="true"]::after { transform: translateX(12px); background: var(--accent); box-shadow: 0 0 8px var(--accent); }
  .body { display: flex; gap: 14px; padding: 12px 12px 8px; align-items: flex-start; justify-content: center; flex-wrap: wrap; }
  .foot { padding: 0 12px 10px; font-size: 11.5px; color: var(--dim); line-height: 1.35; max-width: 260px; }
  .seg { display: grid; gap: 4px; min-width: 190px; }
  .grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; width: 100%; min-width: 300px; }
  .grid button { border: 1px solid var(--line); background: var(--well); border-radius: var(--r-ctl); padding: 6px 4px; font-size: 12px; color: var(--muted); }
  .grid button:hover { color: var(--fg); border-color: var(--line-2); }
  .grid button[aria-pressed="true"] { border-color: var(--accent); color: var(--fg); background: var(--accent-soft); }
  .seg button { border: 1px solid var(--line); background: var(--well); border-radius: var(--r-ctl); padding: 6px 9px; text-align: left; font-size: 12px; color: var(--muted); }
  .seg button[aria-pressed="true"] { border-color: var(--accent); color: var(--fg); background: var(--accent-soft); }
  .gatestate { display: grid; justify-items: center; gap: 4px; align-self: center; }
  .gatestate i { width: 12px; height: 12px; border-radius: 50%; background: var(--led-off); }
  .gatestate.open i { background: var(--ok); box-shadow: 0 0 10px var(--ok); }
</style>
