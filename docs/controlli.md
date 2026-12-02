# Controlli

Valori letti da una C200 reale il 2026-12-02 (vedi [README.md](README.md#come-sono-stati-ricavati-i-dati)).
"Attuale" è lo stato della camera al momento della lettura, non un default.

## Controlli proprietari Anker (Extension Unit)

| Nome | Selector | Tipo | Valori | Attuale | Note |
| --- | --- | --- | --- | --- | --- |
| `fov` | `0x10` | preset | `65` narrow, `78` medium, `95` wide | 95 | Accetta anche un intero qualsiasi 0–65535; l'effetto dei valori non preset non è documentato |
| `hdr` | `0x13` | bool | on / off | on | |
| `horizontal_flip` | `0x11` | bool | on / off | off | Specchia l'immagine |
| `anti_flicker` | `0x12` | u8 | 0–255 accettati dal CLI | 50 | Il valore letto è `50`: verosimilmente la frequenza in Hz (50/60). Valori validi da verificare |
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

Il driver dichiara il range 0–3 e il valore attuale è `0`, ma interrogando le voci del menu
risponde solo l'indice `1` ("Manual Mode"). Nello standard UVC i valori sono `0` automatico,
`1` manuale, `2` priorità tempi, `3` priorità diaframma. Quali siano davvero accettati dalla C200
va verificato scrivendo sul device prima di esporli nella UI.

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
(`power_line_frequency` = 1, cioè 50 Hz). Non è noto se la camera li tenga sincronizzati.
