# Changelog effetti voce

Tracciamento delle modifiche agli effetti vocoder in `crates/ruckus-dsp/src/voice.rs`
e coda dei prossimi effetti da aggiungere.

## Come funzionano le canzoni

La melodia va avanti a tempo (i BPM di ogni brano) solo mentre parli, e un sintetizzatore
prende la forma della tua voce. La 0.3.4 aveva provato "una nota per sillaba con la voce intonata":
parlando si va più piano della canzone e non si riconosceva, quindi dalla 0.3.5 si è tornati qui.

## Provare e ritoccare una melodia senza avviare l'app

Registra una frase (anche dal telefono), convertila e falla passare nell'effetto:

```bash
ffmpeg -i voce.m4a -ar 48000 -ac 1 -c:a pcm_s16le voce.wav
cargo run --release -p ruckus-dsp --example voice_demo -- voce.wav uscita.wav gangster
```

Cambi una nota in `voice.rs`, rilanci il comando e riascolti `uscita.wav`.

## Il suono del vocoder (dalla 0.3.6)

Questa è la nota da passare a chi lavora sul vocoder in un'altra chat. Le melodie e il motore a tempo
sono rimasti quelli della 0.3.2/0.3.5: è cambiato solo il **timbro**. Tutto il codice è in
`crates/ruckus-dsp/src/voice.rs`, nelle strutture `Synth`, `Chorus` e `Vocoder`.

Il percorso del segnale è questo:

```
voce ──► 24 bande (analisi) ──► inviluppo per banda ─┐
                                                     ├─► somma ─► guadagno automatico ─► coro + stanza ─► + consonanti ─► limitatore ─► uscita
synth ─► 24 bande (stesse) ──────────────────────────┘
```

| Parte | Prima (0.3.5) | Ora (0.3.6) | Perché |
|---|---|---|---|
| Oscillatori per nota | 2 denti di sega, ±7 cent | 3 denti di sega, 0 e ±10 cent (`DETUNE`) | suono più largo, da ensemble |
| Corpo | niente | onda quadra sulla nota più bassa del passo (`BODY` = 0,5) | più pieno sui medi bassi |
| Rumore nel carrier | niente | rumore bianco (`CARRIER_NOISE` = 0,12) | le consonanti passano dalle bande alte e le parole si capiscono meglio |
| Cambio di nota | salto secco | attacco 5 ms, rilascio 40 ms (`NOTE_ATTACK_S`, `NOTE_RELEASE_S`), glide di frequenza in ~8 ms | niente scatti né click |
| Inizio nota | tutte le fasi a zero | fasi a caso | un accordo grande non parte con un picco enorme |
| Vibrato | niente | 5,5 Hz, ±4 cent, entra dopo ~250 ms che la nota è tenuta (`VIBRATO_*`) | note lunghe più vive, quelle corte restano ferme |
| Note per passo | 5 | 16 (`MAX_NOTES`) | accordi pieni presi dai MIDI; costa solo oscillatori |
| Velocity | niente | `vel` (0–1) su ogni `Step`, di default 1 | dinamica dai file MIDI; le canzoni attuali non cambiano |
| Bande | 20, 120–7000 Hz, Q 5 (due passaggi) | 24, 100–10000 Hz, Q 3,5 (due passaggi) | si sovrappongono: 1,8 dB di buchi tra una banda e l'altra invece di 4,5, e c'è l'aria sopra i 7 kHz |
| Volume | `(out * 9).tanh() * 0.8`: saturava sempre | guadagno automatico (`VOC_LOUDNESS` = 0,9 volte la voce) più un limitatore e un soft clip a 0,8 | gli accordi non si impastano più in distorsione |
| Rifinitura | niente | coro leggero (2 copie a 12 ms ± 3 ms) e riverbero corto (feedback 0,72), solo sulle canzoni | come nei video, dove il vocoder non è mai "nudo" |
| Robot | | stessa catena, ma senza coro né riverbero | resta secco |

Le misure (con `voice_demo` su frasi di prova):
- il volume d'uscita è circa quello della voce che entra (rms 0,09–0,13 su una voce a 0,11);
- il limitatore interviene su meno dello 0,3% dei campioni;
- la CPU sale da circa il 4% al 5% di un core. Un accordo di 16 note costa circa lo 0,3% di un core
  in più di una nota sola, perché le note si sommano prima dei filtri: non diventano 16 × 24 filtri.

