# Roadmap

Piano di sviluppo dell'interfaccia grafica per la Anker PowerConf C200, organizzato in iterazioni
brevi: ognuna termina con qualcosa di funzionante e dimostrabile sulla camera reale.

## Decisioni di progetto

Prese il 2026-12-02. Sostituiscono le raccomandazioni di [ui-proposta.md](ui-proposta.md) dove differiscono.

| Tema | Decisione |
| --- | --- |
| Linguaggio e toolkit | Rust con egui/eframe |
| Backend | Il CLI in C, esteso con output JSON e ricerca automatica della camera; la UI invoca il binario |
| Lingua dell'interfaccia | Inglese |
| Layout | Anteprima a sinistra, pannello dei controlli a destra |
| Anteprima video | Attivabile con un pulsante; quando è spenta la finestra si restringe al solo pannello |
| Pannello | Sezioni richiudibili in colonna scorrevole; lo stato aperto/chiuso viene ricordato |
| Barra superiore | Selettore device, menu profili con Save/Delete, pulsante anteprima, reset, impostazioni |
| Controlli numerici | Slider con campo numerico modificabile e reset del singolo controllo |
| Pan e tilt | Pad 2D con pulsante "Center" |
| Controlli dipendenti | Visibili ma disabilitati in grigio, con suggerimento sull'automatismo da spegnere |
| Applicazione dei valori | Immediata, con ritardo anti-raffica durante il trascinamento |
| Tema | Segue il sistema, con selettore manuale nelle impostazioni |
| Stile | Sobrio, superfici neutre, angoli arrotondati, un solo accento azzurro Anker |
| Funzioni extra | Profili salvati, ripristino automatico, icona nella tray, reset ai default |
| Chiusura finestra | L'app resta nella tray; comportamento disattivabile nelle impostazioni |
| Ripristino automatico | Dall'app residente in tray, al login e al collegamento della camera; senza root |
| Distribuzione | Tarball, `.deb`, AppImage, Flatpak |

### Schema della finestra

```
Anteprima accesa
+--------------------------------------------------------------+
| C200 v | Profile: [Office v] [Save] [Delete] |  [>] [R] [*]  |
+-------------------------------+------------------------------+
|                               | v Framing                    |
|                               |   FOV   [65] [78] [(95)]     |
|                               |   Zoom  ----o------ [100] <  |
|           PREVIEW             |   Pan / Tilt       [Center]  |
|                               |   +----------------+         |
|                               |   |       o        |         |
|                               |   +----------------+         |
|                               |   Mirror            ( o)     |
|                               | v Image                      |
|                               |   Brightness --o--- [ 50] <  |
|                               | > Exposure                   |
|                               | > White balance              |
|                               | > Focus                      |
|                               | > Flicker                    |
+-------------------------------+------------------------------+
| Connected: /dev/video0                                       |
+--------------------------------------------------------------+

Anteprima spenta: resta solo la colonna di destra con barra e riga di stato.
```

`[>]` anteprima, `[R]` reset ai default, `[*]` impostazioni, `<` reset del singolo controllo.

### Sezioni e controlli

| Sezione | Controlli |
| --- | --- |
| Framing | `fov`, `zoom_absolute`, `pan_absolute` + `tilt_absolute` (pad 2D), `horizontal_flip`, `vertical_screen` (solo se disponibile) |
| Image | `brightness`, `contrast`, `saturation`, `sharpness`, `hdr` |
| Exposure | `auto_exposure`, `exposure_time_absolute` |
| White balance | `white_balance_automatic`, `white_balance_temperature` |
| Focus | `focus_automatic_continuous`, `focus_absolute` |
| Flicker | `power_line_frequency`, `anti_flicker` |

## Scelte tecniche

