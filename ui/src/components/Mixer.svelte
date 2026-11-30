<script lang="ts">
  import Strip from "./Strip.svelte";
  import Rack from "./Rack.svelte";
  import { api, errText } from "../lib/api";
  import { app, ui, toast, refreshApps } from "../lib/store.svelte";

  let adding = $state(false);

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

<div class="mixer">
  <section class="panel bank" aria-label="Ingressi">
    <div class="bank-head"><span class="label">Ingressi</span><span class="hint">Clic su un canale per aprire i suoi effetti</span></div>
    <div class="strips">
      {#each app.settings!.audio.inputs as s (s.id)}
        <Strip strip={s} />
      {/each}
      <div class="add">
        {#if adding}
          <button class="btn" onclick={() => add("device")}>Microfono</button>
          <button class="btn" onclick={() => add("app")}>Programma</button>
          <button class="btn" onclick={() => add("loopback")}>Audio di sistema</button>
          <button class="btn small" onclick={() => (adding = false)}>Annulla</button>
        {:else}
          <button class="addstrip" onclick={() => (adding = true)}><b>+</b>Aggiungi ingresso<span class="dim">mic, programma o audio di sistema</span></button>
        {/if}
      </div>
    </div>
  </section>
  <section class="panel bank" aria-label="Uscite">
    <div class="bank-head"><span class="label">Uscite</span><span class="hint">Il mic virtuale va scelto come microfono in Discord e nei giochi</span></div>
    <div class="strips">
      <Strip bus="monitor" />
      <Strip bus="virtual_mic" />
    </div>
  </section>
</div>
<Rack />

<style>
  .mixer { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); gap: 14px; margin-bottom: 14px; }
  .bank-head { display: flex; justify-content: space-between; align-items: baseline; gap: 10px; margin-bottom: 10px; }
  .hint { font-size: 12px; color: var(--dim); text-align: right; }
  .strips { display: flex; gap: 10px; overflow-x: auto; padding-bottom: 4px; }
  .add { flex: 0 0 130px; display: grid; gap: 6px; align-content: center; }
  .addstrip {
    height: 100%; min-height: 200px; border: 1px dashed var(--line-2); border-radius: 8px; background: transparent; color: var(--muted);
    font-size: 12.5px; display: grid; place-content: center; gap: 4px; text-align: center; padding: 10px;
  }
  .addstrip b { font-size: 22px; font-weight: 400; }
  .addstrip:hover { color: var(--fg); border-color: var(--accent); }
  @media (max-width: 1100px) { .mixer { grid-template-columns: minmax(0, 1fr); } }
</style>
