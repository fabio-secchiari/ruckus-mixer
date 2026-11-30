<script lang="ts">
  import Strip from "./Strip.svelte";
  import Rack from "./Rack.svelte";
  import { api, errText } from "../lib/api";
  import { app, ui, toast, refreshApps } from "../lib/store.svelte";

  let adding = $state(false);
  const nIn = $derived(app.settings!.audio.inputs.length);

  async function add(kind: "device" | "app" | "loopback") {
    adding = false;
    try {
      const id = await api.addInput(kind);
      const s = await api.snapshot();
      app.settings = s.settings;
      ui.selected = id;
      if (kind === "app") refreshApps();
    } catch (e) {
      toast(errText(e));
    }
  }
</script>

<section class="panel" aria-label="Mixer">
  <div class="scroll">
    <div class="board" style:grid-template-columns="repeat({nIn}, var(--strip-w)) var(--add-w) 1px repeat(2, var(--strip-w))">
      <div class="sec" style:grid-column="1 / span {nIn + 1}"><span class="label">Ingressi</span></div>
      <div class="divider" style:grid-column={nIn + 2}></div>
      <div class="sec" style:grid-column="{nIn + 3} / span 2"><span class="label">Uscite</span></div>

      {#each app.settings!.audio.inputs as s (s.id)}
        <Strip strip={s} />
      {/each}
      <div class="add" style:grid-column={nIn + 1}>
        {#if adding}
          <span class="label">Aggiungi</span>
          <button class="btn" onclick={() => add("device")}>Microfono</button>
          <button class="btn" onclick={() => add("app")}>Programma</button>
          <button class="btn" onclick={() => add("loopback")}>Audio di sistema</button>
          <button class="btn small" onclick={() => (adding = false)}>Annulla</button>
        {:else}
          <button class="addstrip" onclick={() => (adding = true)}><b>+</b>Aggiungi ingresso<span class="dim">mic, programma o audio di sistema</span></button>
        {/if}
      </div>
      <Strip bus="monitor" />
      <Strip bus="virtual_mic" />
    </div>
  </div>
</section>
<Rack />

<style>
  .panel { margin-bottom: 14px; padding: 0; }
  .scroll { overflow-x: auto; padding: 12px; }
  .board {
    --strip-w: 198px;
    --add-w: 132px;
    display: grid;
    grid-template-rows: auto repeat(8, auto);
    column-gap: 10px;
    row-gap: 8px;
    width: max-content;
  }
  .sec { grid-row: 1; padding: 0 2px 2px; }
  .divider { grid-row: 1 / -1; background: var(--line); width: 1px; }
  .add { grid-row: 2 / span 8; display: grid; gap: 6px; align-content: center; }
  .addstrip {
    height: 100%; border: 1px dashed var(--line-2); border-radius: var(--r-box); background: transparent; color: var(--muted);
    font-size: 12.5px; display: grid; place-content: center; gap: 4px; text-align: center; padding: 10px;
  }
  .addstrip b { font-size: 22px; font-weight: 400; }
  .addstrip:hover { color: var(--fg); border-color: var(--accent); }
</style>
