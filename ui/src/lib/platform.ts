// Testi che cambiano tra Windows (VB-CABLE) e Linux (microfono virtuale creato da Ruckus).
import { app } from "./store.svelte";

export const isLinux = () => app.platform === "linux";
/** Il microfono da scegliere in Discord, nei giochi e in OBS. */
export const micName = () => (isLinux() ? "Ruckus-Microfono" : "CABLE Output (VB-Audio Virtual Cable)");
export const micShort = () => (isLinux() ? "Ruckus-Microfono" : "CABLE Output");
export const autoLabel = () => (isLinux() ? "Automatico (Ruckus-Mic-Virtuale)" : "Automatico (VB-CABLE)");
export const systemDefault = () => (isLinux() ? "Predefinito di sistema" : "Predefinito di Windows");
export const cableLabel = () => (isLinux() ? "Mic virtuale" : "VB-CABLE");
