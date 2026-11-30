<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errText } from "../lib/api";
  import { app, toast, loadThemes, allThemes, applyCurrentTheme } from "../lib/store.svelte";
  import { themeToJson, type Theme } from "../lib/theme";

  const current = $derived(app.settings!.app.theme);
  const themes = $derived(allThemes());
  let confirmDelete = $state<string | null>(null);

  async function choose(t: Theme) {
    app.settings!.app.theme = t.id;
    applyCurrentTheme();
    await api.setTheme(t.id);
  }

  async function importFile() {
    const path = await open({ multiple: false, filters: [{ name: "Tema Ruckus", extensions: ["json"] }], title: "Importa un tema" });
    if (typeof path !== "string") return;
    try {
      const file = await api.importTheme(path);
      await loadThemes();
      const t = app.userThemes.find((x) => x.file === file);
      if (t) await choose(t);
      toast(`Tema importato: ${t?.name ?? file}`);
    } catch (e) {
      toast(errText(e));
    }
  }

  async function copy(t: Theme) {
    try {
      const base = t.name.toLowerCase().replace(/[^a-z0-9]+/g, "-") + "-copia";
      const file = await api.saveTheme(base, themeToJson({ ...t, name: t.name + " (copia)", author: undefined }));
      await loadThemes();
      toast(`Copia salvata come ${file}: aprila con un editor di testo, salva e premi Ricarica`);
    } catch (e) {
      toast(errText(e));
    }
  }

  async function remove(t: Theme) {
    try {
      await api.deleteTheme(t.file!);
      if (current === t.id) await api.setTheme("builtin:ruckus");
      confirmDelete = null;
      await loadThemes();
    } catch (e) {
      toast(errText(e));
    }
  }

  const c = (t: Theme, k: keyof Theme["colors"], fb: string) => t.colors[k] ?? fb;
</script>

<section class="panel card themes" aria-label="Aspetto">
  <div class="head">
    <span class="label">Aspetto</span>
    <div class="row">
      <button class="btn" onclick={importFile}>Importa tema…</button>
      <button class="btn" onclick={() => api.openThemesFolder().catch((e) => toast(errText(e)))}>Cartella temi</button>
      <button class="btn" onclick={loadThemes}>Ricarica</button>
    </div>
  </div>
  <div class="grid">
    {#each themes as t (t.id)}
      <div class="theme" class:active={current === t.id}>
        <button class="pick" onclick={() => choose(t)} aria-pressed={current === t.id} aria-label="Usa il tema {t.name}">
          <span class="swatch" style:background={c(t, "bg", "#111318")} style:border-color={c(t, "line", "#2b303b")}>
            <span class="mini" style:background={c(t, "panel2", "#20242d")} style:border-color={c(t, "line", "#2b303b")}>
              <i style:background={c(t, "ok", "#58cf86")} style:height="70%"></i>
              <i style:background={c(t, "warn", "#efc243")} style:height="45%"></i>
              <i style:background={c(t, "hot", "#ff5a4c")} style:height="25%"></i>
            </span>
            <span class="bar" style:background={c(t, "accent", "#f1a544")}></span>
            <span class="txt" style:color={c(t, "fg", "#e5e7eb")}>Aa</span>
          </span>
          <span class="name">{t.name}</span>
          <span class="meta">{t.file ? t.file : "integrato"}{t.author ? " · " + t.author : ""}</span>
          {#if t.description}<span class="desc">{t.description}</span>{/if}
        </button>
        <div class="actions">
          {#if t.file}
            {#if confirmDelete === t.id}
              <button class="btn small mute" aria-pressed="true" onclick={() => remove(t)}>Elimina</button>
              <button class="btn small" onclick={() => (confirmDelete = null)}>No</button>
            {:else}
              <button class="btn small" onclick={() => (confirmDelete = t.id)}>Elimina</button>
            {/if}
          {/if}
          <button class="btn small" onclick={() => copy(t)}>Copia e modifica</button>
        </div>
      </div>
    {/each}
  </div>
  {#if app.themeErrors.length}
    <ul class="errors">{#each app.themeErrors as e}<li>{e}</li>{/each}</ul>
  {/if}
  <p class="hint">Un tema è un file <span class="mono">.json</span> con i colori (e, se vuoi, font e CSS extra). Il formato è nel file <span class="mono">docs/TEMI.md</span> del progetto.</p>
</section>

<style>
  .themes { grid-column: 1 / -1; display: grid; gap: 12px; }
  .head { display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; }
  .row { display: flex; gap: 6px; flex-wrap: wrap; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 10px; }
  .theme { display: grid; grid-template-rows: 1fr auto; border: 1px solid var(--line); border-radius: var(--r-box); background: var(--panel-2); overflow: hidden; }
  .theme.active { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent) inset; }
  .pick { display: grid; gap: 3px; align-content: start; text-align: left; border: 0; background: transparent; padding: 10px 10px 6px; }
  .swatch { position: relative; height: 70px; border-radius: var(--r-ctl); border: 1px solid; margin-bottom: 6px; overflow: hidden; }
  .mini { position: absolute; left: 10px; top: 10px; bottom: 10px; width: 34px; border: 1px solid; border-radius: 4px; display: flex; gap: 3px; align-items: flex-end; padding: 4px; }
  .mini i { flex: 1; border-radius: 1px; }
  .bar { position: absolute; left: 56px; right: 12px; top: 18px; height: 6px; border-radius: 3px; }
  .txt { position: absolute; left: 56px; bottom: 10px; font-family: var(--f-display); font-weight: 800; font-size: 18px; }
  .name { font-weight: 600; font-size: 13.5px; }
  .meta { font-size: 11px; color: var(--dim); font-family: var(--f-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .desc { font-size: 12px; color: var(--muted); line-height: 1.35; }
  .actions { display: flex; gap: 6px; padding: 0 10px 10px; flex-wrap: wrap; }
  .errors { margin: 0; padding: 8px 12px 8px 28px; background: var(--hot-soft); border: 1px solid color-mix(in srgb, var(--hot) 35%, transparent); border-radius: var(--r-ctl); font-size: 12.5px; }
  .hint { margin: 0; font-size: 12.5px; color: var(--muted); }
</style>
