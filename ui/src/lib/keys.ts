// Nomi leggibili per i codici tasto (KeyboardEvent.code), uguali a quelli dell'hook in Rust.

export const MODIFIERS = ["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight"];

export const isModifier = (c: string) => MODIFIERS.includes(c);

const NAMED: Record<string, string> = {
  ControlLeft: "Ctrl sx",
  ControlRight: "Ctrl dx",
  AltLeft: "Alt",
  AltRight: "AltGr",
  ShiftLeft: "Shift sx",
  ShiftRight: "Shift dx",
  MetaLeft: "Win",
  MetaRight: "Win dx",
  NumpadDivide: "Num /",
  NumpadMultiply: "Num *",
  NumpadSubtract: "Num −",
  NumpadAdd: "Num +",
  NumpadEnter: "Num Invio",
  NumpadDecimal: "Num ,",
  NumpadComma: "Num ,",
  Space: "Spazio",
  Enter: "Invio",
  Backquote: "\\",
  Escape: "Esc",
  Pause: "Pausa",
  ScrollLock: "Bloc Scorr",
  NumLock: "Bloc Num",
  PrintScreen: "Stamp",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Backspace: "⌫",
  Tab: "Tab",
  CapsLock: "Bloc Maiusc",
  Insert: "Ins",
  Delete: "Canc",
  Home: "Home",
  End: "Fine",
  PageUp: "Pag ↑",
  PageDown: "Pag ↓",
  ContextMenu: "Menu",
  MediaPlayPause: "Play/Pausa",
  MediaTrackNext: "Traccia succ.",
  MediaTrackPrevious: "Traccia prec.",
  MediaStop: "Stop",
  AudioVolumeMute: "Muto",
  AudioVolumeDown: "Vol −",
  AudioVolumeUp: "Vol +",
};

export function keyName(code: string): string {
  if (NAMED[code]) return NAMED[code];
  let m: RegExpMatchArray | null;
  if ((m = code.match(/^Numpad(\d)$/))) return "Num " + m[1];
  if ((m = code.match(/^Digit(\d)$/))) return m[1];
  if ((m = code.match(/^Key([A-Z])$/))) return m[1];
  return code;
}

export function sortCombo(combo: string[]): string[] {
  const rank = (c: string) => (isModifier(c) ? MODIFIERS.indexOf(c) : 99);
  return [...combo].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

export const comboText = (combo: string[] | undefined) => (combo && combo.length ? sortCombo(combo).map(keyName).join(" + ") : "");

export const sameCombo = (a: string[] | undefined, b: string[] | undefined) =>
  !!a && !!b && a.length === b.length && a.every((k) => b.includes(k));
