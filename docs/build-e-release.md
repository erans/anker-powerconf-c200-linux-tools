# Build, test e release

## Requisiti

- Compilatore C11 (`cc`, `gcc` o `clang`) e `make`.
- Header del kernel Linux (`linux/videodev2.h`, `linux/uvcvideo.h`, `linux/usb/video.h`),
  di norma nel pacchetto `linux-libc-dev`.
- Nessuna libreria esterna.

## Comandi

| Comando | Effetto |
| --- | --- |
| `make` | Compila `build/anker-powerconf-c200-linux-tools` |
| `make test` | Compila ed esegue `build/test_c200_fov` |
| `make clean` | Rimuove `build/` |
| `make CC=aarch64-linux-gnu-gcc` | Cross-compilazione ARM64 |

Flag: `-O2 -Wall -Wextra -Werror -std=c11`. Ogni warning blocca la build.
Tutti i sorgenti vengono compilati in un solo comando, senza file oggetto intermedi.

I test usano `assert` e non richiedono la camera: escono con 0 e senza output se passano.

## Interfaccia grafica

Sorgenti in `ui/` (Rust, egui). Richiede `cargo`; nessuna libreria di sistema in fase di build.

| Comando (da `ui/`) | Effetto |
| --- | --- |
| `cargo run` | Compila e avvia la UI |
| `cargo build --release` | Produce `ui/target/release/anker-c200-ui` |
| `cargo test` | Test della UI |
| `cargo clippy --all-targets -- -D warnings` | Lint, come in CI |
| `cargo fmt --check` | Controllo della formattazione, come in CI |

La UI invoca il CLI, che va compilato prima con `make`. Lo cerca in quest'ordine: variabile
d'ambiente `C200_CLI`, cartella dell'eseguibile, `build/` nelle cartelle superiori, `PATH`.

`anker-c200-ui --screenshot file.png` salva un'immagine della finestra ed esce: serve per
controllare la grafica senza interagire. `--preview` avvia con l'anteprima video accesa.

Profili da riga di comando:

| Opzione | Effetto |
| --- | --- |
| `--profile <nome>` | Apre la finestra e applica il profilo appena la camera risponde |
| `--apply <nome>` | Applica il profilo ed esce senza aprire la finestra; codice 1 se fallisce. Le impostazioni saltate sono elencate su stderr |
| `--device /dev/videoN` | Con `--apply`, sceglie la camera; altrimenti la prima trovata |
| `--hidden` | Avvia solo l'icona nella tray, senza finestra, e applica il profilo in uso |
| `--start-at-login <on\|off>` | Attiva o disattiva l'avvio al login ed esce; stampa lo stato ottenuto |

## Permessi

Il programma apre il device in lettura e scrittura. Serve l'accesso a `/dev/videoN`:
appartenenza al gruppo `video`, oppure la ACL che `systemd-logind` assegna all'utente della
sessione grafica. Non serve `root`.

## CI (GitHub Actions)

| Workflow | Innesco | Cosa fa |
| --- | --- | --- |
| `build.yml` | push su `main`, pull request | `make test`, controlli della UI (`fmt`, `clippy`, `test`), poi build del CLI amd64 e arm64 con upload degli artifact |
| `create-tag.yml` | manuale, input `version` (es. `v0.1.0`) | Valida il formato e crea il tag annotato |
| `release.yml` | push di un tag `v*` | Esegue `scripts/package-release.sh` per amd64 e arm64 su Ubuntu 22.04 e crea la release GitHub con tarball, `.deb`, AppImage e checksum |

`create-tag.yml` richiede il secret `RELEASE_TOKEN` (PAT o token di GitHub App): un tag creato
con il `GITHUB_TOKEN` predefinito non farebbe partire `release.yml`. Sul fork il secret va
configurato di nuovo.

## Pacchetti di release

`scripts/package-release.sh <versione> <amd64|arm64> [compilatore]` compila CLI e UI e scrive in `dist/`:

| File | Contenuto |
| --- | --- |
| `anker-powerconf-c200-linux-tools-<versione>-linux-<arch>.tar.gz` | I due binari, `install.sh`, file `.desktop`, icona, metainfo, `README.md`, `LICENSE` |
| `anker-c200-ui_<versione>_<arch>.deb` | Installa in `/usr`: binari, voce di menu, icona, metainfo |
| `anker-c200-ui-<versione>-<x86_64\|aarch64>.AppImage` | Un solo file eseguibile con entrambi i binari |
| `*.sha256` | Un checksum per ogni file |

Passi dello script: `make clean`, `make test`, `make CC=<compilatore>`, poi
`cargo build --release --locked --target <target Rust>` usando lo stesso compilatore come linker.
Per arm64 servono `gcc-aarch64-linux-gnu` e `rustup target add aarch64-unknown-linux-gnu`.
I test C vengono compilati con il compilatore nativo anche nella build arm64.

L'AppImage richiede di scaricare `appimagetool` e il runtime per l'architettura di destinazione, che
lo script salva in `.tools/`. Con `APPIMAGE=0` viene saltata.

