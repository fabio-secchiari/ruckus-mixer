<script lang="ts">
  import { DB_MIN, DB_MAX, pos } from "./scale";
  import { fmtDb } from "../lib/fx";

  let { value, label, onchange }: { value: number; label: string; onchange: (db: number) => void } = $props();

  let el: HTMLDivElement;
  const clamp = (v: number) => Math.max(DB_MIN, Math.min(DB_MAX, Math.round(v * 2) / 2));

  function fromY(y: number) {
    const r = el.getBoundingClientRect();
    onchange(clamp(DB_MIN + (1 - (y - r.top) / r.height) * (DB_MAX - DB_MIN)));
  }
  function down(e: PointerEvent) {
    el.setPointerCapture(e.pointerId);
    fromY(e.clientY);
  }
  function move(e: PointerEvent) {
    if (el.hasPointerCapture(e.pointerId)) fromY(e.clientY);
  }
  function key(e: KeyboardEvent) {
    const d = ({ ArrowUp: 0.5, ArrowDown: -0.5, PageUp: 6, PageDown: -6 } as Record<string, number>)[e.key];
    if (d) {
      e.preventDefault();
      onchange(clamp(value + d));
    } else if (e.key === "Home") onchange(0);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    onchange(clamp(value + (e.deltaY < 0 ? 1 : -1)));
  }
</script>

<div
  bind:this={el}
  class="fader"
  role="slider"
  tabindex="0"
  aria-label={label}
  aria-valuemin={DB_MIN}
  aria-valuemax={DB_MAX}
  aria-valuenow={value}
  aria-valuetext={fmtDb(value) + " dB"}
  onpointerdown={down}
  onpointermove={move}
  ondblclick={() => onchange(0)}
  onkeydown={key}
  onwheel={wheel}
>
  <div class="zero" style:bottom="{pos(0) * 100}%"></div>
  <div class="cap" style:bottom="{pos(value) * 100}%"></div>
</div>

<style>
  .fader { position: relative; width: 100%; height: 100%; touch-action: none; cursor: ns-resize; }
  .fader::before {
    content: ""; position: absolute; left: 50%; top: 0; bottom: 0; width: 4px; margin-left: -2px;
    background: color-mix(in srgb, var(--well) 70%, #000); border-radius: 2px; box-shadow: inset 0 0 0 1px var(--line);
  }
  .zero { position: absolute; left: 18%; right: 18%; height: 1px; background: var(--line-2); }
  .cap {
    position: absolute; left: 50%; width: 40px; height: 24px; margin-left: -20px; margin-bottom: -12px;
    border-radius: var(--r-ctl); background: linear-gradient(var(--cap-top), var(--cap-bottom)); border: 1px solid var(--cap-border);
    box-shadow: 0 3px 6px var(--shadow);
  }
  .cap::after {
    content: ""; position: absolute; left: 6px; right: 6px; top: 50%; height: 2px; margin-top: -1px;
    background: var(--accent); border-radius: 1px;
  }
  .fader:focus-visible { outline-offset: -2px; }
</style>
