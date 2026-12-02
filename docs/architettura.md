# Architettura del codice

## Struttura del repository

```
src/
  c200_fov_cli.c     301 righe  main(), parsing argomenti, get/set, controlli V4L2
  c200_controls.c     75 righe  tabella dei controlli, parsing dei booleani
  c200_controls.h     29 righe
  c200_vendor.c      166 righe  ioctl verso la Extension Unit UVC (controlli Anker)
  c200_vendor.h       17 righe
  c200_fov.c          84 righe  controllo FOV: preset, parsing, formattazione
  c200_fov.h          20 righe
tests/
  test_c200_fov.c     66 righe  test delle funzioni pure del FOV
scripts/
  package-release.sh            build + tarball + sha256
.github/workflows/              build.yml, create-tag.yml, release.yml
Makefile
```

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

1. Legge `--device` (default `/dev/video0`).
2. Risolve `get-fov` / `set-fov` come alias di `get fov` / `set fov`.
3. Cerca il controllo nel registro; se non esiste esce con codice 2.
4. Apre il device in `O_RDWR`.
5. `handle_set_control`: converte il testo secondo `kind` ed esegue l'ioctl.
6. `handle_get_control`: rilegge il valore e lo stampa su stdout.
7. Chiude il device.

`list-controls` non apre il device: stampa solo la tabella statica (nome e descrizione).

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

- **Nessuna informazione sui range.** Il CLI non interroga mai min/max/step/default né le voci
  dei menu. Un valore fuori range viene rifiutato dal kernel (`ERANGE`/`EINVAL`).
- **Nessun output strutturato.** Solo testo, un valore per invocazione. Leggere tutti i 21
  controlli richiede 21 processi.
- **Nessuna ricerca automatica del device.** Il default è `/dev/video0`. La C200 crea due nodi:
  solo il primo (`index0`) accetta i controlli, il secondo è il nodo dei metadati e risponde
  `Inappropriate ioctl for device`. Il percorso stabile è
  `/dev/v4l/by-id/usb-Anker_PowerConf_C200_*-video-index0`.
- **Nessun controllo che il device sia una C200.** VID:PID non viene verificato.
- **`vertical_screen` non funziona sull'unità di prova**: `get` fallisce con `ENOENT`
  (vedi [protocollo-vendor.md](protocollo-vendor.md#selettori)).
- **Controlli inattivi.** `white_balance_temperature`, `exposure_time_absolute` e
  `focus_absolute` sono inattivi finché il rispettivo automatismo è acceso; il CLI non lo segnala.

Qualità del codice:

- `c200_fov_encode_set_payload` e `c200_fov_decode_payload` sono usate solo dai test; la logica
  reale è duplicata in `c200_vendor_set_u16`.
- `C200_FOV_PAYLOAD_SIZE` e `C200_VENDOR_MAX_PAYLOAD_SIZE` valgono 64, ma il device dichiara 60;
  il codice usa correttamente la lunghezza letta con `GET_LEN`.
- `c200_fov_describe_value` restituisce un buffer statico: non è rientrante.
- `parse_i32` converte da `long` a `int32_t` senza controllare l'overflow.
- I test coprono solo le funzioni pure del FOV; nulla su registro, booleani o CLI.
- Il link alle release nel README punta ancora al repository originale.