Il binario della UI dipende a link time solo dalla libc; Wayland, X11, xkbcommon ed EGL vengono
caricati a runtime dal sistema. Per questo l'AppImage non include librerie, e il `.deb` le dichiara
come dipendenze. La release viene compilata su Ubuntu 22.04 perché i binari funzionano solo con una
glibc uguale o più recente di quella di build (2.35).

`packaging/install.sh`, incluso nel tarball, installa in `~/.local` (o in `PREFIX`) e con
`--uninstall` rimuove gli stessi file.

I file in `packaging/` si controllano con `desktop-file-validate` e
`appstreamcli validate --no-net`.

## Flatpak

`scripts/package-flatpak.sh <versione>` costruisce il Flatpak per l'architettura della macchina e
scrive in `dist/` il bundle `anker-c200-ui-<versione>-<x86_64|aarch64>.flatpak` con il suo checksum.
Servono `flatpak` e `flatpak-builder`; runtime e SDK mancanti vengono installati da Flathub per
l'utente corrente (circa 1 GB la prima volta).

| File | Contenuto |
| --- | --- |
| `packaging/flatpak/io.github.giacomoguaresi.AnkerC200.yml` | Manifest: runtime `org.freedesktop.Platform` 26.08, estensione `rust-stable`, un solo modulo che compila CLI e UI |
| `packaging/flatpak/cargo-sources.json` | Le crate di `ui/Cargo.lock` con i checksum, perché la build non ha rete |
| `scripts/flatpak-cargo-sources.py` | Rigenera il file precedente; lo script di packaging lo esegue a ogni build |

Se `ui/Cargo.lock` cambia, `cargo-sources.json` va rigenerato e messo nel commit.

Per provare senza creare il bundle:

```sh
flatpak-builder --user --install --force-clean build/flatpak \
  packaging/flatpak/io.github.giacomoguaresi.AnkerC200.yml
flatpak run io.github.giacomoguaresi.AnkerC200
```

### Permessi e differenze nella sandbox

| Aspetto | Soluzione |
| --- | --- |
| Camera | `--device=all`: i controlli usano ioctl V4L2 e richieste UVC su `/dev/video*`, che nessun portale offre. Il portale Camera dà solo il video tramite PipeWire |
| Finestra | `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc` |
| Tray | `--talk-name=org.kde.StatusNotifierWatcher`; l'icona si registra senza un nome D-Bus proprio |
| Avvio al login | La sandbox non può scrivere in `~/.config/autostart`: lo chiede al portale Background, che crea la voce. Lo stato ottenuto è salvato in `settings.json` (`start_at_login`) |
| Istanza unica | Il socket sta in `$XDG_RUNTIME_DIR/app/<id>/`, l'unica cartella condivisa tra le istanze |
| File | Profili e impostazioni in `~/.var/app/io.github.giacomoguaresi.AnkerC200/config/anker-c200/`, separati da quelli dell'installazione nativa |
| Voce di menu e icona | Rinominate con l'id dell'applicazione, come Flatpak richiede; la finestra usa lo stesso id |

Limiti:

- Flatpak e installazione nativa non si vedono: se girano insieme compaiono due icone nella tray, e
  i profili non sono condivisi.
- Su un desktop senza portale Background l'avvio al login non si può attivare; la finestra mostra
  l'errore.
- Il CLI dentro il Flatpak si avvia con
  `flatpak run --command=anker-powerconf-c200-linux-tools io.github.giacomoguaresi.AnkerC200`.

### Flathub

L'invio a Flathub è possibile ma non è stato fatto. Cosa manca:

- Un tag di release: il manifest per Flathub usa una sorgente `git` con tag e commit al posto della
  cartella locale.
- Il ramo `main` aggiornato, perché la schermata nei metadati punta a `main`.
- Una voce `<releases>` nel file metainfo e una schermata migliore.
- La motivazione di `--device=all`, che i revisori chiedono sempre: qui è la mancanza di un portale
  per i controlli UVC.
- Il nome contiene un marchio di terzi; Flathub può chiedere di chiarire che l'applicazione non è
  ufficiale, cosa che i metadati già dicono.

### Stato delle verifiche

- Tarball e `.deb` amd64: costruiti in locale; verificati contenuto, checksum, installazione ed
  esecuzione da un prefisso di prova con `install.sh`.
- Installazione del `.deb` con `apt`: da provare.
- Release `v0.1.0`: il workflow ha costruito e pubblicato tutti i file per amd64 e arm64, Flatpak
  compreso. L'AppImage x86_64 scaricata dalla release si avvia e legge la camera. I pacchetti arm64
  non sono mai stati eseguiti: manca una macchina di prova.
- Flatpak x86_64: costruito in locale senza rete e installato per l'utente. Verificati su KDE
  Wayland con la camera collegata: lettura e scrittura dei controlli, anteprima a 1280x720,
  icona nella tray, campo visivo dal menu della tray, secondo avvio che riapre la finestra, Quit,
  avvio al login attivato e disattivato tramite il portale.
- Flatpak: non verificato il ripristino del profilo al collegamento fisico della camera.
