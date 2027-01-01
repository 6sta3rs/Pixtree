# Jak działa Pixtree

Ten dokument opisuje przenoszenie plików, wykonanie planu, archiwum `.pxt` i wyniki pomiarów.
Jedna zasada jest ważniejsza niż szybkość: **oryginał znika dopiero wtedy, gdy sprawdzona kopia ma już docelową nazwę**.

## 1. Od skanu do wyniku

```mermaid
flowchart LR
    S[Skan dysku] --> W[Wybierz zmiany]
    W --> P[Sprawdź plan]
    P -->|problem| N[Karta z rozwiązaniami]
    N --> P
    P --> R[Wykonaj]
    R --> K[Wynik]
    K -->|Ctrl+Z| C[Cofnij]
```

Zmiany dodajesz ręcznie albo z propozycji AI. AI tylko proponuje. Plan uruchamiasz Ty.

## 2. Przenoszenie na inny dysk

```mermaid
flowchart TD
    L[Lista plików] --> D{Plik od 16 MB?}
    D -->|nie| M["Do 8 plików naraz"]
    D -->|tak| B["Pliki po kolei"]
    M --> V[Kopia pod nazwą tymczasową, porównana z oryginałem]
    B --> V
    V -->|różnica| E[Oryginał zostaje, niepełna kopia znika]
    V -->|zgodna| F[Jeden zapis pamięci podręcznej dysku dla całego folderu]
    F --> N[Kopia dostaje docelową nazwę]
    N --> A[Oryginał dostaje nazwę odłożoną]
    A --> C{Oryginał zmienił się w tym czasie?}
    C -->|tak| P["Oryginał wraca. Program kopiuje jeszcze raz tylko zmienione pliki"]
    P --> F
    C -->|nie| U[Oryginał znika]
```

- Od 128 MB program liczy sumę kontrolną w trakcie kopiowania. Dzięki temu nie czyta oryginału drugi raz.
- Na dysku talerzowym pliki idą po kolei, bo głowica traci czas na skoki.

Poprzednia wersja kopiowała pliki po kolei i przy każdym czekała na zapis dysku.
To kosztowało 13–15 ms na plik, także na bardzo mały. 100 000 małych plików to z tego powodu około 22–25 minut (przeliczenie, nie pomiar).

Kompresja w trakcie przenoszenia nie pomaga. Na dysku docelowym plik musi i tak mieć pełny rozmiar.

## 3. Kolejność w planie

```mermaid
flowchart LR
    subgraph K[Kolejność startu]
        direction TB
        K0["0. Zmiana nazwy, przeniesienie na tym samym dysku, nowy folder"]
        K1["1. Usuwanie: najpierw to, co ma najmniej plików"]
        K2["2. Kopie, na które czeka usuwanie"]
        K3["3. Pozostałe kopie: od krótkich do długich"]
        K0 --> K1 --> K2 --> K3
    end
    K --> T1[Tor 1] & T2[Tor 2] & T3[Tor 3] & T4[Tor 4]
    T1 & T2 & T3 & T4 --> R["Na końcu: ponowienie zajętych i zmienionych plików"]
```

- Najwyżej 4 zmiany biegną naraz.
- Jeden dysk obsługuje najwyżej jedną ciężką kopię. Ciężka kopia to średnio co najmniej 512 KB na plik.
- Zmiana czeka tylko na te zmiany, od których zależy.
- Usuwanie nie rusza, gdy nie udało się wcześniej uratować pliku z usuwanego folderu.

## 4. Problem nie zatrzymuje planu

```mermaid
flowchart TD
    X[Zmiana ma problem] --> Q{Czy problem może minąć sam?}
    Q -->|"tak: plik zajęty, zmieniony, brak miejsca"| L[Spróbuj ponownie na końcu]
    Q -->|nie| H[Zatrzymaj tylko tę zmianę i zmiany od niej zależne]
    L -->|nadal źle| H
    H --> G["Karta: opis i gotowe rozwiązania"]
    G --> W[Reszta planu biegnie dalej]
```

Program sam nie usuwa, nie nadpisuje i nie zmienia nazwy pliku, żeby rozwiązać problem. O tym decydujesz Ty.

## 5. Pozostały czas

Program liczy skopiowane bajty, sprawdzone bajty i liczbę plików. Prędkość dysku poprawia w trakcie pracy.
Wynik jest zakresem, bo jedna liczba byłaby udawaną dokładnością.

## 6. Archiwum .pxt

```mermaid
flowchart LR
    F[Folder] --> T[Strumień tar]
    T --> R["Ramki po 8 MB"]
    R --> Z["8 wątków zstd"]
    Z --> P["nazwa.pxt obok oryginału"]
    P -->|Wypakuj tutaj| N["Nowy folder, nic nie jest nadpisane"]
```

