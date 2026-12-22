<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

<h1 align="center">Ruckus</h1>

<p align="center"><b>Il mixer audio per Windows e Linux che manda a Discord, ai giochi e a OBS un microfono pulito, l'audio dei programmi che scegli e la tua soundboard.</b><br>
Open source, gratuito, senza popup di licenza.</p>

<p align="center"><img src="docs/screenshot.png" alt="Il mixer di Ruckus: ingressi Microfono, Brave e Soundboard, uscite Cuffie e Mic virtuale, catena di effetti del microfono" width="900"></p>

> **In English:** Ruckus is a free, open-source (GPL-3.0) audio mixer for Windows and Linux. It's a lightweight alternative to Voicemeeter, built in Rust + Tauri. You get RNNoise noise suppression, a gate, EQ, a compressor and a limiter. It can capture a single app's audio, and it has a built-in soundboard with fully customizable global hotkeys that also work in-game. It sends everything to a virtual mic (VB-CABLE on Windows, a PulseAudio/PipeWire device it creates itself on Linux). The UI is Italian for now; translations are welcome.

---

## Cosa fa

- **Microfono pulito**: riduzione del rumore (RNNoise), noise gate, EQ a 3 bande, compressore a una manopola. Leggero anche su un i7 di 7ª generazione: circa 1% di CPU.
- **Audio di un singolo programma**: per esempio solo Brave con YouTube, senza catturare tutto il PC. In alternativa tutto l'audio di sistema.
- **Soundboard integrata**: una cartella di file (mp3, wav, ogg, flac, m4a), dove ogni sottocartella è una categoria. Il volume dei suoni viene normalizzato, così un airhorn non è dieci volte più forte di un bonk.
- **Scorciatoie globali configurabili**: funzionano con il gioco a schermo intero e la finestra chiusa nella tray. Distinguono Ctrl destro da sinistro e il tastierino dai numeri. Supportano i tasti macro F13–F24, i profili multipli e la modalità sequenza (`Ctrl dx`, poi `1`).
- **Due uscite**: *Cuffie* (quello che senti tu) e *Mic virtuale* (quello che sentono gli altri). Ogni ingresso sceglie dove andare.
- **Ducking**: abbassa la musica mentre parli. Si può spegnere se lo scopo è proprio coprire gli altri.
- **Limiter sul mic virtuale**: in chat nessuno si ritrova le orecchie rotte.
- **Voce trasformata** (stile voice mod), nella scheda *Voce*, combinabile e applicabile a qualsiasi ingresso (anche app e soundboard): **Autotune** che funziona anche parlando, voce grave o da demone, vocoder **Robot**, **Tetris** (canti Korobeiniki mentre parli), **Coro gangster** e altre canzoni (Carol of the Bells, Blue, Lacrimosa, Macarena, All Star…, elenco in [docs/VOCODER.md](docs/VOCODER.md)), colore **Radio** o **Alieno**, **Eco** e **Caverna**. Ogni effetto ha la sua scorciatoia.
- **Aggiornamenti automatici** dalla pagina Releases (Windows e AppImage).
- **Spam dei suoni**: ogni pressione fa partire una nuova copia che si sovrappone alle altre (fino a 32 insieme).
- **Temi**: sei integrati (anche uno chiaro e «Glitch», in stile DedSec) e temi tuoi da file `.json`, come su Discord. Formato in [docs/TEMI.md](docs/TEMI.md).
- **Vista compatta** sempre in primo piano, **avvio con Windows** nascosto nella tray.

## Installazione su Windows

### 1. VB-CABLE (una volta sola)

