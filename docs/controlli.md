# Controlli

Valori letti da una C200 reale il 2026-12-02 (vedi [README.md](README.md#come-sono-stati-ricavati-i-dati)).
"Attuale" è lo stato della camera al momento della lettura, non un default.

## Controlli proprietari Anker (Extension Unit)

| Nome | Selector | Tipo | Valori | Attuale | Note |
| --- | --- | --- | --- | --- | --- |
| `fov` | `0x10` | preset | `65` narrow, `78` medium, `95` wide | 95 | Accetta anche un intero qualsiasi 0–65535; l'effetto dei valori non preset non è documentato |
| `hdr` | `0x13` | bool | on / off | on | Scrivibile solo in streaming; la rilettura dà sempre `on` |
| `horizontal_flip` | `0x11` | bool | on / off | off | Specchia l'immagine. Scrivibile solo durante lo streaming |
| `anti_flicker` | `0x12` | u8 | `50`, `60` | 50 | Frequenza in Hz. Scrivibile solo in streaming; rilettura non affidabile |
| `vertical_screen` | `0x0a` | bool | on / off | — | **Non disponibile sull'unità di prova** (`ENOENT`) |

Il device non dichiara min/max/default utili per questi controlli (`GET_MIN` restituisce tutti zeri,
`GET_MAX` tutti `0xff`): i valori ammessi vanno fissati nel codice della UI.

## Controlli standard V4L2

| Nome | Tipo | Min | Max | Step | Default | Attuale | Note |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `brightness` | int | 0 | 100 | 1 | 50 | 50 | |
| `contrast` | int | 0 | 100 | 1 | 50 | 50 | |
| `saturation` | int | 0 | 100 | 1 | 50 | 50 | |
| `hue` | int | 0 | 3 | 1 | 1 | 0 | Solo 4 valori |
| `sharpness` | int | 0 | 100 | 1 | 50 | 50 | |
| `gamma` | int | 0 | 800 | 1 | 400 | 400 | |
| `white_balance_automatic` | bool | | | | on | on | |
| `white_balance_temperature` | int | 2300 | 6500 | 1 | 4500 | 4052 | Inattivo se `white_balance_automatic` è on |
| `power_line_frequency` | menu | 0 | 2 | | 0 | 1 | `0` Disabled, `1` 50 Hz, `2` 60 Hz |
| `auto_exposure` | menu | 0 | 3 | | 0 | 0 | Vedi nota sotto |
| `exposure_time_absolute` | int | 1 | 1000 | 1 | 156 | 156 | Inattivo con esposizione automatica |
| `focus_automatic_continuous` | bool | | | | on | on | |
| `focus_absolute` | int | 300 | 650 | 1 | 300 | 419 | Inattivo se l'autofocus è on |
| `zoom_absolute` | int | 100 | 400 | 1 | 100 | 100 | Zoom digitale 1x–4x; indipendente da `fov` |
| `pan_absolute` | int | -36000 | 36000 | 3600 | 0 | 0 | 21 posizioni; ha effetto solo con zoom > 100 |
| `tilt_absolute` | int | -36000 | 36000 | 3600 | 0 | 0 | Come `pan_absolute` |

### Nota su `auto_exposure`

Verificato scrivendo sul device: **solo il valore `1` (manuale) è accettato**. `0`, `2` e `3`
vengono rifiutati con `EINVAL`, perché la camera dichiara al driver il solo modo manuale.
La camera però si accende in modo automatico (valore letto `0`).

Conseguenza: una volta passati al manuale **non si può tornare all'automatico via V4L2**; serve
scollegare e ricollegare la camera (verificato: dopo il ricollegamento il valore letto è di nuovo `0`).
Le altre impostazioni invece si conservano allo scollegamento. La UI deve avvisare prima di attivare l'esposizione manuale.
Resta da capire come l'app ufficiale torni all'automatico (probabilmente con un selettore vendor).

### Dipendenze tra controlli

| Controllo manuale | Diventa attivo quando |
| --- | --- |
| `white_balance_temperature` | `white_balance_automatic` = off |
| `exposure_time_absolute` | `auto_exposure` = manuale |
| `focus_absolute` | `focus_automatic_continuous` = off |

Il kernel segnala lo stato con il flag `V4L2_CTRL_FLAG_INACTIVE` (`0x0010`) di `VIDIOC_QUERYCTRL`.
La UI dovrebbe disabilitare lo slider corrispondente e rileggere i flag dopo ogni cambio
dell'automatismo.

### Sovrapposizione `anti_flicker` / `power_line_frequency`

Esistono due controlli per lo stesso scopo: quello Anker (`anti_flicker` = 50) e quello standard
(`power_line_frequency` = 1, cioè 50 Hz). Sono indipendenti: cambiare l'uno non modifica l'altro.

## Comportamenti verificati sul device

Prove del 2026-12-02 e 2026-12-03: ogni controllo è stato portato agli estremi mentre un'altra
applicazione mostrava l'anteprima, misurando l'effetto sull'immagine.

| Controllo | Effetto sull'immagine | Note |
| --- | --- | --- |
| `brightness` | Forte | |
| `saturation` | Forte | |
| `contrast` | Debole | Differenza appena visibile tra 0 e 100 |
| `sharpness` | Debole | Leggero aumento dei bordi a 100 |
| `gamma` | Anomalo | A 0 e a 800 compare un alone giallastro sulle zone chiare; pulito solo a 400. Nascosto nella UI |
| `hue` | **Nessuno** | La scrittura è accettata e riletta, l'immagine non cambia. Nascosto nella UI |
| `power_line_frequency` | Nessuno visibile | Atteso: agisce solo sullo sfarfallio di luci a 50/60 Hz |
| `exposure_time_absolute` | Forte | Solo in esposizione manuale |
| `auto_exposure` | — | Accetta solo `1` (manuale); vedi nota sopra |
| `white_balance_automatic` + `white_balance_temperature` | Forte | 2300 molto blu, 6500 molto caldo |
| `focus_automatic_continuous` + `focus_absolute` | Visibile | |
| `zoom_absolute` | Funziona | |
| `pan_absolute` | Funziona | Valori positivi spostano l'inquadratura a destra |
| `tilt_absolute` | Funziona | Valori positivi spostano l'inquadratura in alto |
| `fov` | Funziona | Anche a camera ferma |
| `horizontal_flip` | Funziona | **Solo in streaming**; a camera ferma la scrittura è ignorata |
| `hdr` | Funziona | **Solo in streaming**. La rilettura dà sempre `on`, anche quando è spento |
| `anti_flicker` | Nessuno visibile | In streaming accetta 50 e 60; la rilettura non è affidabile |

I controlli V4L2 si possono scrivere anche mentre un'altra applicazione usa la camera.

### Rilettura dei controlli Anker

`GET_CUR` sui selettori Anker non riflette lo stato reale: per `hdr` il byte 0 resta `01` in ogni
caso, per `anti_flicker` torna a `00` dopo altre scritture. Solo `fov` e `horizontal_flip` si
rileggono correttamente. Di conseguenza la UI tratta `hdr` e `anti_flicker` come controlli a sola
scrittura: mostra l'ultimo valore che ha scritto e non quello letto dalla camera.

Formati video disponibili: MJPEG e H.264 fino a 2560x1440, YUYV fino a 640x480.
