# Protocollo dei controlli Anker

I controlli che l'app ufficiale AnkerWork usa e che Linux non espone come controlli V4L2 passano
da una **Extension Unit UVC**. Il codice relativo è in [src/c200_vendor.c](../src/c200_vendor.c).

## Identificazione

| Campo | Valore |
| --- | --- |
| USB VID:PID | `291a:3369` |
| Unit ID | `0x06` |
| GUID | `{41769ea2-04de-e347-8b2b-f4341aff003b}` |
| `bmControls` | `0x00 0xf8 0x27` |
| Lunghezza di ogni controllo (`GET_LEN`) | 60 byte |
| `GET_INFO` | `0x03` (supporta GET e SET) |

## Trasporto

Ogni operazione è un `ioctl(fd, UVCIOC_CTRL_QUERY, &q)` con `struct uvc_xu_control_query`:

```c
struct uvc_xu_control_query {
    __u8  unit;      // 0x06
    __u8  selector;  // quale controllo
    __u8  query;     // UVC_GET_LEN, UVC_GET_CUR, UVC_SET_CUR, ...
    __u16 size;      // lunghezza del payload
    __u8 *data;
};
```

Il nodo da usare è quello video principale (`/dev/video0`, `index0`). Il driver `uvcvideo`
rifiuta la richiesta se `size` non coincide con la lunghezza dichiarata dal device: per questo
il codice legge sempre la lunghezza prima.

### Lettura

1. `UVC_GET_LEN` (2 byte, little-endian) → 60. Errore `EMSGSIZE` se 0 o maggiore di 64.
2. `UVC_GET_CUR` con quella lunghezza.

### Scrittura

1. `UVC_GET_LEN` e `UVC_GET_CUR`, usati solo per ottenere la lunghezza.
2. Payload azzerato, si impostano i byte significativi.
3. `UVC_SET_CUR`.

Il payload letto viene scartato: gli altri byte del controllo vengono riscritti a zero.

## Formato dei payload

| Tipo | Scrittura | Lettura |
| --- | --- | --- |
| bool | byte 0 = `0x01` / `0x00` | vero se byte 0 == `0x01` |
| u8 | byte 0 = valore | byte 0 |
| u16 (FOV) | byte 0 = `0x00`, byte 1 = `0x01`, byte 2–3 = valore little-endian | byte 2–3 |

Esempi letti dal device (primi 8 byte di 60):

| Controllo | Payload | Interpretazione |
| --- | --- | --- |
| `fov` (`0x10`) | `00 00 5f 00 00 5a 00 00` | 0x005f = 95 (wide). Il byte 5 (`0x5a` = 90) ha significato ignoto |
| `horizontal_flip` (`0x11`) | `00 00 00 00 00 00 00 00` | off |
| `anti_flicker` (`0x12`) | `32 00 00 00 00 00 00 00` | 50 |
| `hdr` (`0x13`) | `01 00 00 00 00 00 00 00` | on |

In scrittura il FOV vuole `00 01` nei primi due byte; in lettura quei byte tornano a `00 00`.

## Selettori

`bmControls` = `0x00 0xf8 0x27` dichiara i selettori `0x0c`–`0x10`, `0x11`–`0x13` e `0x16`.

| Selector | Stato | Uso |
| --- | --- | --- |
| `0x0a` | Non dichiarato, `ENOENT` | `vertical_screen` nel CLI: non funziona su questa unità |
| `0x0c` | Dichiarato, non risponde a `GET_LEN` | Ignoto |
| `0x0d` | Risponde, 60 byte | Ignoto |
| `0x0e` | Dichiarato, non risponde a `GET_LEN` | Ignoto |
| `0x0f` | Risponde, 60 byte | Ignoto |
| `0x10` | Risponde, 60 byte | `fov` |
| `0x11` | Risponde, 60 byte | `horizontal_flip` |
| `0x12` | Risponde, 60 byte | `anti_flicker` |
| `0x13` | Risponde, 60 byte | `hdr` |
| `0x16` | Risponde, 60 byte | Ignoto |

`vertical_screen` (`0x0a`) è indicato come confermato nel README originale, quindi è probabile
che dipenda dalla revisione firmware o hardware. La UI deve trattarlo come opzionale:
provare a leggerlo e nasconderlo se fallisce.

I selettori ignoti (`0x0d`, `0x0f`, `0x16`) non sono stati letti né scritti.

## Note dal reverse engineering originale

- Il codice macOS di Anker usa un buffer di 64 byte per il FOV; Linux riporta 60 e l'ioctl deve
  usare 60.
- `.gitignore` esclude `captures/`, `extracted/`, `tools/` e gli installer AnkerWork: il materiale
  di analisi dell'autore originale non è nel repository.
