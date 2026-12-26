//! The providers the user adds to Pi themselves (`models.json`): a local server (Ollama, LM Studio, llama.cpp, vLLM)
//! or any compatible endpoint. Pier edits the providers it shows; every other field and provider is kept.

use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn models_path() -> PathBuf {
    super::config::agent_dir().join("models.json")
}

/// The APIs Pi speaks, as `models.json` names them, and what the user reads.
pub const APIS: [(&str, &str); 4] = [
    ("openai-completions", "OpenAI compatible (chat completions)"),
    ("openai-responses", "OpenAI responses"),
    ("anthropic-messages", "Anthropic compatible"),
    ("google-generative-ai", "Google compatible"),
];

/// A starting point for a new provider: its id, name, address, API, and the key a local server ignores.
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub api: &'static str,
    pub key: &'static str,
}

pub const PRESETS: [Preset; 5] = [
    Preset { id: "ollama", name: "Ollama", base_url: "http://localhost:11434/v1", api: "openai-completions", key: "ollama" },
    Preset { id: "lmstudio", name: "LM Studio", base_url: "http://localhost:1234/v1", api: "openai-completions", key: "lmstudio" },
    Preset { id: "llamacpp", name: "llama.cpp server", base_url: "http://localhost:9931/v1", api: "openai-completions", key: "none" },
    Preset { id: "vllm", name: "vLLM", base_url: "http://localhost:8000/v1", api: "openai-completions", key: "none" },
    Preset { id: "custom", name: "Other endpoint", base_url: "https://", api: "openai-completions", key: "" },
];

/// One provider of `models.json`, as Pier shows and edits it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Custom {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api: String,
    /// A key, `$VARIABLE`, or `!command`; empty for none.
    pub api_key: String,
    /// The ids of its models.
    pub models: Vec<String>,
}

impl Custom {
    pub fn from_preset(p: &Preset) -> Self {
        Self { id: p.id.into(), name: p.name.into(), base_url: p.base_url.into(), api: p.api.into(), api_key: p.key.into(), models: vec![] }
    }

    /// Why it cannot be saved yet, if it cannot.
    pub fn problem(&self) -> Option<&'static str> {
        let id = self.id.trim();
        if id.is_empty() {
            Some("It needs an id.")
        } else if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') {
            Some("The id takes letters, digits, - _ and . only.")
        } else if !(self.base_url.starts_with("http://") || self.base_url.starts_with("https://")) || self.base_url.ends_with("://") {
            Some("The address starts with http:// or https://.")
        } else if self.models.iter().all(|m| m.trim().is_empty()) {
            Some("Add at least one model.")
        } else {
            None
        }
    }

    pub fn shown_name(&self) -> &str {
        if self.name.trim().is_empty() { &self.id } else { &self.name }
    }
}

/// The providers of `models.json` that add models (a built-in one only moved behind a proxy is left out).
pub fn customs(file: &Map<String, Value>) -> Vec<Custom> {
    let Some(providers) = file.get("providers").and_then(Value::as_object) else { return vec![] };
    providers
        .iter()
        .filter_map(|(id, p)| {
            let models: Vec<String> =
                p.get("models")?.as_array()?.iter().filter_map(|m| m.get("id")?.as_str().map(str::to_owned)).collect();
            let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            Some(Custom {
                id: id.clone(),
                name: text("name"),
                base_url: text("baseUrl"),
                api: text("api"),
                api_key: text("apiKey"),
                models,
            })
        })
        .collect()
}

/// Saves `c` under its id, replacing `was` (its id before an edit: a renamed provider moves). The fields Pier does
/// not edit are kept, and so are its models' own fields when their id stays.
pub fn save(path: &Path, c: &Custom, was: Option<&str>) -> Result<(), String> {
    let mut file = super::config::read_object(path)?;
    file.entry("$schema").or_insert_with(|| json!("https://pi.dev/schemas/models.schema.json"));
    let providers = file.entry("providers").or_insert_with(|| json!({}));
    let Some(providers) = providers.as_object_mut() else { return Err(format!("{}: providers is not an object", path.display())) };
    let id = c.id.trim().to_owned();
    if was != Some(id.as_str()) && providers.contains_key(&id) {
        return Err(format!("A provider \"{id}\" is already in models.json."));
    }
    let mut entry = was.and_then(|w| providers.remove(w)).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let old_models: Vec<Value> = entry.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut set = |k: &str, v: &str| {
        if v.trim().is_empty() {
            entry.remove(k);
        } else {
            entry.insert(k.into(), json!(v.trim()));
        }
    };
    set("name", &c.name);
    set("baseUrl", c.base_url.trim_end_matches('/'));
    set("api", &c.api);
    set("apiKey", &c.api_key);
    let models: Vec<Value> = c
        .models
        .iter()
        .map(|m| m.trim())
        .filter(|m| !m.is_empty())
        .map(|m| old_models.iter().find(|o| o.get("id").and_then(Value::as_str) == Some(m)).cloned().unwrap_or_else(|| json!({ "id": m })))
        .collect();
    entry.insert("models".into(), Value::Array(models));
    providers.insert(id, Value::Object(entry));
    super::config::write_object(path, &file)
}

/// Removes provider `id`; the rest of the file is kept.
pub fn remove(path: &Path, id: &str) -> Result<(), String> {
    let mut file = super::config::read_object(path)?;
    let removed = file.get_mut("providers").and_then(Value::as_object_mut).is_some_and(|p| p.remove(id).is_some());
    if removed { super::config::write_object(path, &file) } else { Ok(()) }
}