| Ambito | Scelta | Note |
| --- | --- | --- |
| Struttura | Crate Rust in `ui/`, binario `anker-c200-ui`; il C resta in `src/` | Il `Makefile` continua a produrre il CLI |
| Colloquio con il CLI | Processo figlio, JSON su stdout | Thread dedicato: la UI non si blocca mai su un ioctl |
| Anteprima | Cattura V4L2 MJPEG e decodifica in Rust, disegnata come texture egui | Nessuna dipendenza da GStreamer |
| Tray | Protocollo StatusNotifierItem via D-Bus (crate `ksni`) | Nativo su KDE Plasma, senza GTK |
| Rilevamento camera | Osservazione di `/dev/v4l/by-id/` | Nessuna dipendenza da libudev |
| Profili e impostazioni | File in `~/.config/anker-c200/` | Un file per profilo, leggibile e modificabile a mano |
| Avvio al login | File `.desktop` in `~/.config/autostart/` con `--hidden` | Creato e rimosso dalle impostazioni |

## Definizione di "fatto"

Una storia è conclusa quando:

- funziona sulla C200 reale, non solo in compilazione;
- `make test` e `cargo test` passano, `cargo clippy` non segnala warning;
- gli errori del device sono mostrati all'utente e non fanno cadere l'applicazione;
- la documentazione in `docs/` è aggiornata se il comportamento descritto è cambiato.

## Stato

Aggiornato al 2026-12-03.

| Iterazione | Stato |
| --- | --- |
| 0 — Verifiche e fondamenta | Completata. La camera conserva le impostazioni allo scollegamento e torna all'esposizione automatica |
| 1 — CLI come backend | Completata, con una differenza: `--json set` restituisce il `dump` completo |
| 2 — Prima versione utilizzabile | Completata |
| 3 — Grafica e rifinitura | Completata |
| 4 — Anteprima video | Completata: 1280x720 a 30 fps, controlli scrivibili durante il video, camera rilasciata allo spegnimento. La finestra non cambia larghezza se il gestore delle finestre la impone |
| 5 — Profili | Completata |
| 6 — Tray e ripristino automatico | Scritta e verificata su KDE Wayland, tranne il ripristino allo scollegamento fisico e la finestra delle impostazioni, da provare a mano. Un secondo avvio riapre la finestra se è chiusa, ma non può portarla in primo piano se è già aperta: Wayland non lo consente |
| 7 — Pacchetti nativi | Scritta. Tarball e `.deb` amd64 costruiti e controllati in locale. Pubblicati con la release `v0.1.0`; l'AppImage x86_64 è stata provata. Da provare: installazione del `.deb` con `apt` e i pacchetti arm64 |
| 8 — Flatpak | Scritta e verificata su KDE Wayland per x86_64: build senza rete, controlli e anteprima nella sandbox, tray, avvio al login tramite il portale Background. Il bundle è pubblicato con la release `v0.1.0`. Flathub: valutato, non inviato; vedi `build-e-release.md` |
| 9 — Rifinitura UI/UX | Scritta. Verificata con le schermate (`--screenshot`) su camera reale: schermate di errore, barra dei profili e dialoghi, controlli in tema chiaro e scuro, anteprima affiancata e sovrapposta. Da provare a mano tutto ciò che richiede clic o tastiera: dialogo delle modifiche non salvate, gestione dei profili, reset, frecce sul pad, scorciatoie, divisore, schermo intero, ridimensionamento ricordato, notifiche dalla tray |

Esiti delle verifiche dell'iterazione 0: [controlli.md](controlli.md#comportamenti-verificati-sul-device).
Hanno cambiato il progetto in tre punti:

- `auto_exposure` si può solo portare a manuale: la UI chiede conferma e non offre il ritorno all'automatico.
- `hdr`, `horizontal_flip` e `anti_flicker` hanno effetto solo mentre la camera trasmette: con l'anteprima
  integrata (iterazione 4) accesa funzioneranno sempre.
- `hdr` e `anti_flicker` non si rileggono dalla camera: la UI ricorda l'ultimo valore scritto.
- `hue` e `gamma` sono nascosti: il primo non ha effetto, il secondo produce solo un artefatto.

## Iterazioni

