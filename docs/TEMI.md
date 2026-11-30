# Temi di Ruckus

Un tema è un file `.json` che cambia i colori dell'app e, se vuoi, i font, gli arrotondamenti e qualsiasi altra cosa con un po' di CSS, come i temi di Discord.

## Installare un tema

- **Impostazioni → Aspetto → Importa tema…** e scegli il file `.json`; oppure
- copialo nella cartella dei temi (**Impostazioni → Aspetto → Cartella temi**, cioè `%APPDATA%\io.github.ruckus-mixer\themes`) e premi **Ricarica**.

Per crearne uno parti da un tema esistente: **Copia e modifica** salva una copia nella cartella dei temi. Aprila con un editor di testo, cambia i colori, salva e premi **Ricarica**.

## Formato

```json
{
  "name": "Tramonto",
  "author": "il tuo nome",
  "description": "Una riga che dice com'è.",
  "scheme": "dark",
  "colors": {
    "bg": "#1a1220",
    "accent": "#ff8a5c"
  },
  "fonts": { "display": "\"Bahnschrift\", sans-serif" },
  "radius": 12,
  "css": ".pad { border-radius: 16px; }"
}
```

| Campo | Obbligatorio | Cosa fa |
|---|---|---|
| `name` | sì | Nome mostrato nell'elenco. |
| `colors` | sì | I colori (vedi sotto). Quelli che non scrivi restano quelli del tema Ruckus. |
| `scheme` | no | `"dark"` (predefinito) o `"light"`: decide il colore di menu a tendina e barre di scorrimento. |
| `author`, `description` | no | Mostrati sotto il nome. |
| `fonts` | no | `display` (titoli ed etichette), `body` (testo), `mono` (numeri e tasti). Valori come in CSS `font-family`; servono font installati sul PC. |
| `radius` | no | Arrotondamento base in pixel, da 0 a 20 (predefinito 8). |
| `css` | no | CSS aggiunto in coda. Massimo 50 000 caratteri; niente risorse da internet. |

Ogni colore accetta qualsiasi formato CSS (`#rrggbb`, `rgb()`, `hsl()`, `oklch()`…).

### Colori

| Chiave | Dove si vede |
|---|---|
| `bg` | Sfondo della finestra |
| `panel` | Pannelli grandi |
| `panel2` | Canali, pad, schede dentro i pannelli |
| `well` | Incavi: zona dei fader, campi, menu |
| `line`, `line2` | Bordi (normale e più marcato) |
| `fg` | Testo principale |
| `muted`, `dim` | Testo secondario e terziario |
| `accent` | Colore principale: selezione, interruttori, fader, manopole |
| `accentInk` | Testo sopra un bottone colore `accent` |
| `ok`, `warn`, `hot` | Meter (verde, giallo, rosso) e stati |
| `ledOff` | LED spenti dei meter (facoltativo) |
| `capTop`, `capBottom`, `capBorder` | Cappuccio dei fader (facoltativo) |
| `knob`, `knobBorder` | Manopole (facoltativo) |

### CSS extra

Il CSS vede le stesse variabili dei colori (`var(--accent)`, `var(--panel-2)`, `var(--radius)`…) e le classi dei componenti, ad esempio `.strip`, `.pad`, `.pedal`, `.panel`. Le classi possono cambiare tra una versione e l'altra: i colori in `colors` invece restano stabili.

Un esempio completo è [`themes/tramonto.json`](../themes/tramonto.json).
