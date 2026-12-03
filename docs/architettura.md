# Architettura del codice

## Struttura del repository

```
src/
  c200_fov_cli.c                main(), parsing argomenti, get/set, controlli V4L2
  c200_controls.c               tabella dei controlli, parsing dei booleani
  c200_controls.h             
  c200_vendor.c                 ioctl verso la Extension Unit UVC (controlli Anker)
  c200_vendor.h               
  c200_fov.c                    controllo FOV: preset, parsing, formattazione
  c200_fov.h                    
  c200_device.c                 ricerca della camera in sysfs (VID:PID 291a:3369)
  c200_device.h
  c200_json.c                   scrittura di stringhe JSON
  c200_json.h
tests/
  test_c200_fov.c               test delle funzioni pure del FOV
  test_c200_core.c              test di registro, booleani, preset e JSON
scripts/
  package-release.sh            build + tarball, .deb, AppImage + sha256
packaging/                      file .desktop, icona, metainfo AppStream, install.sh
.github/workflows/              build.yml, create-tag.yml, release.yml
Makefile
```

## Interfaccia grafica (`ui/`)

Programma separato in Rust con egui, che usa il CLI come backend.

| File | Ruolo |
| --- | --- |
| `ui/src/main.rs` | Avvio e opzioni della finestra |
| `ui/src/backend.rs` | Thread che invoca il CLI, tipi del JSON, accorpamento delle scritture |
| `ui/src/app.rs` | Finestra: barra, sezioni, righe dei controlli, dialoghi di conferma |
| `ui/src/layout.rs` | Nomi mostrati, raggruppamento in sezioni, unità di misura, testi dei suggerimenti |
| `ui/src/widgets.rs` | Interruttore, pad pan/tilt, selettore segmentato, pulsanti e conferme dei dialoghi |
| `ui/src/daemon.rs` | Processo residente: icona nella tray, apertura della finestra, ripristino del profilo |
| `ui/src/settings.rs` | Impostazioni condivise tra finestra e tray, avvio al login |
| `ui/src/flatpak.rs` | Riconosce la sandbox Flatpak e chiede l'avvio al login al portale Background |
| `ui/src/profiles.rs` | Profili: file JSON, ordine di applicazione, confronto con lo stato attuale |
| `ui/src/preview.rs` | Thread dell'anteprima: decodifica i fotogrammi e li passa alla finestra |
| `ui/src/capture.rs` | Cattura V4L2 in MJPEG con buffer mappati in memoria, senza librerie esterne |
| `ui/src/theme.rs` | Colori, raggi, spaziature, dimensioni di righe e dialoghi |
| `ui/src/window.rs` | Dimensione della finestra ricordata tra un avvio e l'altro |

Il thread del backend rilegge lo stato ogni 2 secondi e dopo ogni scrittura; così rileva anche il
collegamento e lo scollegamento della camera. Le scritture in coda per lo stesso controllo vengono
accorpate tenendo solo l'ultima, quindi trascinare uno slider non accumula processi.

Gli errori del CLI vengono classificati (`backend::Problem`): strumento non avviabile, permesso negato
sul device, altro. Finché la camera non risponde, la finestra mostra al posto dei controlli la
spiegazione e il rimedio. Una scrittura rifiutata arriva come evento a sé e riporta il controllo al
valore letto dalla camera. `hdr` e `anti_flicker`, che la camera non sa rileggere, mostrano l'ultimo
valore la cui scrittura è andata a buon fine.

L'anteprima apre la camera per conto suo, a 1280x720 MJPEG e 30 fps, solo mentre è accesa:
spegnendola il thread termina e il device viene rilasciato. I controlli continuano a passare dal CLI,
che può scrivere anche mentre l'anteprima trasmette. `capture.rs` ridefinisce le strutture di
`linux/videodev2.h` e ne verifica le dimensioni in compilazione: vale solo per Linux a 64 bit.

### Due processi: tray e finestra

Avviato senza opzioni, il programma diventa il processo residente: registra l'icona nella tray
(protocollo StatusNotifierItem via D-Bus, crate `ksni`) e apre la finestra come processo figlio,
rilanciando sé stesso con `--window`. Chiudere la finestra termina solo il figlio. Questa scelta
evita di nascondere una finestra, cosa che su Wayland non è supportata, e libera memoria e camera
quando la finestra è chiusa.

- **Una sola istanza.** Il processo residente ascolta su un socket Unix in `$XDG_RUNTIME_DIR`. Un
  secondo avvio gli chiede di mostrare la finestra ed esce.
