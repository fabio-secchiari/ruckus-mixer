#!/usr/bin/env python3
"""Esporta una canzone del vocoder (una costante `&[Step]` di voice.rs) in un file .mid.

Serve per ascoltare un pattern in un player MIDI (MuseScore, VLC con soundfont, una DAW),
per passarlo a strumenti che lavorano sui MIDI o per confrontarlo con l'originale.
Non ha dipendenze: solo Python 3.8 o più recente.

Uso, dalla cartella del progetto:
    python3 scripts/step_to_midi.py --list
    python3 scripts/step_to_midi.py TETRIS tetris.mid
    python3 scripts/step_to_midi.py GANGSTER gangster.mid --bpm 84

Il BPM, se non lo indichi, viene preso da `synth.set(NOME, bpm)` in voice.rs.
`n1(nota, battiti)` diventa due note (la nota e l'ottava sotto), come nel synth.
"""

import argparse
import re
import struct
import sys
from pathlib import Path

VOICE_RS = Path(__file__).resolve().parent.parent / "crates" / "ruckus-dsp" / "src" / "voice.rs"
TICKS = 480  # tick per battito

ITEM = re.compile(
    r"n1\(\s*(\d+)\s*,\s*([0-9.]+)\s*\)"  # n1(nota, battiti)
    r"|ch\(\s*\[([0-9,\s]*)\]\s*,\s*([0-9.]+)\s*\)"  # ch([note...], battiti)
    r"|\bREST\b"
)


def songs(src):
    """Restituisce {NOME: corpo} per ogni `const NOME: &[Step] = &[ ... ];`."""
    out = {}
    src = src.split("#[cfg(test)]")[0]  # i pattern dei test non sono canzoni
    for m in re.finditer(r"const\s+([A-Z0-9_]+)\s*:\s*&\[Step\]\s*=\s*&\[(.*?)\];", src, re.S):
        out[m.group(1)] = m.group(2)
    return out


def parse(body):
    """Lista di (note, battiti). REST = mezzo battito di silenzio."""
    body = re.sub(r"//[^\n]*", "", body)
    steps = []
    for m in ITEM.finditer(body):
        if m.group(1):
            a = int(m.group(1))
            steps.append(([a, max(a - 12, 0)], float(m.group(2))))
        elif m.group(4):
            notes = [int(x) for x in m.group(3).replace(" ", "").split(",") if x and int(x) > 0]
            steps.append((notes, float(m.group(4))))
        else:
            steps.append(([], 0.5))
    return steps


def bpm_of(src, name):
    m = re.search(r"synth\.set\(\s*" + re.escape(name) + r"\s*,\s*([0-9.]+)\s*\)", src)
    return float(m.group(1)) if m else 120.0


def varlen(n):
    out = [n & 0x7F]
    n >>= 7
    while n:
        out.append(0x80 | (n & 0x7F))
        n >>= 7
    return bytes(reversed(out))


def write_midi(steps, bpm, path):
    events = []  # (tick, ordine, byte)  ordine: note-off prima dei note-on allo stesso tick
    t = 0
    for notes, beats in steps:
        dur = round(beats * TICKS)
        for n in notes:
            events.append((t, 1, bytes([0x90, n, 90])))
            events.append((t + dur, 0, bytes([0x80, n, 0])))
        t += dur
    events.sort(key=lambda e: (e[0], e[1]))
    tempo = round(60_000_000 / bpm)
    track = b"\x00\xff\x51\x03" + tempo.to_bytes(3, "big")
    track += b"\x00\xc0\x30"  # programma 48: archi (String Ensemble)
    last = 0
    for tick, _, data in events:
        track += varlen(tick - last) + data
        last = tick
    track += b"\x00\xff\x2f\x00"
    header = b"MThd" + struct.pack(">IHHH", 6, 0, 1, TICKS)
    Path(path).write_bytes(header + b"MTrk" + struct.pack(">I", len(track)) + track)
    return t / TICKS


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("name", nargs="?", help="nome della costante, es. TETRIS")
    ap.add_argument("out", nargs="?", help="file .mid da scrivere (default: nome.mid)")
    ap.add_argument("--bpm", type=float, help="BPM (default: quello usato in voice.rs)")
    ap.add_argument("--src", default=str(VOICE_RS), help="percorso di voice.rs")
    ap.add_argument("--list", action="store_true", help="elenca le canzoni disponibili")
    a = ap.parse_args()

    src = Path(a.src).read_text(encoding="utf-8")
    all_songs = songs(src)
    if a.list or not a.name:
        for name, body in all_songs.items():
            print(f"{name:20} {len(parse(body)):4} passi  {bpm_of(src, name):g} BPM")
        return
    if a.name not in all_songs:
        sys.exit(f"{a.name} non trovata. Disponibili: {', '.join(all_songs)}")
    steps = parse(all_songs[a.name])
    bpm = a.bpm or bpm_of(src, a.name)
    out = a.out or a.name.lower() + ".mid"
    beats = write_midi(steps, bpm, out)
    print(f"Scritto {out}: {len(steps)} passi, {beats:g} battiti, {bpm:g} BPM ({beats * 60 / bpm:.1f} s)")


if __name__ == "__main__":
    main()