### Iterazione 0 — Verifiche e fondamenta

Obiettivo: togliere le incognite che possono cambiare il progetto prima di scrivere la UI.

| Storia | Criterio di accettazione |
| --- | --- |
| Sapere quali valori di `auto_exposure` accetta la camera | Tabella dei valori accettati e rifiutati in [controlli.md](controlli.md) |
| Sapere quali valori di `anti_flicker` sono validi e se è legato a `power_line_frequency` | Come sopra |
| Sapere se le impostazioni sopravvivono allo scollegamento | Esito documentato per controlli Anker e V4L2 |
| Sapere se i controlli si possono cambiare mentre la camera trasmette | Provato con un'altra app in streaming e con cattura dallo stesso processo |
| Sapere se eframe può nascondere e riaprire la finestra su KDE Wayland | Prototipo minimo con icona tray che mostra e nasconde la finestra |
| Avere lo scheletro del progetto Rust | `cargo run` apre una finestra vuota; CI esegue `cargo build`, `test`, `clippy` |

Dimostrazione: documento dei risultati e finestra vuota avviabile.

### Iterazione 1 — CLI come backend

Obiettivo: il CLI fornisce alla UI tutto ciò che serve, in forma interpretabile.

| Storia | Criterio di accettazione |
| --- | --- |
| Leggere tutti i controlli in una chiamata | `dump --json` restituisce per ogni controllo nome, tipo, valore, min, max, step, default, voci di menu, `inactive`, `available` |
| Trovare la camera senza indicare il device | Senza `--device` viene scelto il nodo `index0` della camera con VID:PID `291a:3369`; errore chiaro se assente |
| Elencare le camere collegate | `list-devices --json` |
| Ricevere l'esito di una scrittura in JSON | `set --json` restituisce il valore riletto e i flag aggiornati dei controlli dipendenti |
| Controllo non supportato gestito senza errore | `vertical_screen` risulta `available: false` sull'unità di prova |
| Compatibilità | I comandi e l'output testuale esistenti restano invariati |

Dimostrazione: `dump --json` sulla camera reale; test per la serializzazione JSON.

### Iterazione 2 — Prima versione utilizzabile

Obiettivo: regolare tutti i parametri dalla finestra.

| Storia | Criterio di accettazione |
| --- | --- |
| Vedere tutti i controlli raggruppati | Sei sezioni richiudibili generate dai dati di `dump --json` |
| Modificare un valore e vederne subito l'effetto | Slider, interruttori e menu scrivono sulla camera entro 100 ms dal rilascio dell'ultimo movimento |
| Capire perché un controllo non è modificabile | I controlli inattivi sono in grigio con suggerimento; si riattivano spegnendo l'automatismo |
| Sapere se qualcosa va storto | Riga di stato con l'ultimo errore; il widget torna al valore reale |
| Usare l'app senza camera | Schermata "No camera found" con nuovo tentativo automatico al collegamento |
| Scegliere tra più camere | Selettore del device nella barra superiore |

Dimostrazione: sessione completa di regolazione guardando l'immagine in un'altra applicazione.

### Iterazione 3 — Grafica e rifinitura dei controlli

Obiettivo: l'interfaccia ha l'aspetto e il comportamento decisi.

| Storia | Criterio di accettazione |
| --- | --- |
| Tema coerente con il sistema | Chiaro e scuro seguono KDE; selettore manuale nelle impostazioni |
| Stile definito | Palette neutra, accento azzurro, angoli e spaziature uniformi definiti in un solo modulo |
| Inserire un valore esatto | Campo numerico accanto a ogni slider, validato su min, max e step |
| Scegliere il FOV con un clic | Tre pulsanti segmentati 65 / 78 / 95 con il valore attivo evidenziato |
| Spostare l'inquadratura | Pad 2D per pan e tilt con aggancio alle 21 posizioni e pulsante "Center"; disabilitato con zoom a 100 |
| Tornare ai valori di fabbrica | Reset del singolo controllo e reset globale con conferma |
| Usare la tastiera | Tab tra i controlli, frecce sugli slider |
| Ritrovare la finestra come l'avevo lasciata | Dimensione e sezioni aperte vengono ricordate |

