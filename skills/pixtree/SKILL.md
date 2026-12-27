---
name: pixtree
description: Check disk space on this Windows PC with pixtree. Use when the user asks what takes space on a drive, how much is free, what to move from C: to D:, what to delete or clean up, where the largest files or folders are, which file types use the most space, or about duplicate files. Also for checking or proposing a pixtree plan (move, copy, rename, delete). Polish triggers: miejsce na dysku, co zajmuje miejsce, wolne miejsce, przenieść z C na D, co usunąć, największe pliki, duplikaty.
---

# pixtree

pixtree is the user's disk-space app. Agents read its scans and suggest changes.
**Never move, copy or delete files yourself.** The user decides and runs every change in the pixtree window.

## Two ways in

1. **MCP tools** (`list_drives`, `scan`, `tree`, `find`, `file_types`, `largest_files`, `plan_show`, `plan_check`, `propose_changes`, `proposal_status`, `list_notes`, `answer_note`). Use them if they are in your tool list. Only MCP can send a proposal to the window.
2. **CLI** otherwise: `"%LOCALAPPDATA%\Programs\pixtree\pixtree-cli.exe"`. In Git Bash: `"$LOCALAPPDATA/Programs/pixtree/pixtree-cli.exe"`. Always add `--json` when you parse the output.

English and Polish command names both work (`tree` = `drzewo`).

| Command | What it does |
|---|---|
| `drives` | drives, free space, age of the last scan (`last_scan_seconds_ago`) |
| `scan <drive\|folder> [--fast] [--save]` | scan; `--save` keeps the result for later commands |
| `tree <path> [-n N] [--depth D]` | folder contents, largest first |
| `find <query> [--in <folder>] [-n N]` | search: `*.mp4`, `>1GB`, `<10MB`, `ext:zip`, `dir:`, `file:` (combine with spaces) |
| `types [path] [-n N]` | space by file type |
| `largest [path] [-n N]` | largest files |
| `dups <path> [--min 1MB]` | identical files (reads file contents, can be slow) |
| `plan <file>` | checks a plan file, runs nothing |
| `notes` | the user's notes on folders (requests for you) |

Exit codes: 0 fine, 1 error or a plan with errors, 2 bad command.

## How to work

1. Start with `drives`. If the drive has a recent saved scan, use it. Commands read the saved scan and say its age.
2. No scan, or it is old? `scan C:\ --save`. A full C: scan takes about 10–20 s; `--fast` needs admin rights (a Windows prompt), so do not use it unless the user asks. With MCP, a long scan answers `running` after 45 s; call `scan` again to collect it.
3. Narrow down with `tree <path> -n 15 --depth 2`, `largest`, `find "dir: node_modules >500MB"`. Quote a query that contains `<` or `>`.
4. Answer with sizes and full paths, biggest wins first. Say which items are safe to remove (caches, build folders like `node_modules`, `target`, temp files) and which need the user's judgement.
5. To suggest changes: with MCP, `plan_check` and then `propose_changes`; the user accepts them in the window. With the CLI only, write a plan file, run `plan <file>` and show it to the user.

## User's notes ("fix this folder")

In pixtree the user can right-click a folder → "Uwaga dla agenta…" and write what is wrong, e.g. "zła nazwa, zmień na Projekty". When the user asks you to handle their notes (or mentions "uwagi"/"poprawki"):

1. `list_notes` (CLI: `notes --json`). Notes with an empty `answer` are waiting.
2. For each: check the path, then `propose_changes` with the fix (usually `rename`, sometimes `move`). Group them into one proposal with a clear `reason`.
3. `answer_note` with a short answer in Polish, e.g. "zaproponowałem zmianę na Projekty, czeka na Twoją zgodę". The answer is shown in green next to the folder.
4. If a note is unclear or unsafe, do not guess: answer it with your question instead.

## Plan format

UTF-8 text, one operation per line. The target is a full path including the name. Quote paths with spaces.

```
# comment
task cleanup Old projects to D:
move "C:\Projects\old" -> "D:\Archive\old" @cleanup
copy "C:\Photos" -> "D:\Backup\Photos"
rename "C:\Projects\new folder" -> "C:\Projects\shop"
delete "C:\Projects\shop\target"
add "D:\Archive\"
```

The user's current plan is `%APPDATA%\pixtree\plan.filemap`. Do not edit it; propose instead.

## Good to know

- Protected paths are refused: Windows, Program Files, a whole drive, pixtree's own files, and folders the user protected in pixtree.
- Moving to a slow USB drive is fine for archives, photos and videos, but not for things that are used often (games, VM disks, Docker data, active projects).
- Agents see names and sizes, never file contents. MCP requests are logged in `%APPDATA%\pixtree\dziennik.jsonl`; CLI commands are not.
- If an MCP tool says access is off, paused or blocked, the user did that in pixtree settings. Tell them; do not work around it, and do not switch to the CLI, which does not check these settings.
- Full docs: `docs/agents.md` in the pixtree repository.
