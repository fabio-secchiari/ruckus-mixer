# Changelog effetti voce

Tracciamento delle modifiche agli effetti vocoder in `crates/ruckus-dsp/src/voice.rs`
e coda dei prossimi effetti da aggiungere.

---

## ✅ Completati

### 1. Gangsta's Paradise – Coolio feat. L.V. *(fix)*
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

### 6. Faccetta Nera – incipit
- **Data**: sesta iterazione
- **Variante**: `VoiceVocoder::FaccettaNera` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: incipit *"Faccetta nera, bell'abissina"*, in **Do maggiore**, ~120 BPM (marcia).
- **Cosa fa**: le prime due frasi: G4–G4–A4–B4–G4 ("Faccetta nera")
  e A4–B4–C5–B4–G4 ("bell'abissina").
- **BPM**: 120.
- **Step totali**: 11 (10 note + 1 `REST`), durata 6,0 battiti (~3,0 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: 120 è il tempo di marcia tipico; se troppo veloce, 100–110.
- Altezze: zona 67–72 (Sol4–Do5); se C5 troppo squillante, trasporre -12.
- Fedeltà: la melodia è un'approssimazione da trascrizione; se una nota
  suona stonata, trasporre di ±1 semitono la nota sospetta.
- Estensione: solo l'incipit. Volendo si può proseguire con *"aspetta e spera"*
  (stessa melodia) o *"che l'ora viene"* (discesa F–E–D–C).

---

### 7. All Star – Smash Mouth (strofa)
- **Data**: settima iterazione
- **Variante**: `VoiceVocoder::AllStar` (nuova)
- **Tipo di modifica**: **nuovo effetto**
- **Brano**: "All Star" (Smash Mouth, 1999), strofa *"Somebody once told me..."*,
  in **Fa maggiore** (originale F#), ~104 BPM.
- **Cosa fa**: le due frasi iniziali:
  *"Somebody once told me"* (F4–F4–G4–A4–Bb4–A4)
  e *"the world is gonna roll me"* (F4–F4–G4–A4–Bb4–A4–G4).
- **BPM**: 104.
- **Step totali**: 14 (13 note + 1 `REST`), durata 8,5 battiti (~4,9 s).

**Possibili ritocchi dopo l'ascolto:**
- BPM: 104 è il tempo originale. Se impasta, salire a 110–115.
- Altezze: zona 65–70 (Fa4–Bb4); se troppo cupa, trasporre +12.
- Ritmo: ho usato 0,5 battiti per sillaba con enfasi su "once" (1,0) e
  "gon-" (1,0); se "Somebody" troppo veloce, portare a 0,75.

---

### 8. The Next Episode – Dr. Dre (riff synth)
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

### 9. Macarena – Los Del Río (ritornello)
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