- **Senza tray.** Se il desktop non offre una tray, il processo termina quando la finestra si chiude.
- **Ripristino.** Ogni 2 secondi il processo controlla se la camera è presente; quando compare
  applica il profilo in uso, se l'opzione è attiva. Con `--hidden` lo fa anche all'avvio.
- **Impostazioni.** `~/.config/anker-c200/settings.json` contiene tema, comportamento alla chiusura,
  ripristino automatico e nome del profilo in uso. Lo scrivono entrambi i processi; la finestra lo
  rilegge quando cambia, così un profilo applicato dalla tray compare anche lì.
- **Dimensione della finestra.** `~/.config/anker-c200/window.json` contiene altezza, larghezza con e
  senza anteprima e stato dell'anteprima. Lo scrive solo la finestra, quando la dimensione smette di
  cambiare e alla chiusura. Sezioni aperte e larghezza del pannello dei controlli sono invece nella
  memoria di egui, salvata da eframe in `~/.local/share/anker-c200-ui/`.
- **Errori senza finestra.** Il processo residente segnala gli errori con una notifica del desktop
  (`org.freedesktop.Notifications` via `zbus`), oltre che su stderr.
- **Avvio al login.** L'opzione crea `~/.config/autostart/anker-c200-ui.desktop`, che lancia il
  programma con `--hidden`. Il file contiene il percorso dell'eseguibile al momento dell'attivazione.
  Dentro Flatpak la voce la crea il portale Background; le differenze della sandbox sono in
  `build-e-release.md`.

### Profili

Un profilo è un file `~/.config/anker-c200/profiles/<nome>.json` (o sotto `$XDG_CONFIG_HOME`) con i
valori dei controlli mostrati nella finestra:

```json
{ "name": "Desk", "controls": { "brightness": 60, "zoom_absolute": 200 } }
```

Regole di applicazione (`profiles::plan`):

- Ordine: prima interruttori e modalità, poi lo zoom, poi gli altri valori, infine pan e tilt.
- Un valore manuale (temperatura, fuoco, tempo di esposizione) viene scritto solo se nel profilo il
  suo automatismo è spento.
- I valori già uguali a quelli della camera non vengono riscritti, tranne `hdr` e `anti_flicker`
  che non si rileggono.
- `hdr` e `anti_flicker` entrano nel profilo solo se sono stati impostati dalla finestra, perché
  altrimenti il loro valore non è noto.
- Un controllo assente sulla camera viene saltato e segnalato. Lo stesso vale per il ritorno
  all'esposizione automatica, che la camera non permette.

Il nome del profilo in uso è ricordato in `settings.json`. Aprendo la finestra non viene riapplicato:
lo riapplica solo il processo residente, al collegamento della camera o all'avvio con `--hidden`.

I valori scelti nella finestra e non ancora confermati dalla camera sono tenuti a parte e mostrati
al posto di quelli letti: se dopo la scrittura la camera riporta un valore diverso, la riga di stato
lo segnala.

## Livelli

```
c200_fov_cli.c   (CLI: argomenti, stampa, VIDIOC_G_CTRL / VIDIOC_S_CTRL)
      |
      +--> c200_controls.c   (nome -> tipo + id)
      +--> c200_fov.c        (preset FOV)  --> c200_vendor.c
      +--> c200_vendor.c     (UVCIOC_CTRL_QUERY sulla unit 0x06)
```

### `c200_controls` — il registro

Un array statico `C200_CONTROLS[]` di `struct c200_control_info { name, kind, id, description }`.
È l'unico punto in cui si elencano i controlli: per aggiungerne uno basta una riga.

`kind` decide come il controllo viene letto, scritto e interpretato:

| `kind` | Trasporto | Significato di `id` | Valore accettato |
| --- | --- | --- | --- |
| `VENDOR_BOOL` | Extension Unit | selector | `on/off`, `1/0`, `true/false`, `yes/no` |
| `VENDOR_U8` | Extension Unit | selector | intero 0–255 |
| `VENDOR_FOV` | Extension Unit | selector (`0x10`) | `narrow`, `medium`, `wide` o intero |
| `V4L2_BOOL` | V4L2 | `V4L2_CID_*` | come `VENDOR_BOOL` |
| `V4L2_INT` | V4L2 | `V4L2_CID_*` | intero |
| `V4L2_MENU` | V4L2 | `V4L2_CID_*` | indice intero della voce |

