// Registrazione di una scorciatoia: usa l'hook globale (Windows) o, in sviluppo, i tasti del browser.
import { api, errText } from "./api";
import { comboText, isModifier, sortCombo } from "./keys";
import { VOICE_GROUPS } from "./fx";
import { app, ui, toast, setRecordedHandler } from "./store.svelte";

let cleanup: (() => void) | null = null;

export function actionLabel(action: string): string {
  const fixed: Record<string, string> = {
    stop_all: "Ferma tutti i suoni",
    mute_mic: "Mute microfono",
    listen_mic: "Ascoltati in cuffia",
    toggle_compact: "Mostra/nascondi vista compatta",
    next_profile: "Profilo successivo",
    show_window: "Apri la finestra di Ruckus",
  };
  if (fixed[action]) return fixed[action];
  if (action === "voice:off") return "Voce normale (togli tutti gli effetti)";
  if (action.startsWith("voice:")) {
    const [, group, id] = action.split(":");
    const g = VOICE_GROUPS.find((x) => x.key === group);
    const o = g?.options.find((x) => x.id === id);
    return o && g ? `Voce · ${g.label}: ${o.label}` : "Voce: " + action.slice(6);
  }
  const id = action.replace(/^sound:/, "");
  return app.library.sounds.find((s) => s.id === id)?.name ?? id;
}

async function finish(action: string, combo: string[] | null) {
  cleanup?.();
  cleanup = null;
  setRecordedHandler(null);
  ui.recording = null;
  if (!combo) return;
  try {
    const freed = await api.setBinding(action, combo);
    toast(freed ? `${comboText(combo)}: tolta da «${actionLabel(freed)}» e assegnata qui` : `Assegnata: ${comboText(combo)}`);
  } catch (e) {
    toast(errText(e));
  }
}

export async function startRecording(action: string) {
  if (ui.recording) await stopRecording();
  ui.recording = action;
  setRecordedHandler((combo) => finish(action, combo));
  // Ascolta sia l'hook globale (funziona anche con un'altra finestra in primo piano)
  // sia la tastiera della finestra: vince il primo che vede la combinazione.
  const down = new Set<string>();
  const kd = (e: KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.code === "Escape" && down.size === 0) {
      api.cancelRecording().catch(() => {});
      return finish(action, null);
    }
    down.add(e.code);
    if (!isModifier(e.code)) {
      api.cancelRecording().catch(() => {});
      finish(action, sortCombo([...down]));
    }
  };
  const ku = (e: KeyboardEvent) => down.delete(e.code);
  window.addEventListener("keydown", kd, true);
  window.addEventListener("keyup", ku, true);
  cleanup = () => {
    window.removeEventListener("keydown", kd, true);
    window.removeEventListener("keyup", ku, true);
  };
  await api.startRecording().catch(() => false);
}

export async function stopRecording() {
  if (!ui.recording) return;
  await api.cancelRecording().catch(() => {});
  cleanup?.();
  cleanup = null;
  setRecordedHandler(null);
  ui.recording = null;
}
