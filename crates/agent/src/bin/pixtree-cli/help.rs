//! Tekst pomocy.
use px_core::tr;

pub fn help() -> &'static str {
    tr!(
        "pixtree-cli: miejsce na dysku w konsoli i dla agentów

Użycie: pixtree-cli <polecenie> [opcje]

  dyski                                lista dysków                         (drives)
  skan <dysk|folder> [--szybki] [--zapisz]   skan; --zapisz zachowuje wynik (scan, --fast, --save)
  drzewo <ścieżka> [-n N] [--glebokosc G]    zawartość od największej       (tree, --depth)
  szukaj <zapytanie> [--w <folder>] [-n N]   *.mp4  >1GB  <10MB  ext:zip  dir:  file:   (find, --in)
  typy [ścieżka] [-n N]                miejsce według typu pliku            (types)
  najwieksze [ścieżka] [-n N]          największe pliki                     (largest)
  duplikaty <ścieżka> [--min 1MB]      identyczne pliki                     (dups)
  plan <plik>                          sprawdza plan, niczego nie wykonuje  (plan)
  csv <dysk|folder> <plik.csv>         eksport                              (csv)
  test <dysk> [--pelny]                szybkość dysku, zapisuje plik próbny (bench, --full)
  uwagi                                uwagi do folderów dla agenta         (notes)
  mcp                                  serwer MCP dla agentów (stdio)

  --json    wynik dla programów        --help    ta pomoc

Polecenia czytają zapisany skan, jeśli jest (podają jego wiek), a inaczej skanują.
Zapytanie ze znakiem < lub > weź w cudzysłów.
Kod wyjścia: 0 dobrze, 1 błąd albo plan z błędami, 2 złe polecenie.",
        "pixtree-cli: disk space in the console and for agents

Usage: pixtree-cli <command> [options]

  drives                               list of drives
  scan <drive|folder> [--fast] [--save]      scan; --save keeps the result
  tree <path> [-n N] [--depth D]             contents, largest first
  find <query> [--in <folder>] [-n N]  *.mp4  >1GB  <10MB  ext:zip  dir:  file:
  types [path] [-n N]                  space by file type
  largest [path] [-n N]                largest files
  dups <path> [--min 1MB]              identical files
  plan <file>                          checks a plan, runs nothing
  csv <drive|folder> <file.csv>        export
  bench <drive> [--full]               drive speed, writes a test file
  notes                                your notes on folders for the agent
  mcp                                  MCP server for agents (stdio)

  --json    output for programs       --help    this help

Commands read the saved scan if there is one (and say its age), otherwise they scan.
Quote a query that contains < or >.
Exit code: 0 fine, 1 error or a plan with errors, 2 bad command."
    )
}
