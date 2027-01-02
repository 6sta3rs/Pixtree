# pixtree

**English** | [Polski](#po-polsku)

Shows what takes up space on your drives and helps you plan a cleanup. Windows 10 and 11, written in Rust.

- folder tree with sizes, and a treemap
- several drives side by side, in panels you can drag
- a plan for moving and deleting: nothing in it is touched until you click "Run plan"
- independent changes in a plan run at the same time, and a problem with one does not stop the rest; every problem has a card with ready solutions
- a copy is verified before the original is removed; most changes can be undone in History
- compressing files and folders to a `.pxt` archive and extracting them, also from the Windows menu
- search, file types, duplicates, CSV export, drive speed test
- agents (MCP and command line) can search and propose changes, but cannot carry them out: [docs/agents.md](docs/agents.md) (in Polish)
- in Polish and English: follows the Windows language by default (English if it is not Polish); change it in Settings, View, "Język / Language", with immediate effect

![Folder tree with two drives and a plan of changes](docs/img/en/tree-and-plan.png)

## How it works

```mermaid
flowchart LR
    S[Scan] --> W[Choose changes] --> P[Check plan] --> R[Run] --> K[Result] -->|Ctrl+Z| C[Undo]
```

**1. See what takes up space.** The program opens the largest folders right away. The M key shows the treemap.

![Treemap](docs/img/en/treemap.png)

**2. Choose changes.** Drag a folder to another drive, use the right mouse button or ask AI. One click adds a proposal to the plan.

![AI chat beside the tree](docs/img/en/ask-ai.png)

**3. Check the plan.** Every problem has a card with ready solutions. Changes without problems can run right away.

![Problems in a plan and their solutions](docs/img/en/plan-problems.png)

**4. Run it.** Light changes and deletions start first, then the heavy copies. The original is removed only after the copy is verified.

![A plan while it runs](docs/img/en/plan-running.png)

**5. Compress what stays.** Right-click, then Compress.

![Compression result](docs/img/en/compressed.png)

All names, files, drive sizes and the AI answer in the screenshots are made up.

## What got faster

| Task | Version 0.1.37 | Now |
|---|---|---|
| 1200 small files, SSD → USB | 15.7 s | 2.6 s |
| 1200 small files, USB → SSD | 18.9 s | 9.7 s |
| 500 mixed files, SSD → USB | 20.0 s | 11.4 s |
| one 256 MB file | about 4.8 s | no gain |

Median of 3 runs on one computer. Diagrams, all measurements and limits: [docs/how-it-works.md](docs/how-it-works.md). Requirements and decisions: [docs/PRD.md](docs/PRD.md). Both are in Polish.

## Building

You need [Rust](https://rustup.rs) with the MSVC tools.

```
cargo build --release
```

The programs end up in `target\release`: `pixtree.exe` (the window) and `pixtree-cli.exe` (command line and agents).

## Scanning

| Method | Administrator | When |
|---|---|---|
| fast | yes | NTFS drives, reads the file table |
| regular | no | any drive or folder |
| refresh | no | NTFS after the first scan, reads only the changes |

The scan is saved in `%APPDATA%\pixtree`, so the drive shows up right away the next time you start the program.

To change column widths, drag the line in the list header. Each drive has its own widths. Double-click the line to restore the default.

## .pxt archives

Right-click a file or folder, then Compress. The archive appears next to it and the original stays. A `.pxt` file has Extract here. Nothing is overwritten: if a name is taken, the new one gets a number. The program does not pack a link on its own, or names that Windows cannot recreate, such as `nul` or `raport.`; it then tells you which file is the problem.

`.pxt` is a plain tar in zstd frames. `tar -xf` in Windows opens it too, and so do other programs once you rename it to `.tar.zst`. The archive does not keep permissions, attributes or extra NTFS streams. Links that lead outside the packed folder are not restored when you extract.

You can turn on the same commands on the desktop and in File Explorer in Settings, Windows menu. In Windows 11 they are under "Show more options".

## Updates

At startup the program checks GitHub for a newer version. It installs one only when you click Tools, then Check for updates. You don't need to sign in anywhere.

A new version is built automatically after a `git push` to `main`, if all tests pass (`.github/workflows/release.yml`). The version number is the number of commits.

## Keys

| Key | Action |
|---|---|
| F5 | refresh |
| Ctrl+F, Ctrl+K | find files and functions |
| Ctrl+J | ask AI about the selected folder |
| Shift+F10, menu key | menu of the selected row |
| Ctrl+2, 3, 4 | drives side by side, structure, file types |
| M, F11 | treemap, full-window treemap |
| F6, F2, Ctrl+N | move to, rename, new folder (in the plan) |
| P | delete in the plan |
| Del, Shift+Del | to the Recycle Bin, delete permanently |
| Ctrl+P | check plan |
| Ctrl+Z, Ctrl+H | undo, history |

## Tests

No source file may exceed 300 lines after `cargo fmt`; the test `crates/core/tests/source_size.rs` enforces this, and exceptions are added there too.

```
cargo test --workspace
```

The tests write only to `%TEMP%`. Moves between drives are tested only when you name an empty folder on a second drive: `$env:PIXTREE_TEST_FAR = 'D:\test'`; without it those tests show as `ignored`. The random plan test takes about 20 s; to run a longer one: `$env:PIXTREE_FUZZ = 5000; $env:PIXTREE_FUZZ_SEED = 1000; cargo test -p px-plan fuzz -- --nocapture`.

---

# Po polsku

[English](#pixtree) | **Polski**

Pokazuje, co zajmuje miejsce na dyskach, i pomaga zaplanować porządki. Windows 10 i 11, napisany w Rust.

- drzewo folderów z rozmiarami i treemapa
- kilka dysków obok siebie, panele można przeciągać
- plan przenoszenia i usuwania: nic się nie rusza, dopóki nie klikniesz „Wykonaj plan"
- niezależne zmiany z planu biegną naraz, a problem jednej nie zatrzymuje reszty; każdy problem ma na karcie gotowe rozwiązania
- kopia jest sprawdzana, dopiero potem znika oryginał; większość zmian da się cofnąć w Historii
- kompresowanie plików i folderów do archiwum `.pxt` i wypakowywanie, także z menu Windows
- szukanie, typy plików, duplikaty, eksport CSV, test prędkości dysków
- agenci (MCP i wiersz poleceń) mogą szukać i proponować zmiany, ale ich nie wykonują: [docs/agents.md](docs/agents.md)
- po polsku i po angielsku: domyślnie w języku Windows (gdy to nie polski, po angielsku); wybór w Ustawienia, Widok, „Język / Language", działa od razu

![Drzewo folderów z dwoma dyskami i planem zmian](docs/img/tree-and-plan.png)

## Jak to działa

```mermaid
flowchart LR
    S[Skan] --> W[Wybierz zmiany] --> P[Sprawdź plan] --> R[Wykonaj] --> K[Wynik] -->|Ctrl+Z| C[Cofnij]
```

**1. Zobacz, co zajmuje miejsce.** Program od razu rozwija największe foldery. Klawisz M pokazuje treemapę.

![Treemapa](docs/img/treemap.png)

**2. Wybierz zmiany.** Przeciągnij folder na inny dysk, użyj prawego przycisku albo zapytaj AI. Propozycję dodajesz do planu jednym kliknięciem.

![Czat z AI obok drzewa](docs/img/ask-ai.png)

**3. Sprawdź plan.** Każdy problem ma kartę z gotowymi rozwiązaniami. Zmiany bez problemów możesz wykonać od razu.

![Problemy w planie i ich rozwiązania](docs/img/plan-problems.png)

**4. Wykonaj.** Najpierw ruszają lekkie zmiany i usuwanie, potem ciężkie kopie. Oryginał znika dopiero po sprawdzeniu kopii.

![Wykonywanie planu](docs/img/plan-running.png)

**5. Skompresuj to, co zostaje.** Prawy przycisk, potem Kompresuj.

![Wynik kompresji](docs/img/compressed.png)

Wszystkie nazwy, pliki, rozmiary dysków i odpowiedź AI na zrzutach są zmyślone.

## Co przyspieszyło

| Zadanie | Wersja 0.1.37 | Teraz |
|---|---|---|
| 1200 małych plików, SSD → USB | 15,7 s | 2,6 s |
| 1200 małych plików, USB → SSD | 18,9 s | 9,7 s |
| 500 mieszanych plików, SSD → USB | 20,0 s | 11,4 s |
| jeden plik 256 MB | około 4,8 s | bez zysku |

Mediana z 3 przebiegów na jednym komputerze. Diagramy, wszystkie pomiary i ograniczenia: [docs/how-it-works.md](docs/how-it-works.md). Wymagania i decyzje: [docs/PRD.md](docs/PRD.md).

## Budowanie

Potrzebny jest [Rust](https://rustup.rs) z narzędziami MSVC.

```
cargo build --release
```

Programy są potem w `target\release`: `pixtree.exe` (okno) i `pixtree-cli.exe` (wiersz poleceń i agenci).

## Skanowanie

| Sposób | Administrator | Kiedy |
|---|---|---|
| szybki | tak | dyski NTFS, czyta tabelę plików |
| zwykły | nie | każdy dysk i folder |
| odświeżenie | nie | NTFS po pierwszym skanie, czyta tylko zmiany |

Skan jest zapisywany w `%APPDATA%\pixtree`, więc przy następnym uruchomieniu dysk pojawia się od razu.

Szerokość kolumn zmienisz, przeciągając kreskę w nagłówku listy. Każdy dysk ma własne szerokości. Dwuklik na kresce przywraca domyślną.

## Archiwa .pxt
Prawy przycisk na pliku albo folderze, potem Kompresuj. Archiwum staje obok, a oryginał zostaje. Na pliku `.pxt` jest Wypakuj tutaj. Nic nie jest nadpisywane: zajęta nazwa dostaje numer. Program nie pakuje samego dowiązania ani nazw, których Windows nie odtworzy, na przykład `nul` albo `raport.`; mówi wtedy, o który plik chodzi.

`.pxt` to zwykły tar w ramkach zstd. Otworzy go też `tar -xf` w Windows, a po zmianie nazwy na `.tar.zst` inne programy. Archiwum nie przechowuje uprawnień, atrybutów ani dodatkowych strumieni NTFS. Dowiązania, które prowadzą poza spakowany folder, nie wracają przy wypakowaniu.

Te same polecenia na pulpicie i w Eksploratorze włączysz w Ustawienia, Menu Windows. W Windows 11 są pod „Pokaż więcej opcji".

## Aktualizacje
Program przy starcie sprawdza, czy na GitHubie jest nowsza wersja. Instaluje ją dopiero po kliknięciu: Narzędzia, potem Sprawdź aktualizacje. Nie trzeba się nigdzie logować.

Nowa wersja powstaje sama po `git push` na `main`, jeśli przejdą wszystkie testy (`.github/workflows/release.yml`). Numer to liczba commitów.

## Klawisze

| Klawisz | Działanie |
|---|---|
| F5 | odśwież |
| Ctrl+F, Ctrl+K | szukaj plików i funkcji |
| Ctrl+J | zapytaj AI o wybrany folder |
| Shift+F10, klawisz menu | menu wybranego wiersza |
| Ctrl+2, 3, 4 | dyski obok siebie, struktura, typy plików |
| M, F11 | treemapa, treemapa na całe okno |
| F6, F2, Ctrl+N | przenieś do, zmień nazwę, nowy folder (w planie) |
| P | usuń w planie |
| Del, Shift+Del | do Kosza, usuń na stałe |
| Ctrl+P | sprawdź plan |
| Ctrl+Z, Ctrl+H | cofnij, historia |

## Testy
Żaden plik źródłowy nie może przekroczyć 300 linii po `cargo fmt`; pilnuje tego test `crates/core/tests/source_size.rs`, tam też dopisuje się wyjątki.


```
cargo test --workspace
```

Testy piszą tylko w `%TEMP%`. Przeniesienia między dyskami sprawdzają dopiero, gdy wskażesz pusty folder na drugim dysku: `$env:PIXTREE_TEST_FAR = 'D:\test'`; bez niego te testy widać jako `ignored`. Test losowych planów trwa około 20 s, a dłuższy uruchomisz tak: `$env:PIXTREE_FUZZ = 5000; $env:PIXTREE_FUZZ_SEED = 1000; cargo test -p px-plan fuzz -- --nocapture`.
