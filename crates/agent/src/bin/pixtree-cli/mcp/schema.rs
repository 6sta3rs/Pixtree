//! Narzędzia widziane przez agenta i sprawdzanie argumentów według ich schematów.
use super::WAIT;
use crate::ops;
use px_agent::clean;
use serde_json::{json, Value};

/// Sprawdza argumenty według schematu, który widzi agent: typy, wymagane pola, zakresy, nieznane nazwy.
pub(super) fn check(v: &Value, sc: &Value, at: &str) -> Result<(), String> {
    let here = if at.is_empty() { "arguments" } else { at };
    let bad = |m: String| Err(format!("Invalid {here}: {m}"));
    match sc["type"].as_str().unwrap_or("") {
        "object" => {
            let Some(o) = v.as_object() else { return bad("expected an object".into()) };
            for r in sc["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if !o.contains_key(r) {
                    return bad(format!("'{r}' is required"));
                }
            }
            for (k, x) in o {
                let Some(p) = sc["properties"].get(k) else { return bad(format!("unknown field '{}'", clean(k, 40))) };
                check(x, p, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") })?;
            }
        }
        "array" => {
            let Some(a) = v.as_array() else { return bad("expected an array".into()) };
            if a.is_empty() || a.len() as u64 > sc["maxItems"].as_u64().unwrap_or(u64::MAX) {
                return bad(format!("expected 1 to {} items, got {}", sc["maxItems"], a.len()));
            }
            for (i, x) in a.iter().enumerate() {
                check(x, &sc["items"], &format!("{at}[{i}]"))?
            }
        }
        "integer" => match v.as_u64() {
            Some(n) if n >= sc["minimum"].as_u64().unwrap_or(0) && n <= sc["maximum"].as_u64().unwrap_or(u64::MAX) => {}
            _ => return bad(format!("expected an integer from {} to {}", sc["minimum"], sc["maximum"])),
        },
        _ => {
            let Some(s) = v.as_str() else { return bad("expected a string".into()) };
            if let Some(e) = sc["enum"].as_array() {
                if !e.contains(v) {
                    return bad(format!("'{}' is not one of {}", clean(s, 40), sc["enum"]));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn tools() -> Value {
    let st = |d: &str| json!({ "type": "string", "description": d });
    let int = |d: &str, min: u64, max: u64, def: u64| json!({ "type": "integer", "minimum": min, "maximum": max, "default": def, "description": d });
    let path = || st("Absolute folder path, e.g. \"C:\\\\Users\\\\me\". Omit to use the whole most recent scan.");
    let changes = || {
        json!({ "type": "array", "minItems": 1, "maxItems": ops::MAX, "items": { "type": "object", "required": ["action", "path"], "additionalProperties": false, "properties": {
        "action": { "type": "string", "enum": ["move", "copy", "rename", "delete", "new_folder"], "description": "delete means: to the Recycle Bin, once the user approves" },
        "path": st("Absolute path of the existing file or folder; for new_folder the folder to create"),
        "destination": st("Required for move, copy and rename. move/copy: full path the item will have afterwards (including its own name). rename: the new name, or a full path in the same folder"),
        "why": st("Short reason for this one item, shown to the user next to it") } } })
    };
    let t = |name: &str, title: &str, d: &str, props: Value, req: &[&str], ro: bool| {
        json!({ "name": name, "title": title, "description": d,
        "inputSchema": { "type": "object", "properties": props, "required": req, "additionalProperties": false },
        "annotations": { "readOnlyHint": ro, "destructiveHint": false, "openWorldHint": false } })
    };
    json!([
        t("list_drives", "List drives", "List drives with total and free space, hardware model, and how long ago each was last scanned (null = never).", json!({}), &[], true),
        t("scan", "Scan a drive or folder", "Scan a drive (\"C:\\\") or folder and save the result for the other tools. Only needed when there is no scan or it is too old. A whole drive may take from seconds to a few minutes: if status is \"running\", call scan again with the same root. Returns totals and the largest items. Only reads the disk.",
            json!({ "root": st("Drive root such as \"C:\\\\\" or an absolute folder path"), "wait_seconds": int("How long to wait before returning status \"running\"", 0, 600, WAIT) }), &["root"], true),
        t("tree", "Folder contents by size", "List what is inside a folder, largest first, from the saved scan. Use depth > 1 to see nested folders. Items that did not fit are summed up in an \"omitted\" entry.",
            json!({ "path": path(), "limit": int("Items per folder", 1, 200, 30), "depth": int("Levels to show", 1, 6, 1) }), &[], true),
        t("find", "Find files and folders", "Search names in the saved scan, largest first, with the total size of all matches. Query terms are combined with AND, separated by spaces: a plain word (exact folder name if one exists, otherwise part of a name), *.mp4, >1GB, <10MB, ext:zip, dir:, file:. Example: \"file: *.iso >500MB\". A size alone matches files; for folders use \"dir: >1GB\". A matching folder is returned as one item, without its contents.",
            json!({ "query": st("Search query"), "path": path(), "limit": int("Maximum results", 1, 500, 50) }), &["query"], true),
        t("file_types", "Space by file type", "Total size and file count per file extension, largest first.", json!({ "path": path(), "limit": int("Maximum rows", 1, 200, 30) }), &[], true),
        t("largest_files", "Largest files", "The largest single files.", json!({ "path": path(), "limit": int("Maximum results", 1, 500, 30) }), &[], true),
        t("plan_show", "Show the current plan", "Show the user's current change plan (moves, renames, deletions not executed yet) and the problems found in it.", json!({ "limit": int("Maximum operations to list", 1, 1000, 100) }), &[], true),
        t("plan_check", "Check operations", "Check a list of changes without proposing or storing anything: missing sources, protected paths, conflicts, not enough space.", json!({ "operations": changes() }), &["operations"], true),
        t("propose_changes", "Propose changes to the user", "The only way to get files deleted, moved, copied or renamed. Stores a proposal that the user sees in the pixtree window and approves or rejects; nothing on disk changes when you call this. Protected system paths and nonexistent sources are refused, and then nothing is stored. Explain the reason in the user's language.",
            json!({ "reason": st("Why these changes make sense, one or two sentences for the user"), "changes": changes() }), &["reason", "changes"], false),
        t("list_notes", "User's notes for the agent", "Notes the user attached to files and folders in pixtree, e.g. \"bad name, rename to Projects\". Each note is a request for you: check the path, then use propose_changes (the user approves it in the window) and report back with answer_note. Notes with an empty answer are still waiting. Write to the user in reply_language and follow naming for new names.", json!({}), &[], true),
        t("answer_note", "Answer a user's note", "Tell the user what you did about one of their notes (shown next to the folder in pixtree), e.g. \"Proposed renaming to Projects, waiting for your approval\". Changes nothing on disk.",
            json!({ "id": st("Note id from list_notes"), "answer": st("Short answer in the user's language") }), &["id", "answer"], false),
        t("proposal_status", "Check proposal decisions", "Whether the user has decided on a proposal and what the outcome was. Without id: all your waiting and recently decided proposals.", json!({ "id": st("Proposal id returned by propose_changes") }), &[], true),
    ])
}