Ruckus usa [VB-CABLE](https://vb-audio.com/Cable/), un driver gratuito che crea un microfono virtuale. È lo stesso autore di Voicemeeter, ma il cavo singolo è gratis e **non mostra popup**.

**Installazione pulita:**

1. Se avevi già VB-CABLE e qualcosa non va, rimuovilo prima:
   - lancia `VBCABLE_Setup_x64.exe` come amministratore e premi **Remove Driver**;
   - riavvia il PC.
2. Scarica `VBCABLE_Driver_Pack` da [vb-audio.com/Cable](https://vb-audio.com/Cable/) ed **estrai tutto lo zip** in una cartella. Non lanciare il setup da dentro lo zip.
3. Tasto destro su `VBCABLE_Setup_x64.exe` → **Esegui come amministratore** → **Install Driver**.
4. **Riavvia il PC.**
5. Controlla in *Impostazioni → Sistema → Audio* (oppure `mmsys.cpl`):
   - tra i dispositivi di **riproduzione** c'è **CABLE Input**. Le versioni recenti del driver lo chiamano **Altoparlanti (VB-Audio Virtual Cable)** e aggiungono **CABLE In 16 Ch**: Ruckus sceglie da solo quello stereo;
   - tra quelli di **registrazione** c'è **CABLE Output**.
6. Consigliato: in `mmsys.cpl`, sia per l'uscita di VB-CABLE sia per *CABLE Output*, apri *Proprietà → Avanzate* e scegli **48000 Hz**. È la frequenza interna di Ruckus, così Windows non deve convertire.
7. **Non** impostare l'uscita di VB-CABLE come dispositivo predefinito di Windows. Le tue cuffie restano quelle predefinite.

Se vieni da Voicemeeter puoi disinstallarlo. Ruckus non ne ha bisogno, e i suoi dispositivi virtuali («VoiceMeeter Input», ecc.) nei menu creano solo confusione.

### 2. Ruckus

Scarica l'installer `.exe` dalla pagina [Releases](https://github.com/fabio-secchiari/ruckus-mixer/releases) e lancialo. Non servono i permessi di amministratore.

> Windows SmartScreen potrebbe avvisare che l'app non è firmata. Clicca *Ulteriori informazioni → Esegui comunque*. Firmare il codice costa centinaia di euro l'anno, ed è nella lista dei desideri.

### 3. Discord, giochi e OBS

- **Discord** → Impostazioni → Voce e video → **Dispositivo di input**: `CABLE Output (VB-Audio Virtual Cable)`.
  - Spegni la *riduzione del rumore* di Discord (la fa già Ruckus) e la *cancellazione dell'eco*.
  - Lascia la sensibilità in automatico o usa il Push to talk.
- **Giochi** (es. Rainbow Six Siege → Opzioni → Audio → Chat vocale): stesso `CABLE Output` come microfono.
- **OBS**: aggiungi una sorgente *Cattura ingresso audio* su `CABLE Output`.

## Installazione su Linux (anteprima)

Su Linux non serve VB-CABLE: Ruckus crea da solo il microfono virtuale **«Ruckus-Microfono»** usando PulseAudio o PipeWire.

**Requisiti**
- PipeWire (con `pipewire-pulse`) oppure PulseAudio: è il default su Rocky/RHEL 9, Fedora, Ubuntu 22.04+.
- I comandi `pactl` e `parec`, pacchetto `pulseaudio-utils`. Funzionano anche con PipeWire.
- WebKitGTK 4.1: serve a Tauri 2, quindi **Rocky/RHEL 8 non sono supportati**. Rocky 9 o successivi sì.

**Installazione**: scarica `.rpm`, `.deb` o `.AppImage` dalla pagina [Releases](https://github.com/fabio-secchiari/ruckus-mixer/releases), oppure compila dai sorgenti (vedi [Sviluppo](#sviluppo)).

**Scorciatoie globali**: su Linux Ruckus legge la tastiera da `/dev/input`. Funziona anche su Wayland e con i giochi a schermo intero, ma l'utente deve poter leggere quei dispositivi:

```bash
sudo usermod -aG input $USER
```

Poi esci e rientra dalla sessione. Attenzione: ogni programma che avvii col tuo utente potrà leggere la tastiera. Su Linux il tasto della scorciatoia arriva comunque anche al gioco (non si può bloccare).

**Discord, giochi, OBS**: come microfono scegli **Ruckus-Microfono**. Su GNOME l'icona nella tray compare solo con l'estensione *AppIndicator*.

## Uso

| Dove | Cosa |
|---|---|
| **Mixer** | Un canale per ingresso e uno per uscita. Fader con il mouse, la rotella o le frecce; doppio clic riporta a 0 dB. I deviatori `→ Cuffie` e `→ Mic virtuale` decidono dove va ogni canale. Clic su un canale per vederne gli effetti sotto. |
| **Soundboard** | Clic su un pad per suonarlo; clic destro per regolarne volume, modalità (*una volta*, *loop*, *tieni premuto*) e tasto. «Assegna tasti» dà `Ctrl dx + Num 1…9` ai suoni di una categoria. |
| **Scorciatoie** | Profili, tutte le azioni, «Cambia» per registrare una combinazione. Se è già usata altrove, viene spostata e te lo dice. |
| **Impostazioni** | Cuffie, mic virtuale, margine dei buffer, avvio con Windows. |

**Scorciatoie predefinite** (profilo *Tastierino*):

| Azione | Tasti |
|---|---|
| Suoni 1–9 | `Ctrl dx` + `Num 1`…`Num 9` (con «Assegna tasti») |
| Ferma tutti i suoni | `Ctrl dx` + `Num 0` |
| Mute microfono | `Ctrl dx` + `Num ,` |
| Vista compatta | `Ctrl dx` + `Num Invio` |
| Profilo successivo | `Ctrl dx` + `Num +` |

La cartella dei suoni predefinita è `Musica\Ruckus Soundboard`. Le impostazioni stanno in `%APPDATA%\io.github.ruckus-mixer\settings.json`.

## Domande frequenti

**Le scorciatoie funzionano in Rainbow Six Siege / Valorant / CS?**
Sì: Ruckus usa un hook di tastiera standard di Windows (`WH_KEYBOARD_LL`), lo stesso meccanismo di Discord, AutoHotkey e dei software delle tastiere da gaming. Non legge né tocca la memoria del gioco. Se un gioco gira **come amministratore**, anche Ruckus deve girare come amministratore per ricevere i tasti.

**Il tasto della scorciatoia arriva anche al gioco?**
Il tasto finale no: l'opzione *Non passare il tasto al gioco* è attiva di default. Il modificatore (es. `Ctrl dx`) sì, perché Ruckus non può sapere in anticipo che stai per premere una scorciatoia. Scegli un modificatore che nel gioco non usi, oppure i tasti F13–F24 se la tua tastiera o il mouse li hanno.

**La vista compatta non si vede sopra il gioco.**
Funziona con i giochi in *finestra senza bordi* (borderless). Con lo *schermo intero esclusivo* Windows non permette ad altre finestre di stare sopra.

**Condividendo lo schermo intero su Discord, gli altri mi sentono due volte.**
Discord mette nello stream l'audio di tutti i programmi, e la tua voce che Ruckus suona dentro VB-CABLE era uno di questi. Dalla 0.3.2 Ruckus apre VB-CABLE in *modalità esclusiva*: l'audio scavalca il mixer di Windows e lo stream non lo vede più. L'opzione è *Impostazioni → Nascondi la voce allo stream* ed è attiva di default. Se lì leggi che VB-CABLE non la accetta: Pannello audio di Windows → *CABLE Input* → *Proprietà* → *Avanzate* → attiva *Consenti alle applicazioni di assumere il controllo esclusivo*. Tieni spento anche *Ascoltati in cuffia* mentre streammi, altrimenti la voce passa dalle cuffie.

**Sento scatti o crepitii.**
In *Impostazioni → Margine dei buffer* prova 20 o 30 ms. Controlla anche che le due voci di VB-CABLE siano a 48000 Hz (passo 6 dell'installazione).

**Quanto ritardo aggiunge?**
Circa 30–40 ms dal microfono al mic virtuale: buffer d'ingresso, 10 ms di riduzione del rumore e il periodo d'uscita. In chat vocale non si nota.

## Aggiornamenti automatici (per chi pubblica le release)

Ruckus si aggiorna da solo leggendo `latest.json` dall'ultima release su GitHub. Gli aggiornamenti sono firmati: l'app installa solo file firmati con la chiave del progetto. Per attivarli, una volta sola:

1. Genera la coppia di chiavi sul tuo PC e scegli una password:

   ```bash
   npx tauri signer generate -w ~/.tauri/ruckus.key
   ```

   Su Windows (PowerShell) usa `$env:USERPROFILE\.tauri\ruckus.key` come percorso.
2. Su GitHub → *Settings → Secrets and variables → Actions* crea due segreti:
   - `TAURI_SIGNING_PRIVATE_KEY`: il contenuto del file `ruckus.key`;
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: la password scelta.
3. Copia il contenuto di `ruckus.key.pub` nel campo `plugins.updater.pubkey` di `src-tauri/tauri.conf.json` e fai commit.

**Conserva `ruckus.key` e la password in un posto sicuro**: se le perdi, le versioni già installate non potranno più aggiornarsi da sole e andranno reinstallate a mano una volta. Non mettere mai la chiave privata nel repository.

Dalla release successiva il workflow allega anche `latest.json` e le firme. Le versioni installate da quel momento in poi controllano gli aggiornamenti all'avvio (si può disattivare in *Impostazioni → Applicazione*).

## Sviluppo

Serve [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 22+ e su Windows i [prerequisiti di Tauri](https://v2.tauri.app/start/prerequisites/) (WebView2 c'è già su Windows 10/11, più i Build Tools di Visual Studio con «Sviluppo di applicazioni desktop con C++»).

```bash
npm install
```

Avvia l'app in sviluppo:

```bash
npm run tauri dev
```

Costruisce l'installer in `target/release/bundle/`:

```bash
npm run tauri build
```

Su Linux servono anche le librerie di WebKitGTK. Su Rocky 9 / RHEL 9 servono i repository CRB ed EPEL:

```bash
sudo dnf config-manager --set-enabled crb && sudo dnf install -y epel-release
```

```bash
sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel alsa-lib-devel pulseaudio-utils && sudo dnf group install -y "Development Tools"
```

Su Ubuntu/Debian:

```bash
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev pulseaudio-utils build-essential
```

Test di DSP, motore e scorciatoie:

```bash
cargo test -p ruckus-dsp -p ruckus-engine -p ruckus-hotkeys
```

Solo l'interfaccia nel browser, con dati finti (comodo per lavorare sulla grafica senza Windows):

```bash
npm run dev
```

### Struttura

```text
crates/
  ruckus-dsp/       effetti in tempo reale: gate, compressore, EQ, limiter, ducking, RNNoise, resampler, loudness
  ruckus-engine/    dispositivi (WASAPI via cpal), mix lock-free, soundboard, cattura delle app
  ruckus-hotkeys/   hook di tastiera globale e logica delle scorciatoie (testabile su qualsiasi OS)
src-tauri/          l'app: comandi per la UI, tray, impostazioni, vista compatta, avvio con Windows
ui/                 interfaccia in Svelte 5 + TypeScript
```

Come scorre l'audio:

```text
Microfono ─┐                                     ┌─► Cuffie        (ring buffer + resampler)
App (Brave)├─► ring buffer ─► resampler ─► MIX ──┤
Soundboard ┘   (thread del dispositivo)          └─► Mic virtuale  (VB-CABLE, fa da orologio)
               effetti per canale ─► volume ─► mute ─► somma per uscita ─► effetti d'uscita
```

Il mix gira nel callback del mic virtuale, senza allocazioni né lock. Ogni dispositivo ha il suo clock, e un resampler adattivo tiene i buffer al livello giusto, così non si accumula ritardo e non ci sono click dopo ore.

## Cosa manca (aiuto benvenuto)

- [ ] Riduzione del rumore DeepFilterNet (qualità più alta, più CPU) come terza opzione
- [ ] Riordinare gli effetti trascinandoli
- [ ] Hosting di plugin VST
- [ ] Traduzione inglese dell'interfaccia
- [ ] Firma del codice dell'installer
- [ ] macOS
- [ ] Linux: bloccare i tasti delle scorciatoie (oggi arrivano anche al gioco)

## Licenza

[GPL-3.0-or-later](LICENSE). Ruckus usa [RNNoise](https://github.com/xiph/rnnoise) tramite [nnnoiseless](https://github.com/jneem/nnnoiseless), [cpal](https://github.com/RustAudio/cpal), [wasapi-rs](https://github.com/HEnquist/wasapi-rs), [Symphonia](https://github.com/pdeljanov/Symphonia) e [Tauri](https://tauri.app). VB-CABLE è un prodotto di VB-Audio Software, distribuito separatamente: Ruckus non è affiliato a VB-Audio.
