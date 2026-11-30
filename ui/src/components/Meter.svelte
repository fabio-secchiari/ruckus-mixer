<script lang="ts">
  // Meter a LED stereo. Riceve i picchi (dBFS) circa 30 volte al secondo e li fa scendere piano.
  import { DB_MIN, DB_MAX } from "./scale";
  import { cssColor, themeVersion } from "../lib/theme";

  let { db, threshold = null }: { db: [number, number]; threshold?: number | null } = $props();

  let canvas: HTMLCanvasElement;
  const level: [number, number] = [-100, -100];
  const peak: [number, number] = [-100, -100];
  const peakT = [0, 0];

  let colors = { ok: "", warn: "", hot: "", off: "", accent: "" };
  let colorsFor = -1;

  function draw() {
    if (colorsFor !== themeVersion()) {
      colors = { ok: cssColor("--ok"), warn: cssColor("--warn"), hot: cssColor("--hot"), off: cssColor("--led-off"), accent: cssColor("--accent") };
      colorsFor = themeVersion();
    }
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (!w || !h) return;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const N = 40, seg = h / N, bw = (w - 3) / 2, now = performance.now();
    for (let ch = 0; ch < 2; ch++) {
      const t = db[ch];
      level[ch] = t > level[ch] ? t : Math.max(t, level[ch] - 1.8);
      if (level[ch] > peak[ch]) { peak[ch] = level[ch]; peakT[ch] = now; }
      else if (now - peakT[ch] > 900) peak[ch] = Math.max(-100, peak[ch] - 1);
      const x = ch * (bw + 3);
      for (let i = 0; i < N; i++) {
        const d = DB_MIN + ((i + 0.5) / N) * (DB_MAX - DB_MIN);
        const lit = level[ch] >= d;
        const pk = peak[ch] > DB_MIN && Math.abs(peak[ch] - d) < (DB_MAX - DB_MIN) / N / 2;
        g.fillStyle = lit || pk ? (d > -3 ? colors.hot : d > -12 ? colors.warn : colors.ok) : colors.off;
        g.fillRect(x, h - (i + 1) * seg + 1, bw, seg - 1.5);
      }
    }
    if (threshold !== null) {
      const y = h - ((threshold - DB_MIN) / (DB_MAX - DB_MIN)) * h;
      g.fillStyle = colors.accent;
      g.fillRect(0, y - 1, w, 2);
    }
  }

  $effect(() => {
    // dipendenze: db e threshold
    void db[0]; void db[1]; void threshold;
    draw();
  });
</script>

<canvas bind:this={canvas} class="meter" aria-hidden="true"></canvas>

<style>
  .meter { width: 22px; height: 100%; display: block; }
</style>
