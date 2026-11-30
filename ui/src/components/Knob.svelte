<script lang="ts">
  import { fmtDb, fmtNum, type KnobDef } from "../lib/fx";

  let { def, value, onchange }: { def: KnobDef; value: number; onchange: (v: number) => void } = $props();

  let el: HTMLDivElement;
  let startY = 0, startV = 0;

  const set = (v: number) => {
    const s = Math.round(Math.max(def.min, Math.min(def.max, v)) / def.step) * def.step;
    onchange(+s.toFixed(2));
  };

  function arc(a0: number, a1: number, r = 19) {
    const p = (a: number) => [24 + r * Math.cos(((a - 90) * Math.PI) / 180), 24 + r * Math.sin(((a - 90) * Math.PI) / 180)];
    const [x0, y0] = p(a0), [x1, y1] = p(a1);
    return `M${x0.toFixed(2)} ${y0.toFixed(2)} A${r} ${r} 0 ${Math.abs(a1 - a0) > 180 ? 1 : 0} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  }

  const t = $derived((value - def.min) / (def.max - def.min));
  const angle = $derived(-135 + t * 270);
  const bipolar = $derived(def.min < 0 && def.max > 0);
  const from = $derived(bipolar ? -135 + (-def.min / (def.max - def.min)) * 270 : -135);
  const span = $derived(angle < from ? [angle, from] : [from, angle]);
  const text = $derived(def.unit === "dB" && bipolar ? fmtDb(value, value % 1 ? 1 : 0) : fmtNum(value));
</script>

<div
  bind:this={el}
  class="knob"
  role="slider"
  tabindex="0"
  aria-label={def.label}
  aria-valuemin={def.min}
  aria-valuemax={def.max}
  aria-valuenow={value}
  onpointerdown={(e) => { el.setPointerCapture(e.pointerId); startY = e.clientY; startV = value; }}
  onpointermove={(e) => { if (el.hasPointerCapture(e.pointerId)) set(startV + ((startY - e.clientY) / 140) * (def.max - def.min)); }}
  ondblclick={() => set(def.def)}
  onwheel={(e) => { e.preventDefault(); set(value + (e.deltaY < 0 ? 1 : -1) * def.step); }}
  onkeydown={(e) => {
    const d = ({ ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 } as Record<string, number>)[e.key];
    if (d) { e.preventDefault(); set(value + d * def.step * (e.shiftKey ? 5 : 1)); }
  }}
>
  <svg width="48" height="48" viewBox="0 0 48 48" aria-hidden="true">
    <path d={arc(-135, 135)} fill="none" style="stroke: var(--line)" stroke-width="3.5" stroke-linecap="round" />
    {#if Math.abs(span[1] - span[0]) > 0.5}
      <path d={arc(span[0], span[1])} fill="none" style="stroke: var(--accent)" stroke-width="3.5" stroke-linecap="round" />
    {/if}
    <circle cx="24" cy="24" r="13" style="fill: var(--knob); stroke: var(--knob-border)" />
    <line
      x1="24" y1="24"
      x2={24 + 10 * Math.cos(((angle - 90) * Math.PI) / 180)}
      y2={24 + 10 * Math.sin(((angle - 90) * Math.PI) / 180)}
      style="stroke: var(--fg)" stroke-width="2" stroke-linecap="round"
    />
  </svg>
  <span class="v mono">{text} {def.unit}</span>
  <span class="k">{def.label}</span>
</div>

<style>
  .knob { display: grid; justify-items: center; gap: 2px; touch-action: none; cursor: ns-resize; }
  .knob svg { display: block; }
  .v { font-size: 11px; color: var(--fg); }
  .k {
    font-family: var(--f-display); font-stretch: 112%; font-weight: 700; font-size: 9.5px;
    letter-spacing: 0.1em; text-transform: uppercase; color: var(--muted);
  }
</style>