`.pxt` to tar i zstd, więc nie zależysz od Pixtree: otworzy go też `tar -xf` w Windows.

## 7. Wyniki

SSD (C:) i zewnętrzny dysk USB (D:), zmyślone dane. „Przed" to wersja 0.1.37.

### Przenoszenie między dyskami

Pomiar: 1 stycznia 2027, ostateczny kod. Mediana z 3 przebiegów na zmianę, w nawiasie najmniejszy i największy wynik.

| Zestaw | Kierunek | Przed (s) | Teraz (s) | Zmiana |
|---|---|---|---|---|
| 1200 małych plików | SSD → USB | 15,66 (14,62–19,34) | 2,63 (2,32–2,73) | 6 razy szybciej |
| 1200 małych plików | USB → SSD | 18,86 (17,78–21,63) | 9,71 (9,70–10,56) | 1,9 raza szybciej |
| 500 mieszanych plików | SSD → USB | 19,95 (19,52–20,34) | 11,44 (10,84–12,33) | 1,7 raza szybciej |
| 500 mieszanych plików | USB → SSD | 15,31 (14,25–15,85) | 8,46 (8,41–8,77) | 1,8 raza szybciej |
| jeden plik 256 MB | SSD → USB | 4,85 (3,94–9,28) | 4,37 (3,67–4,94) | bez wyraźnej zmiany |
| jeden plik 256 MB | USB → SSD | 4,80 (3,16–5,73) | 6,03 (4,20–6,67) | mediana gorsza, ale wyniki się nakładają |

### Archiwum

Pomiar: 31 grudnia 2026, 3 przebiegi.

| Dane | Rozmiar | Pakowanie | Wypakowanie |
|---|---|---|---|
| dziennik syslog | 252 → 42 MB | 1,2–1,5 s | 0,1–1,5 s |
| 3000 małych plików | 27 → 5 MB | 0,4–0,7 s | 3,6–4,8 s |
| dane zaszyfrowane | 210 → 210 MB | 1,3–2,9 s | 0,4–1,3 s |

### Liczba kliknięć

| Zadanie | Przed | Teraz |
|---|---|---|
| znajdź największy folder | 2 | 0 |
| od odpowiedzi AI do sprawdzonego planu | 8 | 5 |
| usuń jedną zmianę z planu | 3 | 1 |
| cofnij wykonany plan | 3 | 1 |
| znajdź funkcję „Duplikaty" | około 5 | 3 |
| ręczny plan | 3 | 3 |

### Bezpieczeństwo plików

Próby kontrolerów na przedostatniej wersji kodu (`31d9202`). Po nich doszły dwie małe poprawki, sprawdzone pełnym zestawem 243 testów.

| Próba | Liczba | Wynik |
|---|---|---|
| losowe plany | 663 | żaden plik nie zginął |
| cofnięcie, a potem „Wykonaj resztę" | 408 | żaden plik nie zginął |
| program zabity w trakcie cofania | 139 | żaden plik nie zginął |
| losowe foldery spakowane i wypakowane | 140 | wszystkie wróciły bez różnic |
| uszkodzone archiwa | 600 | 519 odrzuconych, nic nie powstało poza folderem wypakowania |

Każdy zespół miał osobę, która tylko szukała błędów. Te osoby znalazły kilka dróg do utraty danych. Wszystkie znalezione drogi są zamknięte.

## 8. Ograniczenia

- Jeden duży plik kopiuje się tak szybko, jak pozwala dysk. Tu zysku nie ma.
- Plan złożony głównie z dużych plików na jeden dysk nie jest wyraźnie szybszy: 11,14 → 10,63 s.
- Podany zakres czasu obejmował prawdziwy czas w około 79% próbek przy kopiowaniu na USB i 91% z USB. W najgorszym nagraniu było to 34%. Wzór dopasowano do tych samych nagrań, więc na innym komputerze wynik może być słabszy.
- Zdjęcia, filmy i dane zaszyfrowane nie zmniejszą się w archiwum.
- Dodatkowe strumienie NTFS i uprawnienia nie trafiają do archiwum. Dlatego oryginał zawsze zostaje.
- Po awarii w trakcie cofania drugie cofnięcie może się nie udać (1 na 45 prób). Obie kopie wtedy istnieją.
- Nie zmierzono folderu 200 GB, dysku sieciowego ani wewnętrznego dysku talerzowego.
- Plan na przyszłość i lista wąskich gardeł: [zgłoszenie #48](https://github.com/6sta3rs/Pixtree/issues/48).
