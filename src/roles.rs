//! Pier's roles and accounts, in `%APPDATA%\pier\roles.json`. Pier writes it (Settings › Models); its models extension
//! reads it in every Pi Pier starts.
//! - A role lists models (`provider/id`) in order: the first answers, the next carries on when one runs out.
//! - An account is a second key or sign-in for a provider, under a name of its own: Pi sees it as a provider of its own
//!   (`anthropic~work`), its credential kept apart in Pi's auth.json.

use crate::files::write_atomic;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The roles, in the order Settings shows them: id, name, what it does.
pub const ROLES: [(&str, &str, &str); 6] = [
    ("orchestrator", "Orchestrator", "The model behind Auto: it answers you and calls the agents."),
    ("vision", "Vision", "Used only for messages with an image."),
    ("scout", "Scout", "The agent that reads and searches the code."),
    ("planner", "Planner", "The agent that plans a change."),
    ("worker", "Worker", "The agent that makes changes."),
    ("reviewer", "Reviewer", "The agent that reviews changes."),
];

/// The model a conversation picks to use the roles.
pub const AUTO: &str = "pier/auto";

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Roles {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Account {
    /// Pi's provider id for it: `<base>~<name>`; the base itself for the provider's own account, listed only once named.
    pub id: String,
    /// The provider it is an account of (`anthropic`).
    pub base: String,
    /// Its name as the pickers show it: `Anthropic (work)`.
    pub name: String,
}

/// `PIER_ROLES` points elsewhere (tests); the extension honors the same variable.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("PIER_ROLES") {
        return p.into();
    }
    crate::files::data_dir().join("roles.json")
}

/// The file's roles; none while it does not exist.
pub fn load(file: &Path) -> Result<Roles, String> {
    match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Roles::default()),
        Err(e) => Err(e.to_string()),
        Ok(bytes) => {
            let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            serde_json::from_slice(bytes).map_err(|e| format!("{}: {e}", file.display()))
        }
    }
}

pub fn save(file: &Path, roles: &Roles) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(roles).map_err(|e| e.to_string())?;
    write_atomic(file, &json).map_err(|e| e.to_string())
}

impl Roles {
    /// A role's models, first to last.
    pub fn chain(&self, role: &str) -> &[String] {
        self.roles.get(role).map_or(&[], Vec::as_slice)
    }

    /// Sets a role's models; none takes the role off.
    pub fn set(&mut self, role: &str, models: Vec<String>) {
        let mut seen = std::collections::HashSet::new();
        let models: Vec<String> = models.into_iter().filter(|m| seen.insert(m.clone())).collect();
        if models.is_empty() {
            self.roles.remove(role);
        } else {
            self.roles.insert(role.to_owned(), models);
        }
    }

    /// Adds an account of `base` named `label` ("work"): its id, `base~work`, made unique.
    pub fn add_account(&mut self, base: &str, base_name: &str, label: &str) -> String {
        let slug: String = label
            .trim()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let slug = if slug.is_empty() { "2".to_owned() } else { slug };
        let mut id = format!("{base}~{slug}");
        let mut n = 2;
        while self.accounts.iter().any(|a| a.id == id) {
            id = format!("{base}~{slug}-{n}");
            n += 1;
        }
        let label = if label.trim().is_empty() { "2" } else { label.trim() };
        self.accounts.push(Account { id: id.clone(), base: base.to_owned(), name: format!("{base_name} ({label})") });
        id
    }

    /// Names the account `id` of `base` `label` ("work"). Its id stays: its key and the roles go by it. The provider's own
    /// takes one too, and no label gives it back its plain name.
    pub fn rename(&mut self, id: &str, base: &str, base_name: &str, label: &str) {
        let label = label.trim();
        if label.is_empty() {
            self.accounts.retain(|a| a.id != id || a.id != base);
            return;
        }
        let name = format!("{base_name} ({label})");
        match self.accounts.iter_mut().find(|a| a.id == id) {
            Some(a) => a.name = name,
            None => self.accounts.push(Account { id: id.to_owned(), base: base.to_owned(), name }),
        }
    }

