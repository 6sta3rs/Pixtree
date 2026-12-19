use crate::support::{Mcp, Tmp};
use serde_json::{json, Value};

#[test]
fn protocol_errors() {
    let d = Tmp::new("proto");
    let mut m = Mcp::raw(&d.home());
    let code = |v: &Value| v["error"]["code"].as_i64().unwrap_or(0);
    assert_eq!(code(&m.ask("tools/list", json!({}))), -32002);
    let r = m.ask("initialize", json!({ "protocolVersion": "1999-01-01", "clientInfo": { "name": "x" } }));
    assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(
        code(&m.ask("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "inny" } }))),
        -32600
    );
    m.put("{zepsute");
    let r = m.get();
    assert_eq!((code(&r), &r["id"]), (-32700, &Value::Null));
    for s in [
        "[]",
        "5",
        "{\"jsonrpc\":\"2.0\",\"id\":1}",
        "{\"id\":1,\"method\":\"ping\"}",
        "{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}",
    ] {
        m.put(s);
        assert_eq!(code(&m.get()), -32600, "{s}")
    }
    m.put(""); // pusty wiersz i nieznane powiadomienie: cisza
    m.put("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cos\"}");
    assert_eq!(m.ask("ping", json!({}))["result"], json!({}));
    assert_eq!(code(&m.ask("resources/list", json!({}))), -32601);
    assert_eq!(code(&m.ask("tools/call", json!({}))), -32602);
    assert_eq!(code(&m.ask("tools/call", json!({ "name": "abrakadabra" }))), -32602);
    m.put("[{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"method\":\"notifications/x\"},7]");
    let r = m.get();
    assert_eq!((r.as_array().unwrap().len(), &r[0]["id"], code(&r[1])), (2, &json!("a"), -32600));
    for (t, a) in [
        ("find", json!({})),
        ("find", json!({ "query": 5 })),
        ("tree", json!({ "limit": 0 })),
        ("tree", json!({ "limit": 1e9 })),
        ("tree", json!({ "sciezka": "C:\\" })),
        ("scan", json!({ "root": "\\\\x\\y" })),
        ("propose_changes", json!({ "reason": "a", "changes": [] })),
        ("propose_changes", json!({ "reason": "a", "changes": ["x"] })),
        ("find", json!([])),
    ] {
        m.bad(t, a);
    }
    m.put(
        &json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 777 } }).to_string(),
    );
    m.put("{\"jsonrpc\":\"2.0\",\"id\":777,\"method\":\"tools/call\",\"params\":{\"name\":\"list_drives\"}}");
    assert_eq!(m.ask("ping", json!({}))["result"], json!({}));
    m.end();
}
