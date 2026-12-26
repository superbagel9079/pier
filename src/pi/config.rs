//! Pi's own configuration, as Settings › Models shows and changes it: the providers' keys (`auth.json`) and the
//! model, thinking level new conversations start with (`settings.json`). Everything else in both files is kept.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Pi's agent folder: `PI_CODING_AGENT_DIR`, or `~/.pi/agent`.
pub fn agent_dir() -> PathBuf {
    if cfg!(test) {
        return crate::files::data_dir().join("agent"); // as data_dir: this library's own tests only
    }
    std::env::var_os("PI_CODING_AGENT_DIR").map(PathBuf::from).unwrap_or_else(|| super::sessions::home().join(".pi/agent"))
}

pub fn auth_path() -> PathBuf {
    agent_dir().join("auth.json")
}

pub fn settings_path() -> PathBuf {
    agent_dir().join("settings.json")
}

/// A provider Pier offers a key for: Pi's id, its name, the variable Pi also reads the key from, where to get one.
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub env: &'static str,
    pub help: &'static str,
}

pub const PROVIDERS: [Provider; 12] = [
    Provider { id: "anthropic", name: "Anthropic", env: "ANTHROPIC_API_KEY", help: "Claude. A key from console.anthropic.com." },
    Provider { id: "openai", name: "OpenAI", env: "OPENAI_API_KEY", help: "GPT. A key from platform.openai.com." },
    Provider { id: "google", name: "Google Gemini", env: "GEMINI_API_KEY", help: "Gemini. A key from aistudio.google.com." },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        env: "OPENROUTER_API_KEY",
        help: "Hundreds of models with one key, from openrouter.ai.",
    },
    Provider { id: "deepseek", name: "DeepSeek", env: "DEEPSEEK_API_KEY", help: "A key from platform.deepseek.com." },
    Provider { id: "nvidia", name: "NVIDIA NIM", env: "NVIDIA_API_KEY", help: "Open models hosted by NVIDIA, from build.nvidia.com." },
    Provider { id: "mistral", name: "Mistral", env: "MISTRAL_API_KEY", help: "A key from console.mistral.ai." },
    Provider { id: "groq", name: "Groq", env: "GROQ_API_KEY", help: "Fast open models, from console.groq.com." },
    Provider { id: "xai", name: "xAI", env: "XAI_API_KEY", help: "Grok. A key from console.x.ai." },
    Provider { id: "cerebras", name: "Cerebras", env: "CEREBRAS_API_KEY", help: "Fast open models, from cloud.cerebras.ai." },
    Provider { id: "together", name: "Together AI", env: "TOGETHER_API_KEY", help: "Open models, from api.together.ai." },
    Provider { id: "fireworks", name: "Fireworks", env: "FIREWORKS_API_KEY", help: "Open models, from fireworks.ai." },
];

/// A provider's name for a heading: Pier's name for it, else its id.
pub fn provider_name(id: &str) -> &str {
    match id {
        "openai-codex" => "ChatGPT (Codex)",
        "github-copilot" => "GitHub Copilot",
        _ => PROVIDERS.iter().find(|p| p.id == id).map_or(id, |p| p.name),
    }
}

/// The ids auth.json has a credential for (also providers Pier does not list, signed in with /login).
pub fn stored(auth: &Map<String, Value>) -> Vec<String> {
    auth.keys().cloned().collect()
}

/// A JSON object file; missing or empty is an empty object.
pub fn read_object(path: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!("{} is not a JSON object", path.display())),
        Err(e) => Err(format!("{} is not valid JSON: {e}", path.display())),
    }
}

