//! No source file may grow past `LIMIT` lines (after `cargo fmt`, so lines cannot be packed).
use std::path::Path;

const LIMIT: usize = 300;

/// Files allowed to be longer: (path under `crates/`, their own limit, why).
const EXCEPTIONS: &[(&str, usize, &str)] = &[];

fn visit(dir: &Path, out: &mut Vec<(String, usize)>, root: &Path) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit(&path, out, root)
        } else if path.extension().is_some_and(|x| x == "rs") {
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push((name, std::fs::read_to_string(&path).unwrap().lines().count()))
        }
    }
}

#[test]
fn source_files_stay_short() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = vec![];
    visit(crates, &mut files, crates);
    assert!(files.len() > 50, "found only {} source files, is the path right?", files.len());

    let limit = |name: &str| EXCEPTIONS.iter().find(|e| e.0 == name).map_or(LIMIT, |e| e.1);
    let long: Vec<_> = files.iter().filter(|(name, lines)| *lines > limit(name)).collect();
    assert!(long.is_empty(), "too long, split them or add an exception with a reason: {long:#?}");

    // an exception that is no longer needed must be removed, or it hides the next growth
    for (name, _, _) in EXCEPTIONS {
        let needed = files.iter().any(|(n, lines)| n == name && *lines > LIMIT);
        assert!(needed, "remove the exception for {name}");
    }
}