/// The models a server offers (`GET {base}/models`, OpenAI's list), for a local address: plain HTTP only.
pub fn discover(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
    let rest = base_url.trim().strip_prefix("http://").ok_or("Finding models works with a local http:// address; type them instead.")?;
    let (host, path) = rest.split_once('/').map_or((rest, String::new()), |(h, p)| (h, format!("/{}", p.trim_end_matches('/'))));
    let addr = if host.contains(':') { host.to_owned() } else { format!("{host}:80") };
    let addr = addr.to_socket_addrs().map_err(|e| format!("{host}: {e}"))?.next().ok_or(format!("{host}: no address"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|_| format!("Nothing answers at {host}: is the server started?"))?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    // Only a literal key is sent: `$VAR` and `!command` are Pi's to resolve.
    let auth =
        if api_key.is_empty() || api_key.starts_with(['$', '!']) { String::new() } else { format!("Authorization: Bearer {api_key}\r\n") };
    let request = format!("GET {path}/models HTTP/1.0\r\nHost: {host}\r\nAccept: application/json\r\n{auth}\r\n");
    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = Vec::new();
    stream.take(4 << 20).read_to_end(&mut reply).map_err(|e| e.to_string())?;
    let reply = String::from_utf8_lossy(&reply);
    let (head, body) = reply.split_once("\r\n\r\n").ok_or("The server's answer is not HTTP.")?;
    let status = head.split_whitespace().nth(1).unwrap_or_default();
    if status != "200" {
        return Err(format!("The server answered {status} to {path}/models."));
    }
    parse_models(body)
}

/// `{"data":[{"id":…}]}` (OpenAI), or Ollama's `{"models":[{"name":…}]}`.
fn parse_models(body: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(body.trim()).map_err(|_| "The server's list of models is not JSON.".to_owned())?;
    let list = v.get("data").or_else(|| v.get("models")).and_then(Value::as_array).ok_or("The server gave no list of models.")?;
    let mut ids: Vec<String> =
        list.iter().filter_map(|m| m.get("id").or_else(|| m.get("name")).and_then(Value::as_str).map(str::to_owned)).collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pier-models-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("models.json")
    }

    #[test]
    fn a_provider_is_added_edited_and_removed_and_the_rest_kept() {
        let path = temp("edit");
        std::fs::write(
            &path,
            r#"{"providers":{"anthropic":{"baseUrl":"https://proxy"},"ollama":{"api":"openai-completions","headers":{"x":"1"},"models":[{"id":"qwen","contextWindow":32000}]}}}"#,
        )
        .unwrap();
        let file = crate::pi::config::read_object(&path).unwrap();
        let [ollama] = &customs(&file)[..] else { panic!("one custom provider: the proxy adds none") };
        assert_eq!(ollama.models, ["qwen"]);

        let mut edited = ollama.clone();
        edited.id = "local".into();
        edited.base_url = "http://localhost:11434/v1/".into();
        edited.models.push("llama3".into());
        save(&path, &edited, Some("ollama")).unwrap();
        let file = crate::pi::config::read_object(&path).unwrap();
        let p = &file["providers"];
        assert!(p.get("ollama").is_none());
        assert_eq!(p["local"]["baseUrl"], "http://localhost:11434/v1");
        assert_eq!(p["local"]["headers"]["x"], "1", "fields Pier does not edit stay");
        assert_eq!(p["local"]["models"][0]["contextWindow"], 32000, "a kept model keeps its fields");
        assert_eq!(p["local"]["models"][1]["id"], "llama3");
        assert_eq!(p["anthropic"]["baseUrl"], "https://proxy");

        assert!(save(&path, &edited, None).is_err(), "a new one may not take an id in use");
        remove(&path, "local").unwrap();
        let file = crate::pi::config::read_object(&path).unwrap();
        assert!(customs(&file).is_empty());
        assert_eq!(file["providers"]["anthropic"]["baseUrl"], "https://proxy");
    }

    #[test]
    fn what_a_provider_needs_before_it_is_saved() {
        let mut c = Custom::from_preset(&PRESETS[0]);
        assert_eq!(c.problem(), Some("Add at least one model."));
        c.models = vec!["qwen".into()];
        assert_eq!(c.problem(), None);
        c.id = "my server".into();
        assert!(c.problem().is_some());
        let custom = Custom { id: "x".into(), models: vec!["m".into()], ..Custom::from_preset(&PRESETS[4]) };
        assert_eq!(custom.problem(), Some("The address starts with http:// or https://."));
    }

    #[test]
    fn a_servers_models_are_read_from_either_list() {
        assert_eq!(parse_models(r#"{"object":"list","data":[{"id":"b"},{"id":"a"}]}"#).unwrap(), ["a", "b"]);
        assert_eq!(parse_models(r#"{"models":[{"name":"qwen2.5-coder:7b"}]}"#).unwrap(), ["qwen2.5-coder:7b"]);
        assert!(parse_models("<html>").is_err());
    }

    #[test]
    fn a_local_server_is_asked_for_its_models() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let n = stream.read(&mut request).unwrap();
            let body = r#"{"data":[{"id":"qwen2.5-coder:7b"}]}"#;
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{body}").unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });
        let found = discover(&format!("http://127.0.0.1:{port}/v1/"), "secret").unwrap();
        assert_eq!(found, ["qwen2.5-coder:7b"]);
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /v1/models HTTP/1.0"), "{request}");
        assert!(request.contains("Authorization: Bearer secret"));
    }

    #[test]
    fn finding_models_needs_a_local_address() {
        assert!(discover("https://api.example.com/v1", "").is_err());
    }
}