Per regolarlo a orecchio basta toccare le costanti in cima a quelle strutture: `DETUNE`, `BODY`,
`CARRIER_NOISE`, `BAND_Q`, `BAND_LO`/`BAND_HI`, `VOC_LOUDNESS`, e in `Vocoder::process` i due valori del
riverbero (0,72) e del coro (0,35).

I test:
- `vocoder_level_follows_voice_without_clipping`: il volume segue la voce (tra 0,4 e 2 volte) e non
  supera mai 1;
- `sixteen_notes_stay_bounded`: un accordo di 16 note resta nei limiti;
- `velocity_changes_volume`: con velocity 0,5 la nota esce a circa metà volume.

### Come si scrive un passo

```rust
n1(64, 1.0)                        // nota + ottava sotto, 1 battito
ch([44, 56, 60, 63, 68, 72], 2.0)  // accordo, da 1 a 16 note (non serve riempire con gli 0)
Step { vel: 0.6, ..n1(64, 0.5) }   // stessa cosa ma più piano
REST                               // mezzo battito di silenzio
```

### Esportare una canzone in MIDI

`scripts/step_to_midi.py` trasforma una canzone di `voice.rs` in un file `.mid`. Serve ad ascoltarla
in MuseScore, in una DAW o in VLC, e a confrontarla con l'originale. Non ha dipendenze.

```bash
python3 scripts/step_to_midi.py --list
python3 scripts/step_to_midi.py TETRIS tetris.mid
```

## Impostazioni e preset che non si rompono (dalla 0.3.6)

Prima, un solo valore sconosciuto in `settings.json` bastava a far ripartire **tutte** le impostazioni
dai valori di partenza: mixer, effetti, scorciatoie, tema. Succedeva per esempio con un vocoder tolto o
salvato da un'altra versione (una build locale con varianti in più, poi l'app ufficiale).

Ora succede questo:
- **Voce:** un tono, vocoder, colore o spazio sconosciuto diventa «nessuno»/«normale» e il resto si
  legge lo stesso. Il meccanismo è `#[serde(other)]` sulla variante di default, che per questo è
  l'ultima di ogni enum. Va tenuta in fondo anche quando si aggiungono varianti.
- **Sezioni:** se una sezione intera non si legge (audio, libreria, scorciatoie, app), si
  recuperano le altre e solo quella torna ai valori di partenza.
- **Copie:** il file illeggibile viene copiato in `settings.rotto.json`, e a ogni avvio riuscito resta
  una copia dell'ultima versione buona in `settings.ok.json`. Per tornare indietro a mano basta
  rinominarla in `settings.json` con l'app chiusa.
- **Scrittura:** il salvataggio era già atomico: scrive un file temporaneo e lo rinomina, così un
  crash a metà non lascia un file troncato.

I test sono `unknown_voice_values_do_not_break_settings`, `a_broken_section_does_not_wipe_the_others`
e `load_keeps_a_good_copy_and_survives_garbage`.

**Per chi aggiunge o toglie vocoder:** togliere una variante adesso è sicuro, perché chi l'aveva
scelta torna a «nessuno». Rinominarne una invece fa perdere la scelta: in quel caso si aggiunge
`#[serde(alias = "vecchio_nome")]` sulla variante nuova.

## Stato della lista di DeepSeek (`VOCODER-TODO.md`)

