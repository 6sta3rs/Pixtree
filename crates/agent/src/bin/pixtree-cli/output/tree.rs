//! Drzewo i listy w konsoli.
use px_core::{fmt_num, tr, trf};
use serde_json::Value;
use std::io::Write;

pub(super) fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub(super) fn num(v: &Value) -> String {
    fmt_num(v.as_u64().unwrap_or(0))
}
/// "Dysk: 12,0 GB" i dzieci z wcięciem.
pub(super) fn show_tree(v: &Value) {
    fn kids(v: &Value, ind: usize) {
        for k in v["children"].as_array().into_iter().flatten() {
            let pad = "  ".repeat(ind);
            if k["omitted"].is_u64() {
                let more = trf!("… i {} więcej", "… and {} more", num(&k["omitted"]));
                out!("{:>10}  {:>11}  {pad}{more}", s(&k["size"]), "");
                continue;
            }
            let dir = k["dir"] == true;
            let extra = if k["denied"] == true {
                tr!("  (brak dostępu)", "  (no access)")
            } else if k["link"] == true {
                tr!("  (dowiązanie)", "  (link)")
            } else if k["cloud_only"] == true {
                tr!("  (w chmurze)", "  (cloud only)")
            } else {
                ""
            };
            out!(
                "{:>10}  {:>11}  {pad}{}{}{extra}",
                s(&k["size"]),
                if dir { num(&k["files"]) } else { String::new() },
                s(&k["name"]),
                if dir { "\\" } else { "" }
            );
            kids(k, ind + 1);
        }
    }
    out!("{}", trf!("{}  {}, plików: {}", "{}  {}, files: {}", s(&v["path"]), s(&v["size"]), num(&v["files"])));
    out!("{}", trf!("{:>10}  {:>11}  nazwa", "{:>10}  {:>11}  name", tr!("rozmiar", "size"), tr!("pliki", "files")));
    kids(v, 0);
}
pub(super) fn show_rows(v: &Value) {
    for r in v["results"].as_array().into_iter().flatten() {
        out!("{:>10}  {}{}", s(&r["size"]), s(&r["path"]), if r["dir"] == true { "\\" } else { "" })
    }
}
