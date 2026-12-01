<script lang="ts">
  // Un'uscita di un canale: interruttore (ci va o no) e livello (quanto ci arriva).
  import { api, throttle, errText } from "../lib/api";
  import { fmtDb } from "../lib/fx";
  import { toast } from "../lib/store.svelte";
  import type { BusId, InputStrip } from "../lib/types";

  let { strip, bus }: { strip: InputStrip; bus: BusId } = $props();

  const label = $derived(bus === "monitor" ? "Cuffie" : "Mic virtuale");
  const on = $derived(bus === "monitor" ? strip.routes.monitor : strip.routes.virtual_mic);
  const key = $derived(bus === "monitor" ? ("monitor_db" as const) : ("virtual_mic_db" as const));
  // File di impostazioni vecchi non hanno `sends`.
  const level = $derived(strip.sends?.[key] ?? 0);

  function toggle() {
    if (bus === "monitor") strip.routes.monitor = !strip.routes.monitor;
    else strip.routes.virtual_mic = !strip.routes.virtual_mic;
    api.setStripRoutes(strip.id, { ...strip.routes }).catch((e) => toast(errText(e)));
  }

  const send = throttle((db: number) => api.setStripSend(strip.id, bus, db));
  function setLevel(db: number) {
    strip.sends ??= { monitor_db: 0, virtual_mic_db: 0 };
    strip.sends[key] = db;
    send(db);
  }
</script>

<div class="send" class:off={!on}>
  <button class="route" aria-pressed={on} onclick={toggle}><span>→ {label}</span><span class="sw"></span></button>
  <div class="lvl">
    <input
      type="range" min="-40" max="6" step="0.5" value={level}
      aria-label="Livello verso {label}"
      title="Doppio clic: 0 dB"
      oninput={(e) => setLevel(+e.currentTarget.value)}
      ondblclick={() => setLevel(0)}
    />
    <span class="mono">{level <= -40 ? "−∞" : fmtDb(level, level % 1 ? 1 : 0)}</span>
  </div>
</div>

<style>
  .send { display: grid; gap: 2px; }
  .route {
    display: flex; align-items: center; justify-content: space-between; gap: 6px; border: 1px solid var(--line); background: transparent;
    border-radius: var(--r-ctl); padding: 5px 8px; font-size: 12px; color: var(--muted); text-align: left;
  }
  .route .sw { width: 24px; height: 13px; border-radius: 7px; background: var(--led-off); position: relative; flex: none; transition: background 0.15s; }
  .route .sw::after {
    content: ""; position: absolute; top: 2px; left: 2px; width: 9px; height: 9px; border-radius: 50%; background: var(--dim);
    transition: transform 0.15s, background 0.15s;
  }
  .route[aria-pressed="true"] { color: var(--fg); border-color: var(--accent-line); background: var(--accent-soft); }
  .route[aria-pressed="true"] .sw { background: color-mix(in srgb, var(--accent) 35%, transparent); }
  .route[aria-pressed="true"] .sw::after { transform: translateX(11px); background: var(--accent); }
  .lvl { display: grid; grid-template-columns: 1fr 44px; align-items: center; gap: 6px; padding: 0 2px; }
  .lvl .mono { font-size: 10.5px; color: var(--muted); text-align: right; }
  .off .lvl { opacity: 0.35; }
  input[type="range"] { width: 100%; height: 14px; margin: 0; accent-color: var(--accent); cursor: pointer; }
</style>
