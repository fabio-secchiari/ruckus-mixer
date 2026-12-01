<script lang="ts">
  import Fader from "./Fader.svelte";
  import Meter from "./Meter.svelte";
  import RouteSend from "./RouteSend.svelte";
  import { pos } from "./scale";
  import { FX, fmtDb } from "../lib/fx";
  import { autoLabel, micShort, systemDefault } from "../lib/platform";
  import { api, throttle, errText } from "../lib/api";
  import { app, meters, ui, toast, refreshApps, busKey, removeInput } from "../lib/store.svelte";
  import type { BusId, InputStrip, OutputBus } from "../lib/types";

  type Props = { strip: InputStrip; bus?: undefined } | { bus: BusId; strip?: undefined };
  let props: Props = $props();

  const isIn = $derived(!!props.strip);
  const removable = $derived(!!props.strip && props.strip.source.type !== "soundboard");
  let confirmRemove = $state(false);
  const data: InputStrip | OutputBus = $derived(props.strip ?? app.settings!.audio[props.bus!]);
  const key = $derived(props.strip ? props.strip.id : busKey(props.bus!));
  const level = $derived(
    props.strip ? (meters.strips[props.strip.id]?.db ?? [-100, -100]) : props.bus === "monitor" ? meters.monitor : meters.virtual,
  );
  const gate = $derived(data.chain.find((c) => c.kind === "gate" && c.on));
  const threshold = $derived(gate && gate.kind === "gate" ? gate.threshold_db + data.gain_db : null);

  const sendGain = throttle((v: number) => (props.strip ? api.setStripGain(props.strip.id, v) : api.setBusGain(props.bus!, v)));
  function setGain(v: number) {
    data.gain_db = v;
    sendGain(v);
  }
  function setMute() {
    data.mute = !data.mute;
    (props.strip ? api.setStripMute(props.strip.id, data.mute) : api.setBusMute(props.bus!, data.mute)).catch((e) => toast(errText(e)));
  }

  // --- sorgente -----------------------------------------------------------
  const sourceValue = $derived.by(() => {
    if (!props.strip) return props.bus === "monitor" ? (app.settings!.audio.monitor.device ?? "") : (app.settings!.audio.virtual_mic.device ?? "");
    const src = props.strip.source;
    if (src.type === "device" || src.type === "loopback") return src.device ?? "";
    if (src.type === "app") return src.exe ?? "";
    return "";
  });

  async function changeSource(v: string) {
    try {
      if (!props.strip) {
        await api.setBusDevice(props.bus!, v || null);
        app.settings!.audio[props.bus!].device = v || null;
        return;
      }
      const s = props.strip;
      const t = s.source.type;
      const source =
        t === "device" ? { type: "device" as const, device: v || null }
        : t === "loopback" ? { type: "loopback" as const, device: v || null }
        : { type: "app" as const, exe: v || null };
      s.source = source;
      await api.setStripSource(s.id, source);
    } catch (e) {
      toast(errText(e));
    }
  }

  const kindLabel = $derived(
    !props.strip ? "Uscita"
    : props.strip.source.type === "app" ? "App"
    : props.strip.source.type === "loopback" ? "Audio di sistema"
    : props.strip.source.type === "soundboard" ? "Soundboard"
    : "Ingresso",
  );
  const note = $derived(
    props.bus === "virtual_mic" ? `In Discord e nei giochi: «${micShort()}».`
    : props.bus === "monitor" ? "Quello che senti tu."
    : props.strip?.source.type === "app" ? "Solo il suono di quel programma."
    : props.strip?.source.type === "soundboard" ? "I tuoi suoni, a volume uniforme."
    : props.strip?.source.type === "loopback" ? "Tutto quello che esce dal dispositivo."
    : "Pulito da rumore e gate.",
  );
</script>

<div
  class="strip"
  class:sel={ui.selected === key}
  role="group"
  aria-label={data.name}
  onpointerdown={(e) => { if (!(e.target as HTMLElement).closest("select,button,.fader")) ui.selected = key; }}
