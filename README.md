# pixtree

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