/// Writes `map` to `path`; a file that says the same already is left alone.
pub(crate) fn write_object(path: &Path, map: &Map<String, Value>) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let mut text = serde_json::to_string_pretty(map).unwrap_or_default();
    text.push('\n');
    if std::fs::read(path).is_ok_and(|now| now == text.as_bytes()) {
        return Ok(());
    }
    crate::files::write_atomic(path, text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// What Pi reads in a project's `.pi` only once the project is trusted (its trust-manager.js).
const NEEDS_TRUST: [&str; 8] = ["settings.json", "mcp.json", "extensions", "skills", "prompts", "themes", "SYSTEM.md", "APPEND_SYSTEM.md"];

fn trust_path() -> PathBuf {
    agent_dir().join("trust.json")
}

/// Whether Pi skips files of the project in `folder` because nobody trusted it. In a terminal Pi asks; run by Pier it
/// cannot, and says nothing.
pub fn skips_project_files(folder: &Path) -> bool {
    has_files_to_trust(folder) && !loads_project_files(&trust_path(), &settings_path(), folder)
}

/// What was decided for the project, else what Pi's settings say for all.
fn loads_project_files(trust: &Path, settings: &Path, folder: &Path) -> bool {
    let always = || read_object(settings).is_ok_and(|s| s.get("defaultProjectTrust").is_some_and(|d| d == "always"));
    trusted(trust, folder).unwrap_or_else(always)
}

/// Whether the project has files Pi reads only when it is trusted: in `.pi`, or skills in its `.agents` or in one above
/// it (the user's own aside).
fn has_files_to_trust(folder: &Path) -> bool {
    let Ok(folder) = folder.canonicalize() else { return false };
    let home = super::sessions::home().canonicalize().unwrap_or_default();
    NEEDS_TRUST.iter().any(|name| folder.join(".pi").join(name).exists())
        || folder.ancestors().any(|a| a != home && a.join(".agents").join("skills").exists())
}

/// The key of `folder` in trust.json.
// shortcut: a drive letter that stands for a share or a folder is replaced by it, and Pi keeps the letter: such a project
// stays skipped, write both keys if someone works on one.
fn trust_key(folder: &Path) -> String {
    super::sessions::plain(&folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf()).to_string_lossy())
}

/// Whether two keys name one folder: case does not matter, nor which way the slashes go.
fn same_folder(a: &str, b: &str) -> bool {
    Path::new(&a.to_lowercase()) == Path::new(&b.to_lowercase())
}

/// What the user decided for `folder`, or for the nearest folder above it, in Pi or here.
fn trusted(file: &Path, folder: &Path) -> Option<bool> {
    let saved = read_object(file).ok()?;
    let key = trust_key(folder);
    Path::new(&key)
        .ancestors()
        .find_map(|a| saved.iter().filter(|(k, _)| same_folder(k, &a.to_string_lossy())).find_map(|(_, trusted)| trusted.as_bool()))
}

/// Trusts the project in `folder`, as Pi's /trust does: only ever because the user asked for it.
pub fn trust_project(folder: &Path) -> Result<(), String> {
    save_trust(&trust_path(), folder)
}

// shortcut: Pi's lock (trust.json.lock) is not taken, take it if a /trust in a terminal at the same moment gets lost.
fn save_trust(file: &Path, folder: &Path) -> Result<(), String> {
    let mut saved = read_object(file)?;
    let key = trust_key(folder);
    saved.retain(|k, _| !same_folder(k, &key));
    saved.insert(key, Value::Bool(true));
    write_object(file, &saved)
}

/// Stores `key` as `provider`'s API key, replacing what it had; the other providers are kept.
pub fn set_key(path: &Path, provider: &str, key: &str) -> Result<(), String> {
    let mut auth = read_object(path)?;
    auth.insert(provider.to_owned(), serde_json::json!({ "type": "api_key", "key": key.trim() }));
    write_object(path, &auth)
}

/// Removes `provider`'s credential (key or sign-in); the others are kept.
pub fn remove(path: &Path, provider: &str) -> Result<(), String> {
    let mut auth = read_object(path)?;
    if auth.remove(provider).is_some() { write_object(path, &auth) } else { Ok(()) }
}

/// The model new conversations start with, as `provider/id`; `None` lets Pi choose.
pub fn default_model(settings: &Map<String, Value>) -> Option<String> {
    let provider = settings.get("defaultProvider")?.as_str()?;
    let model = settings.get("defaultModel")?.as_str()?;
    Some(format!("{provider}/{model}"))
}

