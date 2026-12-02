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

## Permessi

Il programma apre il device in lettura e scrittura. Serve l'accesso a `/dev/videoN`:
appartenenza al gruppo `video`, oppure la ACL che `systemd-logind` assegna all'utente della
sessione grafica. Non serve `root`.

## CI (GitHub Actions)

| Workflow | Innesco | Cosa fa |
| --- | --- | --- |
| `build.yml` | push su `main`, pull request | `make test`, controlli della UI (`fmt`, `clippy`, `test`), poi build del CLI amd64 e arm64 con upload degli artifact |
| `create-tag.yml` | manuale, input `version` (es. `v0.1.0`) | Valida il formato e crea il tag annotato |
| `release.yml` | push di un tag `v*` | Esegue `scripts/package-release.sh` per amd64 e arm64 e crea la release GitHub |

`create-tag.yml` richiede il secret `RELEASE_TOKEN` (PAT o token di GitHub App): un tag creato
con il `GITHUB_TOKEN` predefinito non farebbe partire `release.yml`. Sul fork il secret va
configurato di nuovo.

## Pacchetto di release

`scripts/package-release.sh <versione> <amd64|arm64> [compilatore]`:

1. `make clean`, `make test`, `make CC=<compilatore>`.
2. Crea `dist/anker-powerconf-c200-linux-tools-<versione>-linux-<arch>/` con binario, `README.md`
   e `LICENSE`.
3. Produce `.tar.gz` e `.tar.gz.sha256`.

I test vengono compilati con il compilatore nativo anche nella build arm64.

## Da aggiornare con la UI

- Il pacchetto contiene solo il binario CLI: la UI andrà aggiunta a `package-release.sh`.
- Il link "GitHub Releases" nel README punta al repository originale `erans/...`.