| # | Cosa | Stato |
|---|---|---|
| QW-1 | Sfoltire le varianti gangster | **Fatto.** Sono entrate solo le 3 tenute: `Gangster` (accordi), `GangsterFull` e `GangsterMonoV5Full`. |
| QW-2 | Documentare `GangsterFull` | **Fatto:** è direttamente nel codice, con i commenti su come è stato costruito. |
| QW-3 | Provare "MIDI Clean V3" | **Non fatto.** Il documento non dice dove trovarlo e non sono riuscito a identificarlo. Se ce n'è uno da provare, serve il link. |
| QW-4 | Script Step → MIDI | **Fatto:** `scripts/step_to_midi.py`, senza `pretty_midi`. |
| M-1 | Velocity | **Fatto:** campo `vel` su `Step`. |
| M-2 | Vibrato | **Fatto:** leggero e ritardato. |
| M-3 | Inviluppo attacco/rilascio | **Fatto:** 5 ms e 40 ms. |
| M-4 | Onda triangolare | **Non fatto, di proposito.** Nel vocoder il carrier deve avere tante armoniche: con un'onda triangolare le bande alte restano vuote e le parole si capiscono meno. Per un suono più morbido conviene abbassare `CARRIER_NOISE` o aumentare `BODY`. |
| M-5 | Polifonia 16 | **Fatto.** Il costo CPU è stato misurato (T-3). |
| M-6 | Pattern più lunghi | **In attesa** dei file MIDI. |
| I-1 | `GangsterFull` nella repo | **Fatto** (0.3.6), insieme a `GangsterMonoV5Full`. `Gangster` ora è il giro di accordi Ab-Fm-G7-Cm. |
| I-2 | Aggiornare il logbook | Il logbook è un file di DeepSeek, non è nella repo: lo stato aggiornato è in questa pagina. |
| I-3 | Documentare il flusso `.mid` | **Fatto:** sezione qui sotto. |
| T-1 | Regressione 0.3.6 | **Fatti i file di ascolto:** per ognuna delle 10 canzoni c'è prima la 0.3.5 e poi la 0.3.6. I livelli sono coerenti (rms 0,09–0,13). Il verdetto va dato a orecchio. |
| T-2 | Flusso MP3 → MIDI → Ruckus | **In attesa** dell'import MIDI in Ruckus. |
| T-3 | CPU | **Fatto:** 16 note costano +0,3% di un core. |
| P-1…P-5 | Strumenti di trascrizione | Si usano sul vostro PC per produrre i `.mid`, quindi non toccano il codice di Ruckus. |
| P-6 | MIDI comprati | Si possono usare in locale, ma non vanno messi nella repo: la licenza di solito vieta di ridistribuirli. |

## Prossimo passo: le canzoni dai file MIDI (da fare)

L'idea è che i file `.mid` non stiano nella repo, per non ridistribuire materiale protetto. Ognuno
li mette in una cartella sul proprio PC e Ruckus li legge. Il piano:

1. **Lettura.** Si usa una libreria Rust per i MIDI (per esempio `midly`) e si sceglie una traccia
   del file, quella della melodia. Le note diventano `Step` (fino a 16 note insieme, con la velocity
   del file) e il BPM si prende dal file. La conversione si fa una volta sola, al caricamento,
   fuori dal thread audio.
2. **Ottava.** Il brano si sposta di ottave intere finché la melodia sta intorno a 55–70 MIDI,
   vicino alla voce parlata.
3. **Motore.** È lo stesso di ora: la melodia va avanti a tempo solo mentre parli.
4. **Interfaccia.** Nella scheda Voce c'è una cartella "Canzoni MIDI", come quella della
   soundboard, e ogni file compare come un vocoder in più, con la sua scorciatoia.
5. Il motore è già pronto per questo: 16 note, `vel` e inviluppo ci sono già. Manca solo il
   lettore dei file e l'interfaccia.

Per lavorarci servono:
- i file `.mid`, da tenere fuori dalla repo;
- per ognuno, quale traccia o canale è la melodia e quale parte della canzone si vuole, per esempio
  "solo il ritornello";
- se esiste, la versione locale di `voice.rs` con `GangsterFull`, la variante da 5 note di accordo
  più la melodia che il logbook di DeepSeek giudicava migliore. Non è nella repo.

---

## ✅ Completati

### 1b. Gangsta's Paradise: tre versioni (0.3.6)
- **`Gangster`** (UI: "Coro gangster"): il giro di accordi Ab → Fm → G7 → Cm, 5 note per accordo
  (basso + triade + ottava), 2 battiti per accordo a 80 BPM. Sostituisce la melodia in Sol minore
  descritta qui sotto, perché all'ascolto questa è risultata più piena e riconoscibile.
- **`GangsterFull`** (UI: "Gangster pieno"): l'accordo più la nota della melodia, 61 passi.
- **`GangsterMonoV5Full`** (UI: "Gangster melodia"): solo la linea estratta con Basic Pitch, 100 passi.
  È più fedele ma suona più "talkbox".
- Le altre 10 varianti di prova (triadi, mono v1–v5, poly v1–v4) sono state scartate all'ascolto e
  non sono entrate.

### 1. Gangsta's Paradise – Coolio feat. L.V. *(fix, sostituito dalla 1b)*
- **Data**: prima iterazione
- **Variante**: `VoiceVocoder::Gangster` (esistente, sostituita)
- **Tipo di modifica**: **fix** — il pattern precedente era una progressione di accordi
  (`ch(...)`, Do minore → Si♭ → La♭ → Sol) che non corrispondeva al ritornello originale.