pub fn default_thinking(settings: &Map<String, Value>) -> Option<String> {
    settings.get("defaultThinkingLevel")?.as_str().map(str::to_owned)
}

/// Sets (or with `None` clears) the default model; `model` is `provider/id`, the id may hold more slashes.
pub fn set_default_model(path: &Path, model: Option<&str>) -> Result<(), String> {
    let mut settings = read_object(path)?;
    match model.and_then(|m| m.split_once('/')) {
        Some((provider, id)) => {
            settings.insert("defaultProvider".into(), provider.into());
            settings.insert("defaultModel".into(), id.into());
        }
        None => {
            settings.remove("defaultProvider");
            settings.remove("defaultModel");
        }
    }
    write_object(path, &settings)
}

pub fn set_default_thinking(path: &Path, level: Option<&str>) -> Result<(), String> {
    let mut settings = read_object(path)?;
    match level {
        Some(l) => settings.insert("defaultThinkingLevel".into(), l.into()),
        None => settings.remove("defaultThinkingLevel"),
    };
    write_object(path, &settings)
}

/// A model as `pi --list-models` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub provider: String,
    pub id: String,
    /// The window, as Pi writes it: `200K`, `1M`.
    pub context: String,
    pub thinks: bool,
    pub images: bool,
}

impl Listed {
    pub fn key(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }
}

/// Reads `pi --list-models`' table: a header (`provider model context max-out thinking images`), then a row a model.
pub fn parse_list(text: &str) -> Vec<Listed> {
    let mut lines = text.lines().map(str::split_whitespace);
    let Some(header) = lines.next().map(Iterator::collect::<Vec<_>>) else { return vec![] };
    let at = |name: &str| header.iter().position(|h| *h == name);
    let (Some(p), Some(m)) = (at("provider"), at("model")) else { return vec![] };
    let (context, thinking, images) = (at("context"), at("thinking"), at("images"));
    lines
        .filter_map(|cols| {
            let cols: Vec<&str> = cols.collect();
            let get = |i: Option<usize>| i.and_then(|i| cols.get(i)).copied().unwrap_or("");
            Some(Listed {
                provider: cols.get(p)?.to_string(),
                id: cols.get(m)?.to_string(),
                context: get(context).to_owned(),
                thinks: get(thinking) == "yes",
                images: get(images) == "yes",
            })
        })
        .collect()
}

