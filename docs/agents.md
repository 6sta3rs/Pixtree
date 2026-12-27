# Agenci w pixtree

Agent (Claude Code, Codex i inne programy z MCP) może czytać zapisany skan i proponować zmiany. Niczego nie usuwa, nie przenosi i nie uruchamia planu. O każdej propozycji decydujesz Ty w oknie pixtree.

## Podłączenie

Potrzebna jest pełna ścieżka do `pixtree-cli.exe`.

Claude Code (dla wszystkich projektów):

```
claude mcp add --scope user pixtree -- C:\Programy\pixtree\pixtree-cli.exe mcp
```

Codex: dopisz do `%USERPROFILE%\.codex\config.toml`. Pojedyncze cudzysłowy są ważne, bo ścieżka ma ukośniki `\`.

```toml
[mcp_servers.pixtree]
command = 'C:\Programy\pixtree\pixtree-cli.exe'
args = ["mcp"]
tool_timeout_sec = 120
```

Uruchom agenta ponownie. Potem zapytaj na przykład: „Co zajmuje najwięcej miejsca na C:? Zaproponuj, co usunąć”.

## Skill

`skills/pixtree/SKILL.md` uczy agenta, jak korzystać z pixtree (MCP albo `pixtree-cli`). Dla Claude Code skopiuj go do `%USERPROFILE%\.claude\skills\pixtree\`.

## Narzędzia

| Nazwa | Co robi |
|---|---|
| `list_drives` | dyski, wolne miejsce, wiek ostatniego skanu |
| `scan` | skanuje dysk albo folder i zapisuje wynik |
| `tree` | zawartość folderu od największej |
| `find` | szuka plików i folderów |
| `file_types` | miejsce według typu pliku |
| `largest_files` | największe pliki |
| `plan_show` | Twój obecny plan i jego problemy |
| `plan_check` | sprawdza listę zmian, niczego nie zapisuje |
| `propose_changes` | wysyła propozycję do okna |
| `proposal_status` | czy propozycja została przyjęta |
| `list_notes` | Twoje uwagi do folderów (prawy przycisk → „Uwaga dla agenta…”) |
| `answer_note` | odpowiedź agenta na uwagę, widoczna przy folderze |

Skan dużego dysku może trwać dłużej niż limit czasu agenta. Wtedy `scan` po 45 s odpowiada `running`, a skan idzie dalej. Następne wywołanie odbiera wynik.

`propose_changes` odrzuca całą listę, jeśli choć jedna pozycja ma błąd: plik nie istnieje, ścieżka jest chroniona (system, programy, cały dysk, pliki pixtree, foldery z „Chroń przed usunięciem”) albo cel jest już zajęty.

## Dostęp

W ustawieniach okna wybierasz: szukanie i plan, samo szukanie albo brak dostępu. Możesz też wstrzymać wszystkich agentów lub zablokować jednego. Zmiana działa od razu. Agent sam podaje swoją nazwę, więc blokada nazwy nie zatrzyma programu, który przedstawi się inaczej. Do tego służy brak dostępu.

Te ustawienia i dziennik dotyczą tylko połączenia przez MCP. `pixtree-cli` nie odróżnia Ciebie od agenta, więc działa zawsze i niczego nie zapisuje w dzienniku. Agent, który ma własny terminal, może go uruchomić, a także zmieniać pliki bez pixtree.

Agent widzi nazwy i rozmiary plików, ale nie ich zawartość. Wszystko, o co pytał przez MCP, jest w dzienniku.

## Format planu

Plan to zwykły plik tekstowy UTF-8, jedna operacja w wierszu. Obecny plan leży w `%APPDATA%\pixtree\plan.filemap`.

```
# komentarz
task porzadki Stare projekty na D:
move "C:\Projekty\stary" -> "D:\Archiwum\stary" @porzadki
copy "C:\Zdjęcia" -> "D:\Kopia\Zdjęcia"
rename "C:\Projekty\nowy folder" -> "C:\Projekty\sklep"
delete "C:\Projekty\sklep\target"
add "D:\Archiwum\"
```

Cel to pełna ścieżka razem z nazwą. Ścieżkę ze spacją weź w cudzysłów. `add` tworzy folder, a `@porzadki` przypisuje operację do zadania.

`pixtree-cli plan plik.filemap` sprawdza plan i pokazuje podsumowanie. Plan wykonuje się tylko w oknie.

## Konsola

`pixtree-cli --help` pokazuje wszystkie polecenia. Opcja `--json` daje wynik dla programów:

```
pixtree-cli skan C:\ --zapisz
pixtree-cli szukaj "dir: node_modules >500MB" --json
```

Kody wyjścia: 0 dobrze, 1 błąd albo plan z błędami, 2 złe polecenie.

## Pliki

W `%APPDATA%\pixtree`: `config.json` (dostęp), `propozycje\` (czekające), `propozycje\zamkniete\` (decyzje), `dziennik.jsonl` (co robili agenci przez MCP), `skany\` (zapisane skany). Uszkodzony `config.json` wyłącza dostęp agentom.