- **Cosa fa ora**: melodia del ritornello *"Been spending most our lives / Living in a
  gangsta's paradise"* in **Sol minore** (G4–F4–Eb4–D4–C4), su note singole (`n1(...)`),
  coerente con lo schema già usato per `TETRIS`.
- **BPM**: 80 (invariato rispetto al codice originale).
- **Step totali**: 16 (15 note + 1 `REST`), durata ~9,5 battiti.

**Possibili ritocchi dopo l'ascolto:**
- BPM: provare 78–84 se il ritornello sembra troppo lento/veloce.
- Altezze: se una nota suona stonata, il colpevole più probabile è
  `n1(63, 0.5)` (Eb4) su "most" o la discesa `F-Eb-D-C` su "Living in a".
- Ritmo: 0,5 battiti per sillaba, 1,5 su "lives".

---

### 2. Carol of the Bells (Shchedryk) – Mykola Leontovych, 1914
- **Data**: seconda iterazione
- **Variante**: `VoiceVocoder::CarolOfTheBells` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: Shchedryk (1914) di Mykola Leontovych, **pubblico dominio**.
- **Cosa fa**: motivo *"Hark! how the bells"* in **La minore**:
  C5–B4–C5–A4 (72-71-72-69), ripetuto 3 volte, poi variazione
  *"Sweet silver bells"* G4–A4–B4–C5 (67-69-71-72), chiusa da `REST`.
- **BPM**: 130.
- **Step totali**: 17 (16 note + 1 `REST`), durata 8,5 battiti (~3,9 s a 130 BPM).

**Possibili ritocchi dopo l'ascolto:**
- BPM: se a 130 il pattern "impasta", salire a 140–150.
- Altezze: zona 67–72 (Sol4–Do5), se troppo squillante trasporre -12.
- Ritmo: 0,5 battiti per nota.

---

### 3. Blue (Da Ba Dee) – Eiffel 65
- **Data**: terza iterazione
- **Variante**: `VoiceVocoder::BlueDaBaDee` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: "Blue (Da Ba Dee)" (Eiffel 65, 1998), in **Sol minore**, ~130 BPM.
- **Cosa fa**: ritornello *"I'm blue da ba dee da ba di"*.
  Discesa cromatica G4–F4–Eb4, poi D4–C4–D4–Eb4–F4–G4,
  infine la ripetizione più acuta D5–C5–D5–C5–G4–F4.
