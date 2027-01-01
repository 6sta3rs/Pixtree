# PRD: szybkie plany, archiwum i prostszy interfejs

Stan: 1 stycznia 2027. Wersja przed zmianą: 0.1.37. Działanie i pomiary: [how-it-works.md](how-it-works.md).

## Problem

1. Przeniesienie folderu ponad 200 GB trwało około 30 minut.
2. Plan wykonywał zmiany po kolei. Jeden błąd blokował cały plan, a podany czas był mylący.
3. Nowa osoba nie umiała znaleźć czatu z AI, ułożyć planu ani poruszać się po programie.
4. Program nie umiał kompresować plików.

## Dla kogo

- Osoba, która porządkuje dysk w domu i widzi program pierwszy raz.
- Administrator, który przenosi kopie zapasowe, dzienniki i obrazy maszyn między dyskami.

## Zasady

1. Oryginał znika dopiero po sprawdzeniu kopii.
2. Nic się nie rusza, dopóki użytkownik nie uruchomi planu.
3. Program sam nie usuwa, nie nadpisuje i nie zmienia nazwy pliku, żeby rozwiązać problem.
4. AI i agenci tylko proponują.
5. Każda zmiana szybkości ma pomiar przed wdrożeniem.

## Wymagania

| Nr | Wymaganie | Sprawdzenie | Stan |
|---|---|---|---|
| T1 | Wiele małych plików przenosi się co najmniej 2 razy szybciej | pomiar przed i po | **częściowo**: 6 razy szybciej na USB, 1,9 raza z USB |
| T2 | Duży plik nie przenosi się wolniej | pomiar przed i po | **niepewne**: na USB bez zmiany, z USB mediana 4,80 → 6,03 s, ale wyniki się nakładają |
| T3 | Plik zmieniony w trakcie kopiowania nie ginie | testy, losowe plany | spełnione |
| P1 | Lekkie zmiany i usuwanie startują przed ciężkimi kopiami | testy | spełnione |
| P2 | Niezależne zmiany biegną naraz | testy, pomiar | spełnione: do 4 |
| P3 | Problem zatrzymuje tylko zmiany, których dotyczy | testy | spełnione |
| P4 | Każdy problem ma na ekranie rozwiązania do kliknięcia | przegląd ekranów | spełnione |
| P5 | Pozostały czas jest wiarygodny | nagrane przebiegi | **częściowo**: prawdziwy czas mieścił się w zakresie w 79% próbek na USB i w 91% z USB |
| K1 | Kompresja i wypakowanie prawym przyciskiem w Pixtree | testy, zrzuty | spełnione |
| K2 | To samo na pulpicie i w Eksploratorze | test na osobnym kluczu rejestru | zbudowane, domyślnie wyłączone; **sprawdź ręcznie przed wydaniem** |
| K3 | Archiwum otwiera się bez Pixtree | `tar.exe` z Windows | spełnione |
| U1 | Nowa osoba widzi następny krok na każdym ekranie | przejście zadań krok po kroku | spełnione; **bez badania z ludźmi** |
| U2 | Czat działa obok drzewa i oddaje zmiany prosto do planu | przejście zadania | spełnione: 5 kliknięć zamiast 8 |
| U3 | Funkcję można znaleźć po nazwie | Ctrl+K | spełnione |

## Poza zakresem

- Kompresja w trakcie przenoszenia. Nie przyspiesza, bo cel i tak zapisuje pełny plik.
- Własny algorytm kompresji. zstd jest sprawdzony i szybki.
- Hasła do archiwów i dzielenie ich na części.
- Pierwszy poziom menu Windows 11. Wymaga podpisanego pakietu aplikacji.
- Zmiana języka programu. Kod zostaje w Rust. Blood opisuje [zgłoszenie #48](https://github.com/6sta3rs/Pixtree/issues/48).

## Decyzje

| Decyzja | Powód |
|---|---|
| 8 plików naraz w całym programie | 1200 plików w próbnym pomiarze: 4 naraz 2,97 s, 8 naraz 2,48 s, 16 naraz 2,95 s |
| jeden zapis pamięci podręcznej dysku na folder | zapis po każdym pliku zajmował najwięcej czasu |
| jedna ciężka kopia na dysk | dwie duże kopie na USB trwały 23% dłużej niż po kolei |
| `.pxt` jako tar i zstd | pliki da się odzyskać bez Pixtree |
| menu Windows domyślnie wyłączone | zmienia rejestr użytkownika, więc on decyduje |

## Przed wydaniem

1. Włącz menu Windows w Ustawieniach. Spakuj i wypakuj jeden folder z pulpitu. Wyłącz menu.
2. Przenieś jeden duży prawdziwy folder na dysk USB. Porównaj podany czas z rzeczywistym.
3. Zadaj jedno pytanie prawdziwemu modelowi AI i dodaj propozycję do planu.
4. Scal gałąź z `main`. Scalenie od razu publikuje nową wersję.
