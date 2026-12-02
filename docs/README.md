# Documentazione

Fork di [erans/anker-powerconf-c200-linux-tools](https://github.com/erans/anker-powerconf-c200-linux-tools):
utility a riga di comando per controllare la webcam Anker PowerConf C200 su Linux.
Obiettivo del fork: aggiungere una semplice interfaccia grafica per gestire i parametri.

| Documento | Contenuto |
| --- | --- |
| [architettura.md](architettura.md) | Com'è fatto il codice: moduli, flusso di un comando, limiti noti |
| [controlli.md](controlli.md) | Tutti i controlli con tipo, range, default e valori ammessi |
| [protocollo-vendor.md](protocollo-vendor.md) | Come si parla con la Extension Unit UVC di Anker |
| [build-e-release.md](build-e-release.md) | Compilazione, test, CI e pacchetti di release |
| [ui-proposta.md](ui-proposta.md) | Analisi iniziale di cosa serve per la UI (superata in parte dalla roadmap) |
| [roadmap.md](roadmap.md) | Decisioni di progetto della UI e piano di sviluppo a iterazioni |

## In breve

- Circa 700 righe di C11 (più 66 di test), nessuna dipendenza oltre agli header del kernel Linux.
- Un solo eseguibile, `build/anker-powerconf-c200-linux-tools`, con tre comandi:
  `list-controls`, `get <controllo>`, `set <controllo> <valore>`.
- 21 controlli: 5 proprietari Anker (via Extension Unit UVC) e 16 standard V4L2.
- Il programma è senza stato: apre il device, esegue un ioctl, stampa, esce.

## Come sono stati ricavati i dati

I range e i valori in [controlli.md](controlli.md) e [protocollo-vendor.md](protocollo-vendor.md)
sono stati letti il 2026-12-02 da una C200 reale (USB `291a:3369`, kernel 7.0.0, driver `uvcvideo`)
con sole interrogazioni in lettura. Altre revisioni firmware potrebbero rispondere diversamente:
la UI dovrebbe leggere i range dal device invece di fissarli nel codice.
