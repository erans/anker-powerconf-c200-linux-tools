# Proposta per la UI

Stato: analisi iniziale. Le decisioni definitive (Rust + egui, anteprima attivabile, profili, tray)
sono in [roadmap.md](roadmap.md) e prevalgono su questo documento dove differiscono.

## Cosa manca al CLI per fare da backend

| Esigenza della UI | Stato attuale |
| --- | --- |
| Range, step e default per gli slider | Assente: il CLI non interroga mai `VIDIOC_QUERYCTRL` |
| Voci dei menu (`power_line_frequency`, `auto_exposure`) | Assente |
| Sapere se un controllo è inattivo o non supportato | Assente |
| Leggere tutti i valori in una volta | Un processo per controllo |
| Trovare la camera | Default fisso `/dev/video0` |
| Output interpretabile da un programma | Solo testo libero |

## Approccio consigliato

**Estendere il CLI con un comando di sola lettura in JSON e scrivere la UI in Python che lo invoca.**

1. Nuovo comando `dump --json`: per ogni controllo nome, tipo, valore, min, max, step, default,
   voci di menu, flag `inactive` e `available`. Una sola apertura del device.
2. Ricerca automatica del device: scansione di `/dev/v4l/by-id/` o di sysfs per VID:PID
   `291a:3369`, scegliendo il nodo `index0`.
3. UI in Python che all'avvio chiama `dump --json`, costruisce i widget dai dati ricevuti
   e invoca `set <controllo> <valore>` a ogni modifica.

Motivi: la logica del protocollo resta in un solo posto (il C già testato), il CLI ne guadagna
anche per l'uso da script, e la UI resta piccola perché si genera dai metadati.

### Alternative scartate

| Alternativa | Perché no |
| --- | --- |
| UI Python che fa direttamente gli ioctl | Funziona (circa 40 righe), ma duplica il protocollo vendor in un secondo linguaggio |
| UI in C con GTK collegata ai sorgenti comuni | Un solo binario, ma molto più codice per una finestra di slider |
| UI che usa il CLI così com'è | Range fissati a mano e 21 processi a ogni aggiornamento |

## Toolkit

Sulla macchina di sviluppo sono disponibili PyGObject con GTK 3 e Tkinter; GTK 4 e libadwaita no.

| Toolkit | Pro | Contro |
| --- | --- | --- |
| GTK 3 (PyGObject) | Aspetto nativo su GNOME, widget adatti (`Scale`, `Switch`, `ComboBoxText`) | Dipendenza `python3-gi` |
| Tkinter | Incluso in Python | Aspetto datato |

Consigliato GTK 3, salvo voler puntare a GTK 4 installando i pacchetti necessari.

## Schema della finestra

| Sezione | Controlli | Widget |
| --- | --- | --- |
| Inquadratura | `fov` | 3 pulsanti: narrow / medium / wide |
| | `zoom_absolute`, `pan_absolute`, `tilt_absolute` | slider (pan e tilt disabilitati con zoom = 100) |
| | `horizontal_flip`, `vertical_screen` | interruttori (`vertical_screen` nascosto se non disponibile) |
| Immagine | `brightness`, `contrast`, `saturation`, `sharpness`, `gamma`, `hue` | slider |
| | `hdr` | interruttore |
| Esposizione | `auto_exposure` + `exposure_time_absolute` | interruttore + slider |
| Bilanciamento del bianco | `white_balance_automatic` + `white_balance_temperature` | interruttore + slider |
| Fuoco | `focus_automatic_continuous` + `focus_absolute` | interruttore + slider |
| Sfarfallio | `power_line_frequency`, `anti_flicker` | menu a tendina |
| Generale | selezione device, "Ripristina default" | |

Comportamenti:

- Scrittura durante il trascinamento degli slider con un ritardo di 50–100 ms, per non
  accodare decine di processi.
- Dopo il cambio di un automatismo, rilettura dello stato per aggiornare gli slider dipendenti.
- Errori di `set` mostrati in una barra di stato, ripristinando il valore precedente.

## Punti da verificare sul device

- Quali valori di `auto_exposure` sono accettati (vedi [controlli.md](controlli.md#nota-su-auto_exposure)).
- Valori validi di `anti_flicker` e relazione con `power_line_frequency`.
- Se le impostazioni sopravvivono allo scollegamento della camera. Se no, serve salvare un
  profilo e riapplicarlo (ad esempio con una regola udev).
- Se i controlli si possono modificare mentre un'altra applicazione sta usando la camera,
  condizione necessaria per regolare l'immagine guardando l'anteprima in un altro programma.
- Se includere un'anteprima video nella UI: aumenta molto la complessità e impedisce l'uso
  contemporaneo della camera da parte di altre applicazioni.