    /// What `rename` named it: "work" of "Anthropic (work)".
    pub fn label(&self, id: &str, base_name: &str) -> &str {
        let name = self.account_name(id).unwrap_or_default();
        name.strip_prefix(base_name).and_then(|n| n.strip_prefix(" (")?.strip_suffix(')')).unwrap_or(name)
    }

    /// Removes an account, and its models from every role.
    pub fn remove_account(&mut self, id: &str) {
        self.accounts.retain(|a| a.id != id);
        let prefix = format!("{id}/");
        for models in self.roles.values_mut() {
            models.retain(|m| !m.starts_with(&prefix));
        }
        self.roles.retain(|_, models| !models.is_empty());
    }

    /// An account's name, for a provider id.
    pub fn account_name(&self, provider: &str) -> Option<&str> {
        self.accounts.iter().find(|a| a.id == provider).map(|a| a.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_and_accounts_round_trip() {
        let dir = std::env::temp_dir().join(format!("pier-roles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("roles.json");
        assert_eq!(load(&file).unwrap(), Roles::default());
        let mut r = Roles::default();
        let work = r.add_account("anthropic", "Anthropic", "Work account");
        assert_eq!(work, "anthropic~work-account");
        assert_eq!(r.add_account("anthropic", "Anthropic", "work account"), "anthropic~work-account-2");
        assert_eq!(r.account_name(&work), Some("Anthropic (Work account)"));
        r.set(
            "orchestrator",
            vec!["anthropic/claude-sonnet-4-5".into(), format!("{work}/claude-sonnet-4-5"), "anthropic/claude-sonnet-4-5".into()],
        );
        assert_eq!(r.chain("orchestrator").len(), 2);
        r.set("worker", vec![format!("{work}/claude-haiku-4-5")]);
        save(&file, &r).unwrap();
        assert_eq!(load(&file).unwrap(), r);
        r.remove_account(&work);
        assert_eq!(r.chain("orchestrator"), ["anthropic/claude-sonnet-4-5"]);
        assert!(r.chain("worker").is_empty() && !r.roles.contains_key("worker"));
        // Written by Windows PowerShell, with a byte order mark.
        std::fs::write(&file, b"\xEF\xBB\xBF{\"roles\":{\"vision\":[\"google/gemini-3-pro\"]}}").unwrap();
        assert_eq!(load(&file).unwrap().chain("vision"), ["google/gemini-3-pro"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_account_is_renamed_and_keeps_its_id() {
        let mut r = Roles::default();
        let work = r.add_account("anthropic", "Anthropic", "work");
        r.set("worker", vec![format!("{work}/claude-haiku-4-5")]);
        r.rename(&work, "anthropic", "Anthropic", " Logi ");
        assert_eq!((r.account_name(&work), r.label(&work, "Anthropic")), (Some("Anthropic (Logi)"), "Logi"));
        assert_eq!(r.chain("worker"), ["anthropic~work/claude-haiku-4-5"]);
        r.rename(&work, "anthropic", "Anthropic", "");
        assert_eq!(r.label(&work, "Anthropic"), "Logi", "an added account always has a name");
        // The provider's own: named, then plain again.
        r.rename("deepseek", "deepseek", "DeepSeek", "work");
        assert_eq!(r.account_name("deepseek"), Some("DeepSeek (work)"));
        r.rename("deepseek", "deepseek", "DeepSeek", "");
        assert_eq!((r.account_name("deepseek"), r.label("deepseek", "DeepSeek"), r.accounts.len()), (None, "", 1));
    }

    #[test]
    fn agent_roles_match_the_extensions() {
        for source in [crate::pi::process::MODELS_EXTENSION, crate::pi::process::AGENTS_EXTENSION] {
            assert!(source.contains(r#"["scout", "planner", "worker", "reviewer"]"#), "agent roles differ");
        }
        assert!(ROLES.iter().map(|r| r.0).eq(["orchestrator", "vision", "scout", "planner", "worker", "reviewer"]));
    }
}