Dimostrazione: confronto tra schermate in tema chiaro e scuro e schema di questo documento.

### Iterazione 4 — Anteprima video

Obiettivo: vedere l'effetto delle regolazioni senza aprire un'altra applicazione.

| Storia | Criterio di accettazione |
| --- | --- |
| Accendere e spegnere l'anteprima | Pulsante nella barra; la finestra si allarga e si restringe di conseguenza |
| Anteprima fluida | Almeno 25 fps a 720p senza rallentare i controlli |
| Lasciare libera la camera | Spegnendo l'anteprima il device viene rilasciato subito |
| Camera occupata da un'altra app | Messaggio chiaro nell'area video; i controlli restano utilizzabili |
| Proporzioni corrette | Il video mantiene il rapporto d'aspetto ridimensionando la finestra |

Dimostrazione: regolazione di fuoco e bilanciamento del bianco guardando l'anteprima integrata.

### Iterazione 5 — Profili

Obiettivo: salvare e richiamare insiemi di impostazioni.

| Storia | Criterio di accettazione |
| --- | --- |
| Salvare lo stato attuale con un nome | "Save" crea o sovrascrive un profilo in `~/.config/anker-c200/profiles/` |
| Richiamare un profilo | Selezionandolo dal menu tutti i valori vengono applicati nell'ordine corretto (prima gli automatismi, poi i manuali) |
| Sapere se ho modificato il profilo | Indicatore di modifiche non salvate accanto al nome |
| Rinominare ed eliminare | Disponibili dal menu, con conferma per l'eliminazione |
| Applicare un profilo da script | `apply <profilo>` nel CLI oppure opzione `--profile` della UI |
| Profilo con controlli non disponibili | I controlli assenti vengono saltati con un avviso, senza interrompere |

Dimostrazione: passaggio tra due profili con effetto visibile nell'anteprima.

### Iterazione 6 — Tray e ripristino automatico

Obiettivo: la camera è sempre configurata come voglio, senza aprire la finestra.

| Storia | Criterio di accettazione |
| --- | --- |
| Icona nell'area di notifica | Menu con profili, FOV, "Show window", "Quit" |
| Chiudere senza terminare | La chiusura nasconde la finestra; opzione nelle impostazioni per disattivarlo |
| Ripristino al collegamento | Ricollegando la camera il profilo attivo viene riapplicato entro pochi secondi |
| Ripristino al login | Opzione "Start at login" che avvia l'app nascosta nella tray |
| Una sola istanza | Un secondo avvio porta in primo piano la finestra esistente |
| Finestra delle impostazioni | Tema, comportamento alla chiusura, avvio al login, ripristino automatico |

Dimostrazione: scollegare e ricollegare la camera con la finestra chiusa e verificare i valori.

### Iterazione 7 — Pacchetti nativi

Obiettivo: installare l'applicazione senza compilare.

| Storia | Criterio di accettazione |
| --- | --- |
| Tarball con CLI e UI | `package-release.sh` include entrambi i binari, file `.desktop` e icona, per amd64 e arm64 |
| Pacchetto `.deb` | Installazione con `apt`, voce nel menu applicazioni, disinstallazione pulita |
| AppImage | Un file eseguibile che funziona su una distribuzione diversa da quella di build |
| Icona e metadati | Icona SVG propria, file `.desktop` e metainfo AppStream validi |
| Release automatica | Il workflow di release pubblica tutti gli artefatti con i checksum |
| Documentazione per gli utenti | README con schermate, istruzioni di installazione e link alle release del fork |

Dimostrazione: installazione del `.deb` su una macchina pulita.

### Iterazione 8 — Flatpak

Obiettivo: distribuzione tramite Flatpak.