Funzioni: `c200_find_control(name)` (ricerca lineare, senza distinzione maiuscole/minuscole),
`c200_all_controls(&count)`, `c200_parse_bool`, `c200_format_bool`.

### `c200_vendor` — Extension Unit

Incapsula `ioctl(fd, UVCIOC_CTRL_QUERY, ...)` sulla unit `0x06`. Espone get/set per `bool`, `u8`
e `u16` a un offset dato. Dettagli in [protocollo-vendor.md](protocollo-vendor.md).

### `c200_fov` — FOV

`c200_fov_get/set` delegano a `c200_vendor_get/set_u16` (selector `0x10`, offset 2).
Il resto sono funzioni pure: `c200_fov_parse_value` (preset o numero),
`c200_fov_describe_value` (`"95 (wide)"`), più `encode_set_payload` / `decode_payload`.

### `c200_fov_cli` — il programma

Contiene `main()`, le due funzioni V4L2 (`v4l2_get_value`, `v4l2_set_value`) e i due dispatcher
`handle_get_control` / `handle_set_control`, ciascuno uno `switch` su `kind`.

## Flusso di un comando

`anker-powerconf-c200-linux-tools [--device /dev/videoN] set hdr on`

1. Legge le opzioni `--device` e `--json`.
2. Risolve `get-fov` / `set-fov` come alias di `get fov` / `set fov`.
3. Cerca il controllo nel registro; se non esiste esce con codice 2.
4. Apre il device in `O_RDWR`.
5. `handle_set_control`: converte il testo secondo `kind` ed esegue l'ioctl.
6. `handle_get_control`: rilegge il valore e lo stampa su stdout.
7. Chiude il device.

`list-controls` non apre il device: stampa solo la tabella statica (nome e descrizione).

### Comandi per l'uso da programma

| Comando | Output |
| --- | --- |
| `list-devices` | Le C200 collegate, una per riga; con `--json` un array `[{"path","name"}]` |
| `dump` | Tutti i controlli in JSON, con una sola apertura del device |
| `--json get <controllo>` | L'oggetto JSON del singolo controllo |
| `--json set <controllo> <valore>` | Il `dump` completo dopo la scrittura, perché altri controlli possono essere cambiati |

Senza `--device` viene usata la prima C200 trovata in sysfs (nodo con `index` 0); se non ce n'è
nessuna si ricade su `/dev/video0`.

Ogni controllo nel JSON ha `name`, `source` (`vendor` o `v4l2`), `type` (`bool`, `int`, `choice`),
`description` e `available`. Se disponibile ha anche `value` e, secondo il tipo, `min`/`max`/`step`
oppure `choices` (`[{"value","label"}]`). I controlli V4L2 aggiungono `default` e `inactive`.
Un controllo a cui il device non risponde ha `available: false` e nessun altro campo.

### Codici di uscita e output

| Codice | Significato |
| --- | --- |
| 0 | Successo; su stdout c'è una sola riga con il valore |
| 1 | Errore di I/O (apertura device o ioctl); messaggio su stderr con `strerror(errno)` |
| 2 | Uso scorretto o controllo sconosciuto |

Formato del valore su stdout: `on`/`off` per i booleani, un intero per gli altri,
`95 (wide)` per i preset FOV noti.

## Limiti e osservazioni

Rilevanti per la UI:

- **Un processo per operazione.** Ogni lettura o scrittura è un avvio del binario.
- **Nessun controllo sul successo reale della scrittura.** Alcuni controlli Anker accettano la
  scrittura senza applicarla (vedi [controlli.md](controlli.md#comportamenti-verificati-sul-device)):
  bisogna confrontare il valore riletto con quello richiesto.
- **`vertical_screen` non è disponibile sull'unità di prova** (vedi
  [protocollo-vendor.md](protocollo-vendor.md#selettori)).

Qualità del codice:

- `c200_fov_encode_set_payload` e `c200_fov_decode_payload` sono usate solo dai test; la logica
  reale è duplicata in `c200_vendor_set_u16`.
- `C200_FOV_PAYLOAD_SIZE` e `C200_VENDOR_MAX_PAYLOAD_SIZE` valgono 64, ma il device dichiara 60;
  il codice usa correttamente la lunghezza letta con `GET_LEN`.
- `c200_fov_describe_value` restituisce un buffer statico: non è rientrante.
- `parse_i32` converte da `long` a `int32_t` senza controllare l'overflow.
- I test non coprono il parsing degli argomenti né gli ioctl, che richiedono la camera.
- Il link alle release nel README punta ancora al repository originale.