>
  <div class="title">
    <span class="label">{kindLabel}</span>
    <h3 title={data.name}>{data.name}</h3>
    {#if removable}
      {#if confirmRemove}
        <div class="confirm" role="alertdialog" aria-label="Conferma rimozione">
          <span>Togliere «{data.name}»?</span>
          <button class="btn small mute" aria-pressed="true" onclick={() => removeInput(props.strip!.id)}>Togli</button>
          <button class="btn small" onclick={() => (confirmRemove = false)}>No</button>
        </div>
      {:else}
        <button class="x" title="Togli questo ingresso" aria-label="Togli l'ingresso {data.name}" onclick={() => (confirmRemove = true)}>×</button>
      {/if}
    {/if}
  </div>
  <div class="source">
    {#if props.strip?.source.type === "soundboard"}
      <span class="src mono" title={app.library.root ?? ""}>{app.library.sounds.length} suoni</span>
    {:else if props.strip?.source.type === "app"}
      <select class="dev" aria-label="Programma da catturare" value={sourceValue} onfocus={refreshApps} onchange={(e) => changeSource(e.currentTarget.value)}>
        <option value="">Scegli un programma…</option>
        {#each app.apps as a (a.exe)}<option value={a.exe}>{a.exe}</option>{/each}
        {#if sourceValue && !app.apps.some((a) => a.exe === sourceValue)}
          <option value={sourceValue}>{sourceValue} (non in esecuzione)</option>
        {/if}
      </select>
    {:else}
      {@const list = props.strip?.source.type === "device" ? app.devices.inputs : app.devices.outputs}
      <select class="dev" aria-label="Dispositivo di {data.name}" value={sourceValue} onchange={(e) => changeSource(e.currentTarget.value)}>
        <option value="">{props.bus === "virtual_mic" ? autoLabel() : systemDefault()}</option>
        {#each list as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
      </select>
    {/if}
  </div>
  <span class="note">{note}</span>

  <div class="fxchips">
    {#each data.chain as fx}
      <span class="fxchip" class:on={fx.on}><i></i>{FX[fx.kind].short}</span>
    {/each}
  </div>

  <div class="channel">
    <Meter db={level} {threshold} />
    <div class="scale" aria-hidden="true">
      {#each [6, 0, -12, -24, -40, -60] as d}
        <span style:bottom="{pos(d) * 100}%">{d > 0 ? "+" + d : d === 0 ? "0" : "−" + -d}</span>
      {/each}
    </div>
    <Fader value={data.gain_db} label="Volume {data.name}" onchange={setGain} />
  </div>

  <div class="readout"><span class="label">Volume</span><span class="mono">{fmtDb(data.gain_db)} dB</span></div>

  <div class="routes">
    {#if props.strip}
      <RouteSend strip={props.strip} bus="monitor" />
      <RouteSend strip={props.strip} bus="virtual_mic" />
    {:else}
      <span class="final">{props.bus === "monitor" ? "Arriva alle tue cuffie" : "Arriva a Discord e ai giochi"}</span>
    {/if}
  </div>
  <button class="btn mute" aria-pressed={data.mute} onclick={setMute}>Mute</button>
</div>

<style>
  /* Ogni canale occupa 8 righe della griglia del mixer (subgrid): così tutte le righe sono allineate tra i canali. */
  .strip {
    grid-row: 2 / span 8; display: grid; grid-template-rows: subgrid; row-gap: 8px;
    background: var(--panel-2); border: 1px solid var(--line); border-radius: var(--r-box);
    padding: 10px; min-width: 0; transition: border-color 0.15s;
  }
  .strip.sel { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent) inset; }
  .title { display: grid; gap: 2px; min-width: 0; position: relative; }
  .x {
    position: absolute; top: -4px; right: -4px; width: 22px; height: 22px; border: 1px solid transparent; border-radius: var(--r-ctl);
    background: transparent; color: var(--dim); font-size: 16px; line-height: 1; padding: 0;
  }
  .x:hover { color: var(--hot); border-color: color-mix(in srgb, var(--hot) 40%, transparent); background: var(--hot-soft); }
  .confirm {
    position: absolute; inset: -4px; z-index: 2; display: flex; flex-wrap: wrap; align-items: center; gap: 4px; padding: 4px;
    background: var(--panel-2); border: 1px solid color-mix(in srgb, var(--hot) 45%, transparent); border-radius: var(--r-ctl); font-size: 11.5px;
  }
  .confirm span { flex: 1 0 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  h3 { margin: 0; padding-right: 20px; font-family: var(--f-display); font-weight: 700; font-size: 16px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .source { min-width: 0; }
  .dev, .src {
    display: block; width: 100%; height: 28px; background: var(--well); border: 1px solid var(--line); border-radius: var(--r-ctl); font-size: 11.5px;
    color: var(--muted); padding: 4px 6px; text-overflow: ellipsis; overflow: hidden; white-space: nowrap; line-height: 18px;
  }
  .dev option { background: var(--panel); color: var(--fg); }
  .note {
    font-size: 11px; color: var(--dim); line-height: 1.35; min-height: 2.7em;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
  }
  .fxchips { display: flex; flex-wrap: nowrap; gap: 3px; overflow: hidden; }
  .fxchip {
    display: inline-flex; align-items: center; gap: 4px; border: 1px solid var(--line); background: var(--well); border-radius: var(--r-ctl);
    padding: 2px 4px; font-family: var(--f-display); font-stretch: 100%; font-weight: 700; font-size: 9.5px; letter-spacing: 0.04em; flex: none; color: var(--dim);
  }
  .fxchip i { width: 5px; height: 5px; border-radius: 50%; background: var(--led-off); }
  .fxchip.on { color: var(--fg); }
  .fxchip.on i { background: var(--accent); box-shadow: 0 0 6px var(--accent); }
  .channel { display: grid; grid-template-columns: auto auto 1fr; gap: 6px; height: 190px; background: var(--well); border-radius: var(--r-ctl); padding: 10px 8px; }
  .scale { position: relative; width: 22px; font-family: var(--f-mono); font-size: 9px; color: var(--dim); }
  .scale span { position: absolute; right: 0; transform: translateY(50%); }
  .readout { display: flex; justify-content: space-between; align-items: baseline; }
  .readout .mono { font-size: 13px; }
  .routes { display: grid; gap: 6px; align-content: start; }
  .final { font-size: 11.5px; color: var(--dim); border: 1px dashed var(--line); border-radius: var(--r-ctl); padding: 6px 8px; text-align: center; }
</style>