| Storia | Criterio di accettazione |
| --- | --- |
| Manifest Flatpak | Build riproducibile con `flatpak-builder`, dipendenze Rust incluse offline |
| Accesso alla camera | Controlli e anteprima funzionano dentro la sandbox |
| Tray e avvio al login nella sandbox | Funzionanti tramite i portali, oppure limiti documentati |
| Pubblicazione | Bundle `.flatpak` allegato alle release; valutazione dell'invio a Flathub |

Dimostrazione: installazione ed esecuzione del bundle con camera collegata.

### Iterazione 9 — Rifinitura UI/UX

Obiettivo: togliere gli attriti emersi dall'uso, senza cambiare il layout deciso.

| Storia | Criterio di accettazione |
| --- | --- |
| Capire cosa non va e come rimediare | Permesso negato e strumento mancante hanno una schermata con il rimedio, al posto di "No camera found" |
| Vedere sempre il valore reale | Una scrittura rifiutata riporta il controllo al valore della camera; `hdr` e `anti_flicker` mostrano l'ultimo valore scritto |
| Riga di stato leggibile | Le conferme spariscono dopo pochi secondi; le scritture lente mostrano un indicatore; la camera è indicata per nome |
| Errori anche senza finestra | Gli errori del processo residente arrivano come notifiche del desktop |
| Non perdere modifiche | Cambiare profilo con modifiche non salvate chiede se salvarle; "Revert" torna al profilo salvato |
| Gestire tutti i profili | Elenco con rinomina ed eliminazione di qualsiasi profilo |
| Controlli coerenti | Unità di misura sui numeri; un solo selettore segmentato; reset su ogni controllo con valore di fabbrica |
| Sezioni utili anche chiuse | La sezione chiusa riassume le sue impostazioni; quelle senza controlli non compaiono |
| Ritrovare la finestra | Dimensione, stato dell'anteprima, sezioni aperte e larghezza del pannello vengono ricordati |
| Usare la tastiera | Frecce sul pad, fuoco visibile sull'interruttore, scorciatoie per salvare, anteprima e impostazioni |
| Controlli che richiedono il video | Mirror, HDR e anti-flicker lo dicono e offrono di accendere l'anteprima |
| Anteprima adattabile | Divisore trascinabile; in una finestra stretta il video va sopra i controlli; griglia dei terzi, specchio e schermo intero |

Differenze rispetto alle decisioni iniziali: "Reset all" è nel menu *More* invece che nella barra; la
dimensione della finestra sta in `window.json` e non in `settings.json`, perché quest'ultimo è
condiviso con il processo residente e viene riletto a ogni modifica.

## Rischi

| Rischio | Effetto | Contromisura |
| --- | --- | --- |
| Nascondere la finestra su Wayland con eframe non funziona bene | La tray non può riaprire la finestra | Verifica nell'iterazione 0; alternativa: processo tray separato che avvia la UI |
| I controlli non sono modificabili durante lo streaming | L'anteprima integrata perde utilità | Verifica nell'iterazione 0 |
| Avviare un processo per ogni scrittura è troppo lento durante il trascinamento | Slider poco fluidi | Ritardo anti-raffica; alternativa: modalità del CLI che resta in ascolto su stdin |
| Il tema di sistema non viene rilevato su KDE Wayland | Tema sbagliato all'avvio | Lettura tramite portale XDG; resta il selettore manuale |
| Altre revisioni della C200 hanno selettori diversi | Controlli mancanti o errori | Ogni controllo è opzionale e verificato all'avvio |
| Cross-compilazione arm64 della UI | Release arm64 incompleta | Build su runner arm64 nativo |
| La sandbox Flatpak limita device, tray e avvio al login | Funzioni ridotte | Iterazione dedicata e per ultima; limiti documentati |

## Fuori ambito per ora

- Supporto ad altre webcam Anker.
- Registrazione video o cattura di immagini.
- Traduzioni dell'interfaccia.
- Decodifica dei selettori ignoti `0x0d`, `0x0f`, `0x16`.
