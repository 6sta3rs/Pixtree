//! Bez sieci i bez uruchamiania programów AI: tylko to, co da się policzyć z tekstu.
use super::*;

#[test]
fn model_lists_skip_what_cannot_chat() {
    let body = r#"{"data":[{"id":"gpt-4.1"},{"id":"text-embedding-3-small"},{"id":"whisper-1"},{"id":"tts-1"},
        {"id":"dall-e-3"},{"id":"gpt-image-1"},{"id":"omni-moderation-latest"},{"id":"gpt-4o-realtime-preview"},
        {"id":"gpt-4o-transcribe"},{"id":"gpt-4o-search-preview"},{"id":"gpt-4o-audio-preview"},{"no_id":1},{"id":"o3"}]}"#;
    assert_eq!(ids(body), ["gpt-4.1", "o3"]);
    let many: Vec<String> = (0..20).map(|i| format!(r#"{{"id":"m{i}"}}"#)).collect();
    assert_eq!(ids(&format!(r#"{{"data":[{}]}}"#, many.join(","))).len(), 8, "najwyżej 8 modeli na dostawcę");
    // odmowa dostawcy, strona HTML od proxy i pusty tekst to po prostu brak modeli, nigdy panika
    for bad in [r#"{"error":{"message":"bad key"}}"#, "<html>502</html>", "", r#"{"data":"x"}"#, "[]"] {
        assert!(ids(bad).is_empty(), "{bad}");
    }
}
#[test]
fn every_provider_has_a_models_address_and_headers() {
    let urls: Vec<String> = PROVIDERS.iter().map(|p| models_url(p.0).unwrap()).collect();
    assert_eq!(
        urls,
        [
            "https://api.anthropic.com/v1/models",
            "https://api.openai.com/v1/models",
            "https://generativelanguage.googleapis.com/v1beta/openai/models",
            "https://openrouter.ai/api/v1/models"
        ]
    );
    assert!(models_url("nie-ma").is_none() && provider_models("nie-ma", "k").is_empty());
    assert_eq!(auth("anthropic", "K"), ["x-api-key: K", "anthropic-version: 2023-06-01"]);
    assert_eq!(auth("openai", "K"), ["Authorization: Bearer K"]);
}
#[test]
fn models_follow_what_is_connected() {
    assert!(models(&Status::default()).is_empty());
    let s = Status {
        claude: Some("C:\\claude.exe".into()),
        codex: None,
        gemini: Some("C:\\gemini.cmd".into()),
        lms: vec!["qwen3".into()],
        keys: vec![("openai".into(), vec!["gpt-4.1".into()]), ("google".into(), vec![])],
    };
    let m = models(&s);
    let got: Vec<&str> = m.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(got, ["claude:opus", "claude:sonnet", "claude:haiku", "gemini:", "lms:qwen3", "api:openai:gpt-4.1"]);
    assert_eq!((m[4].logo, m[5].logo, m[5].via.as_str()), (Logo::Lms, Logo::Key, "klucz OpenAI"));
}
#[test]
fn answers_and_provider_errors() {
    assert_eq!(answer(r#"{"choices":[{"message":{"content":" Cześć \n"}}]}"#).unwrap(), "Cześć");
    assert_eq!(answer(r#"{"content":[{"type":"text","text":"Hej"}]}"#).unwrap(), "Hej");
    assert_eq!(answer(r#"{"error":{"message":"invalid x-api-key"}}"#).unwrap_err(), "invalid x-api-key");
    assert_eq!(answer(r#"{"error":"model not loaded"}"#).unwrap_err(), "model not loaded");
    assert_eq!(answer(r#"{"choices":[{"message":{"content":""}}]}"#).unwrap_err(), "pusta odpowiedź modelu");
    assert!(answer("<html>Bad gateway</html>").unwrap_err().contains("Bad gateway"));
    assert_eq!(answer(&format!(r#"{{"error":"{}"}}"#, "x".repeat(900))).unwrap_err().len(), 300);
    // OpenRouter: błąd dostawcy przy wyborze, obok urwanego tekstu
    let e = r#"{"choices":[{"finish_reason":"error","error":{"message":"overloaded"},"message":{"content":"Pół"}}]}"#;
    assert_eq!(answer(e).unwrap_err(), "overloaded");
}
#[test]
fn text_blocks_are_joined_and_cut_answers_fail() {
    let blocks = r#""content":[{"type":"thinking","thinking":""},{"type":"text","text":"Ala "},{"type":"text","text":"ma kota"}]"#;
    assert_eq!(answer(&format!(r#"{{{blocks},"stop_reason":"end_turn"}}"#)).unwrap(), "Ala ma kota");
    for why in ["max_tokens", "model_context_window_exceeded"] {
        let e = answer(&format!(r#"{{{blocks},"stop_reason":"{why}"}}"#)).unwrap_err();
        assert!(e.contains("urwała się"), "{why}: {e}");
    }
    let open = |why: &str| {
        answer(&format!(r#"{{"choices":[{{"finish_reason":"{why}","message":{{"content":"delete a"}}}}]}}"#))
    };
    assert_eq!(open("stop").unwrap(), "delete a");
    assert!(open("length").unwrap_err().contains("urwała się"));
    assert!(open("content_filter").unwrap_err().contains("odmówił"));
}
#[test]
fn only_a_real_openrouter_key_has_data() {
    assert!(key_known(r#"{"data":{"label":"sk-or-v1-abc","limit":null}}"#));
    for bad in [r#"{"error":{"message":"User not found.","code":401}}"#, "", "<html>", r#"{"data":[]}"#] {
        assert!(!key_known(bad), "{bad}");
    }
}
/// Czat nie może dostać narzędzi do plików, poleceń ani sieci.
#[test]
fn chat_programs_get_no_builtin_tools() {
    for cli in [None, Some(Path::new("C:\\Moje programy\\pixtree-cli.exe"))] {
        let a = claude_args("sonnet", cli);
        let at = a.iter().position(|x| x == "--tools").unwrap();
        assert!(a[at + 1].is_empty() && a.contains(&"--strict-mcp-config".into()), "{a:?}");
        assert_eq!(a.iter().any(|x| x.contains("mcp__pixtree__tree")), cli.is_some());
        assert!(!a.iter().any(|x| x.contains("propose_changes")));
    }
    assert!(GEMINI_NO_TOOLS.contains("toolName = \"*\"") && GEMINI_NO_TOOLS.contains("\"deny\""));
}
#[test]
fn unknown_models_fail_before_any_call() {
    // żadna z tych nazw nie dochodzi do sieci ani do programu
    for m in ["", "nic:x", "api:openai", "api:nie-ma:model"] {
        let e = ask(m, "x").unwrap_err();
        assert!(e == "Nieznany model" || e == "Brak klucza API", "{m}: {e}");
    }
}
/// Własny wpis w Menedżerze poświadczeń, usuwany w tym samym teście; kluczy użytkownika nie dotyka.
#[test]
fn key_round_trip() {
    let p = format!("test-{}", crate::new_id());
    assert!(key(&p).is_none() && set_key(&p, "  ").is_err());
    set_key(&p, "sk-ąę-123").unwrap();
    let got = key(&p);
    delete_key(&p);
    assert_eq!(got.as_deref(), Some("sk-ąę-123"));
    assert!(key(&p).is_none());
}
/// Tylko cmd.exe z Windows: żadnego programu AI ani sieci.
#[test]
fn programs_get_input_report_errors_and_are_stopped() {
    let a = |s: &str| vec!["/C".to_string(), s.to_string()];
    assert_eq!(run::exec("cmd.exe", &a("findstr ."), "zażółć\n").unwrap(), "zażółć");
    // program, który nie czyta wejścia i kończy się błędem: liczy się jego stderr, nie zamknięty potok
    let big = "x".repeat(300_000);
    assert_eq!(run::exec("cmd.exe", &a("echo nie zalogowano 1>&2 & exit 3"), &big).unwrap_err(), "nie zalogowano");
    // skrypt .cmd (tak npm instaluje claude i gemini) w folderze ze spacją, z argumentami jak dla Claude
    let d = std::env::temp_dir().join(format!("px agent {}", crate::new_id()));
    std::fs::create_dir(&d).unwrap();
    let f = d.join("ai.cmd");
    std::fs::write(&f, "@echo off\r\necho [%~1][%~2][%~3]\r\nfindstr .\r\n").unwrap();
    let r = run::exec(f.to_str().unwrap(), &["--tools".into(), String::new(), "dwa słowa".into()], "wejście\n");
    std::fs::remove_dir_all(&d).unwrap();
    let r = r.unwrap();
    assert!(r.starts_with("[--tools][][dwa s") && r.ends_with("wejście"), "{r}");
    assert!(run::exec("C:\\nie-ma\\taki.exe", &[], "").unwrap_err().contains("taki.exe"));
    let t = std::time::Instant::now();
    let e = run::exec_for("cmd.exe", &a("ping -n 30 127.0.0.1"), "", 1).unwrap_err();
    assert!(e.contains("1 s") && t.elapsed().as_secs() < 10, "{e}");
}