- **BPM**: 130.
- **Step totali**: 16 (15 note + 1 `REST`), durata 8,0 battiti (~3,7 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: se impasta, salire a 140–150.
- Altezze: zona 60–74 ampia; se D5-C5 stridulo, trasporre -12.

---

### 4. Lacrimosa – Mozart (Requiem K. 626, 1791)
- **Data**: quarta iterazione
- **Variante**: `VoiceVocoder::Lacrimosa` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: *Lacrimosa dies illa* dal Requiem K. 626 (1791), **pubblico dominio**.
- **Cosa fa**: incipit del soprano in **Re minore**:
  A4–A4–A4–G4–F4–E4–F4–D4 (69-69-69-67-65-64-65-62).
- **BPM**: 80.
- **Step totali**: 9 (8 note + 1 `REST`), durata 6,5 battiti (~4,9 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: originale ~40–50 BPM, 80 è compromesso. Se "frettoloso", scendere a 70–72.
- Altezze: se A4 ribattuto squillante, trasporre -12.

---

### 5. I Miss the Rage – Mario Judah (versione hook)
- **Data**: quinta iterazione
- **Variante**: `VoiceVocoder::IMissTheRage` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: *"I Miss the Rage"* versione **Mario Judah**, in **Sol minore**, ~78 BPM.
- **Cosa fa**: hook *"I miss the rage"* ripetuto 2 volte:
  G4–G4–A4–Bb4 poi A4–G4–F4–G4.
- **BPM**: 78.
- **Step totali**: 9 (8 note + 1 `REST`), durata 5,0 battiti (~3,8 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: se impasta, salire a 85–90.
- Altezze: zona stretta 65–70; se Bb4 stona, trasporre ±1 semitono.

---

### 6. All Star – Smash Mouth (strofa)
- **Variante**: `VoiceVocoder::AllStar`
- **Brano**: "All Star" (Smash Mouth, 1999), strofa *"Somebody once told me..."*,
  in **Fa maggiore** (originale Fa#), ~104 BPM.
- **Cosa fa**: *"Somebody once told me"* F4–C5–A4–A4–G4–F4 (salto di quinta su "bo", poi giù)
  e *"the world is gonna roll me"* F4–Bb4–A4–A4–G4–G4–F4.
- **Correzione 0.3.4**: la prima versione saliva (F–F–G–A–Bb), mentre l'originale scende.
- **Step totali**: 14 (13 note + 1 `REST`).

---

### 7. The Next Episode – Dr. Dre (riff synth)
- **Data**: ottava iterazione
- **Variante**: `VoiceVocoder::TheNextEpisode` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: "The Next Episode" (Dr. Dre feat. Snoop Dogg, 2000),
  riff synth *"da-da-da-da"*, in **La minore**, ~93 BPM.
- **Cosa fa**: riff di 16 note in 4 battiti: B4–B4–A4–A4 ripetuto 4 volte
  (71-71-69-69 ×4), con note da 0,25 battiti (semicrome).
- **BPM**: 93.
- **Step totali**: 17 (16 note + 1 `REST`), durata 4,5 battiti (~2,9 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: 93 è il tempo originale. A 0,25 battiti per nota, il riff gira a
  ~6 note/s: se il vocoder non riesce a seguire, portare a 0,5 battiti per
  nota e scendere a BPM 47 (stesso effetto temporale), oppure accorciare
  il riff a 8 note.
- Altezze: zona 69–71 (La4–Si4); il riff originale è più acuto, ma per
  il vocoder questa zona è più gestibile. Se troppo cupo, trasporre +12
  (A5–B5).
- Fedeltà: il riff è un'approssimazione (alterna due note); l'originale
  ha una piccola variazione ritmica che qui è stata semplificata.

---

### 8. Macarena – Los Del Río (ritornello)
- **Data**: nona iterazione
- **Variante**: `VoiceVocoder::Macarena` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: "Macarena" (Los Del Río, 1993), ritornello
  *"Dale a tu cuerpo alegría Macarena"*, in **Do maggiore**, ~103 BPM.
- **Cosa fa**: le due frasi del ritornello:
  *"Dale a tu cuerpo"* (G4–G4–A4–B4–G4–E4)
  e *"alegría Macarena"* (G4–G4–A4–B4–G4–E4–G4–E4).
- **BPM**: 103.
- **Step totali**: 15 (14 note + 1 `REST`), durata 8,5 battiti (~5,0 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: 103 è il tempo originale. Se impasta, salire a 110–115.
- Altezze: zona 64–71 (Mi4–Si4); se troppo squillante, trasporre -12.
- Ritmo: 0,5 battiti per sillaba, 1,0 su "cuer-po", "grí-a", "re-na" per
  rispettare l'accento originale.
- Fedeltà: la melodia è una semplificazione; se "Macarena" suona stonata,
  il colpevole più probabile è l'ultimo E4 (64) o il passaggio G4–E4.

---

## 📋 Coda

**Tutti gli effetti pianificati sono stati implementati.** 🎉

Idee per eventuali estensioni future (non richieste, ma utili):
- **Vocoder classico a 16 bande** con carrier esterno (DSP più avanzato).
- **Talkbox** con formant shifting.
- **Estensione** dei pattern attuali (es. aggiungere la seconda strofa di
  All Star o il ritornello completo di Macarena).

---

## 🧩 Metodologia per aggiungere un nuovo effetto

Per ogni nuovo brano:

1. **Aggiungere una variante** all'enum `VoiceVocoder` in `voice.rs`, es.
   `NuovoBrano` (vedi `Tetris` come esempio).
2. **Aggiungere una costante** `const NOME: &[Step] = &[...]` con la sequenza di note.
   Usare `n1(midi, beats)` per note singole, `ch([...], beats)` per accordi,
   `REST` per la pausa finale.
3. **Aggiungere il match arm** in `VoiceFx::configure`:
   ```rust
   VoiceVocoder::NuovoBrano => self.vocoder.synth.set(NUOVO_BRANO, 120.0),
   ```
4. **Riconoscere la sequenza** in `VoiceFx::vocoder_kind` (il ramo `std::ptr::eq`).
5. **Aggiungere la variante ai test** `vocoder_follows_voice_and_stays_silent_otherwise`
   e `every_combination_is_finite_and_bounded`.
6. **Mostrarla nella UI**: l'id in snake_case va in `VoiceVocoder` (`ui/src/lib/types.ts`)
   e tra le opzioni del gruppo `vocoder` in `VOICE_GROUPS` (`ui/src/lib/fx.ts`).
   La scorciatoia si assegna da sola nella scheda Scorciatoie, gruppo Voce.
