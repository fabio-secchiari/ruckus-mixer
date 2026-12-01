// Aggiornamento automatico: controlla le release su GitHub, scarica, installa e riavvia.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { app, toast } from "./store.svelte";

export const update = $state({
  status: "idle" as "idle" | "checking" | "none" | "available" | "downloading" | "installing" | "error",
  version: "",
  notes: "",
  progress: 0,
  error: "",
});

let pending: Update | null = null;

export async function checkForUpdate(silent = false) {
  if (!app.updater) return;
  update.status = "checking";
  try {
    pending = await check();
    if (pending) {
      update.status = "available";
      update.version = pending.version;
      update.notes = pending.body ?? "";
    } else {
      update.status = "none";
      if (!silent) toast("Hai già l'ultima versione");
    }
  } catch (e) {
    update.status = "error";
    update.error = String(e);
    if (!silent) toast("Controllo aggiornamenti non riuscito: " + update.error);
  }
}

export async function installUpdate() {
  if (!pending) return;
  update.status = "downloading";
  update.progress = 0;
  let total = 0;
  let done = 0;
  try {
    await pending.downloadAndInstall((ev) => {
      if (ev.event === "Started") total = ev.data.contentLength ?? 0;
      else if (ev.event === "Progress") {
        done += ev.data.chunkLength;
        update.progress = total ? done / total : 0;
      } else if (ev.event === "Finished") update.status = "installing";
    });
    // Su Windows l'installer chiude Ruckus da solo; altrove lo riavviamo noi.
    await relaunch();
  } catch (e) {
    update.status = "error";
    update.error = String(e);
    toast("Aggiornamento non riuscito: " + update.error);
  }
}