/// Pi's thinking levels, lowest first.
pub const THINKING: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pier-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_key_is_added_and_removed_and_the_rest_kept() {
        let path = temp("auth").join("auth.json");
        std::fs::write(&path, r#"{"github-copilot":{"type":"oauth","access":"x"}}"#).unwrap();
        set_key(&path, "openai", "  sk-test \n").unwrap();
        let auth = read_object(&path).unwrap();
        assert_eq!(auth["openai"], serde_json::json!({"type": "api_key", "key": "sk-test"}));
        assert_eq!(auth["github-copilot"]["type"], "oauth");
        remove(&path, "openai").unwrap();
        let auth = read_object(&path).unwrap();
        assert!(auth.get("openai").is_none());
        assert_eq!(stored(&auth), vec!["github-copilot".to_owned()]);
    }

    #[test]
    fn the_default_model_keeps_the_other_settings() {
        let path = temp("settings").join("settings.json");
        std::fs::write(&path, "\u{feff}{\"theme\":\"dark\"}").unwrap();
        set_default_model(&path, Some("openrouter/deepseek/deepseek-v4.1-flash")).unwrap();
        set_default_thinking(&path, Some("low")).unwrap();
        let s = read_object(&path).unwrap();
        assert_eq!(s["defaultProvider"], "openrouter");
        assert_eq!(s["defaultModel"], "deepseek/deepseek-v4.1-flash");
        assert_eq!(default_model(&s).as_deref(), Some("openrouter/deepseek/deepseek-v4.1-flash"));
        assert_eq!(default_thinking(&s).as_deref(), Some("low"));
        assert_eq!(s["theme"], "dark");
        set_default_model(&path, None).unwrap();
        assert_eq!(default_model(&read_object(&path).unwrap()), None);
    }

    #[test]
    fn the_models_extension_offers_every_thinking_level() {
        let levels = format!("const LEVELS = [{}];", THINKING.map(|l| format!("\"{l}\"")).join(", "));
        assert!(crate::pi::process::MODELS_EXTENSION.contains(&levels), "{levels}");
    }

    #[test]
    fn the_list_of_models_is_read_from_its_table() {
        let text = "provider   model                      context  max-out  thinking  images\n\
                    anthropic  claude-haiku-4-5           200K     64K      yes       yes   \n\
                    openrouter deepseek/deepseek-v4.1-flash 128K  8K       no        no\n\n";
        let list = parse_list(text);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].key(), "anthropic/claude-haiku-4-5");
        assert_eq!(list[0].context, "200K");
        assert!(list[0].thinks && list[0].images);
        assert_eq!(list[1].key(), "openrouter/deepseek/deepseek-v4.1-flash");
        assert!(!list[1].thinks);
        assert!(parse_list("").is_empty());
        assert!(parse_list("No models available.\n").is_empty());
    }

    #[test]
    fn a_file_that_says_the_same_is_not_written_again() {
        let path = temp("same").join("mcp.json");
        let map = |on: bool| Map::from_iter([("on".to_owned(), Value::Bool(on))]);
        write_object(&path, &map(true)).unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        let modified = || std::fs::metadata(&path).unwrap().modified().unwrap();
        write_object(&path, &map(true)).unwrap();
        assert_eq!(modified(), old);
        write_object(&path, &map(false)).unwrap();
        assert_ne!(modified(), old);
    }

    #[test]
    fn a_project_is_trusted_by_the_nearest_decision_above_it() {
        let dir = temp("trust");
        let (file, project) = (dir.join("trust.json"), dir.join("Code").join("blog"));
        std::fs::create_dir_all(project.join(".pi")).unwrap();
        assert!(!has_files_to_trust(&project), "an empty .pi");
        std::fs::write(project.join(".pi/mcp.json"), "{}").unwrap();
        assert!(has_files_to_trust(&project));
        assert_eq!(trusted(&file, &project), None);
        let settings = dir.join("settings.json");
        assert!(!loads_project_files(&file, &settings, &project));
        std::fs::write(&settings, r#"{"defaultProjectTrust":"always"}"#).unwrap();
        assert!(loads_project_files(&file, &settings, &project));
        save_trust(&file, &dir.join("Code")).unwrap();
        assert_eq!(trusted(&file, &project), Some(true), "the folder above is trusted");
        // As another program could write it: other letters' case, other slashes, and a decision nearer to the project.
        let mut saved = read_object(&file).unwrap();
        saved.insert(trust_key(&project).to_uppercase().replace('\\', "/"), Value::Bool(false));
        write_object(&file, &saved).unwrap();
        assert_eq!(trusted(&file, &project), Some(false));
        assert!(!loads_project_files(&file, &settings, &project), "a no for this project goes before the setting");
        save_trust(&file, &project).unwrap();
        assert_eq!(trusted(&file, &project), Some(true));
        let saved = read_object(&file).unwrap();
        assert_eq!(saved.len(), 2, "one key for a folder");
        assert!(saved.keys().all(|k| !k.starts_with(r"\\?\")), "{saved:?}");
    }

    #[test]
    fn a_missing_or_empty_file_is_an_empty_object() {
        let dir = temp("empty");
        assert!(read_object(&dir.join("none.json")).unwrap().is_empty());
        std::fs::write(dir.join("blank.json"), "  \n").unwrap();
        assert!(read_object(&dir.join("blank.json")).unwrap().is_empty());
        std::fs::write(dir.join("list.json"), "[]").unwrap();
        assert!(read_object(&dir.join("list.json")).is_err());
    }
}
