//! The agents Pi calls: each one a separate `pi` run (Pier's `subagent` tool, extension/pier-agents.ts, or Pi's own
//! example), reported in the tool's details as it goes (`tool_execution_update`) and when it ends. Only what Pier shows
//! of them.

use serde_json::Value;
use std::path::Path;

/// The tool whose details carry the agents.
pub const TOOL: &str = "subagent";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Running,
    Done,
    Failed,
}

impl Status {
    /// Not ended yet.
    pub fn is_going(self) -> bool {
        matches!(self, Status::Waiting | Status::Running)
    }
}

/// One agent of a call.
#[derive(Debug, Clone, PartialEq)]
pub struct Agent {
    /// Its definition's name: scout, planner, worker…
    pub name: String,
    /// What it was asked.
    pub task: String,
    pub status: Status,
    /// `provider/id`, or the id alone.
    pub model: Option<String>,
    /// US dollars, so far.
    pub cost: f64,
    /// Tokens in its context at its last answer.
    pub context: u64,
    pub turns: u64,
    /// What it does now (`read src/config.rs`), or did last.
    pub doing: String,
    /// The last thing it said: its answer, once done.
    pub said: String,
    /// Why it failed, when it did.
    pub error: Option<String>,
    /// The git worktree it worked in, when it had one of its own (run in parallel, and able to write).
    pub worktree: Option<Worktree>,
    /// The files it wrote or edited, as its tool calls named them, each once.
    pub files: Vec<String>,
}

/// A worktree Pier's agents extension made for one agent: its folder, branch, the commit it started from, and the
/// repository (the main folder) its work goes back into.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Worktree {
    pub path: std::path::PathBuf,
    pub branch: String,
    pub base: String,
    pub repo: std::path::PathBuf,
}

/// How the agents of one call were run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Single,
    Parallel,
    /// One after the other, each given the last one's answer.
    Chain,
}

/// The agents of one `subagent` call.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub mode: Mode,
    pub agents: Vec<Agent>,
}

impl Call {
    /// From the tool's details: `{ mode, results: [...] }`. `None` when they are not that.
    pub fn from_details(details: &Value) -> Option<Self> {
        let results = details.get("results")?.as_array()?;
        let mode = match details.get("mode").and_then(Value::as_str) {
            Some("parallel") => Mode::Parallel,
            Some("chain") => Mode::Chain,
            _ => Mode::Single,
        };
        Some(Self { mode, agents: results.iter().map(agent).collect() })
    }

    pub fn running(&self) -> usize {
        self.agents.iter().filter(|a| a.status == Status::Running).count()
    }

    pub fn cost(&self) -> f64 {
        self.agents.iter().map(|a| a.cost).sum()
    }
}

fn agent(r: &Value) -> Agent {
    let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let usage = |k: &str| r.get("usage").and_then(|u| u.get(k));
    let failed = r.get("exitCode").and_then(Value::as_i64).is_some_and(|c| c != 0)
        || matches!(r.get("stopReason").and_then(Value::as_str), Some("error" | "aborted"));
    let status = match r.get("status").and_then(Value::as_str) {
        Some("pending") => Status::Waiting,
        Some("running") => Status::Running,
        Some("failed" | "aborted") => Status::Failed,
        Some("completed") => Status::Done,
        // Older versions: no status; still running until it has an exit code.
        _ if failed => Status::Failed,
        _ if r.get("exitCode").is_some_and(|c| !c.is_null()) => Status::Done,
        _ => Status::Running,
    };
    let messages = r.get("messages").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let error = r.get("errorMessage").and_then(Value::as_str).filter(|e| !e.is_empty()).map(str::to_owned);
    Agent {
        name: Some(text("agent")).filter(|n| !n.is_empty()).unwrap_or_else(|| "agent".into()),
        task: text("task"),
        status,
        model: r.get("model").and_then(Value::as_str).map(str::to_owned),
        cost: usage("cost").and_then(Value::as_f64).unwrap_or(0.0),
        context: usage("contextTokens").and_then(Value::as_u64).unwrap_or(0),
        turns: usage("turns").and_then(Value::as_u64).unwrap_or(0),
        doing: doing(messages),
        said: said(messages),
        error,
        worktree: r.get("worktree").and_then(worktree),
        files: files(messages),
    }
}

/// The files its `write` and `edit` calls changed (those whose result was not an error), each once.
fn files(messages: &[Value]) -> Vec<String> {
    let failed: std::collections::HashSet<&str> = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("toolResult") && m.get("isError").and_then(Value::as_bool) == Some(true))
        .filter_map(|m| m.get("toolCallId").and_then(Value::as_str))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for m in messages.iter().filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant")) {
        for call in m.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
            let name = call.get("name").and_then(Value::as_str).unwrap_or_default();
            if call.get("type").and_then(Value::as_str) != Some("toolCall") || !matches!(name, "write" | "edit" | "make_document") {
                continue;
            }
            if call.get("id").and_then(Value::as_str).is_some_and(|id| failed.contains(id)) {
                continue;
            }
            let path = call.get("arguments").and_then(|a| a.get("path")).and_then(Value::as_str).unwrap_or_default();
            if !path.is_empty() && !out.iter().any(|p| p == path) {
                out.push(path.to_owned());
            }
        }
    }
    out
}

impl Worktree {
    /// Made by Pier: Merge and Discard pass these to git (`branch -D`, `worktree remove --force`), and a session file or
    /// another extension must not make them name the user's own branch or folder.
    pub(crate) fn is_piers(&self) -> bool {
        // Windows does not tell cases apart, and git gives the folder's own: `Pier` where the logs made it.
        let path = self.path.to_string_lossy().to_lowercase();
        self.branch.starts_with("pier/")
            && crate::git::valid_branch(&self.branch)
            && self.base.bytes().all(|b| b.is_ascii_hexdigit())
            && !self.path.components().any(|c| c == std::path::Component::ParentDir)
            && Path::new(&path).ancestors().nth(2).is_some_and(|p| p.ends_with(Path::new("pier").join("worktrees")))
    }
}

/// The worktree an agent's result names, when Pier made it.
fn worktree(w: &Value) -> Option<Worktree> {
    let text = |k: &str| w.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let w = Worktree { path: text("path")?.into(), branch: text("branch")?, base: text("base")?, repo: text("repo")?.into() };
    Some(w).filter(Worktree::is_piers)
}

/// Its last tool call, as a step line says it (`read src/config.rs`).
fn doing(messages: &[Value]) -> String {
    for m in messages.iter().rev().filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant")) {
        let parts = m.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if let Some(call) = parts.iter().rev().find(|p| p.get("type").and_then(Value::as_str) == Some("toolCall")) {
            let name = call.get("name").and_then(Value::as_str).unwrap_or("tool");
            let args = call.get("arguments").map(Value::to_string).unwrap_or_default();
            let line = format!("{name} {args}");
            let (verb, target) = super::transcript::tool_summary(&line);
            return format!("{verb} {target}").trim().to_owned();
        }
    }
    String::new()
}

/// The text of its last answer.
fn said(messages: &[Value]) -> String {
    for m in messages.iter().rev().filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant")) {
        let parts = m.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if let Some(t) = parts
            .iter()
            .rev()
            .find_map(|p| (p.get("type").and_then(Value::as_str) == Some("text")).then(|| p.get("text")?.as_str()).flatten())
            && !t.trim().is_empty()
        {
            return t.trim().to_owned();
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_parallel_call_says_each_agent() {
        let details = json!({
            "mode": "parallel",
            "isError": false,
            "results": [
                {
                    "agent": "scout", "task": "find the config readers", "status": "completed", "exitCode": 0,
                    "model": "anthropic/claude-haiku-4-5",
                    "usage": { "cost": 0.012, "contextTokens": 8000, "turns": 3 },
                    "messages": [
                        { "role": "assistant", "content": [{ "type": "toolCall", "name": "read", "arguments": { "path": "src/config.rs" } }] },
                        { "role": "assistant", "content": [{ "type": "text", "text": "Four files read it." }] }
                    ]
                },
                {
                    "agent": "worker", "task": "fix it", "status": "running", "exitCode": null,
                    "worktree": { "path": "C:/x/pier/worktrees/repo-1/worker-1", "branch": "pier/worker-1", "base": "abc", "repo": "C:/repo" },
                    "usage": { "cost": 0.02 },
                    "messages": [{ "role": "assistant", "content": [{ "type": "toolCall", "name": "bash", "arguments": { "command": "cargo check" } }] }]
                }
            ]
        });
        let call = Call::from_details(&details).unwrap();
        assert_eq!(call.mode, Mode::Parallel);
        assert_eq!(call.running(), 1);
        assert!((call.cost() - 0.032).abs() < 1e-9);
        assert_eq!(call.agents[1].worktree.as_ref().map(|w| w.branch.as_str()), Some("pier/worker-1"));
        assert_eq!(call.agents[0].worktree, None);
        // Not one Pier's extension made: Discard would delete the user's own branch.
        for (k, v) in [("branch", "release"), ("base", "HEAD~3"), ("path", "C:/Users/x/project")] {
            let mut w = details["results"][1]["worktree"].clone();
            w[k] = json!(v);
            assert_eq!(worktree(&w), None, "{k} = {v}");
        }
        let [scout, worker] = &call.agents[..] else { panic!("two agents") };
        assert_eq!((scout.name.as_str(), scout.status, scout.turns), ("scout", Status::Done, 3));
        assert_eq!(scout.doing, "read src/config.rs");
        assert!(scout.files.is_empty(), "a read changes nothing");
        assert_eq!(scout.said, "Four files read it.");
        assert_eq!((worker.status, worker.doing.as_str()), (Status::Running, "bash cargo check"));
    }

    #[test]
    fn a_failed_agent_and_other_details() {
        let failed = json!({ "results": [{ "agent": "worker", "exitCode": 1, "errorMessage": "no key" }] });
        let call = Call::from_details(&failed).unwrap();
        assert_eq!((call.mode, call.agents[0].status), (Mode::Single, Status::Failed));
        assert_eq!(call.agents[0].error.as_deref(), Some("no key"));
        assert_eq!(Call::from_details(&json!({ "patch": "…" })), None);
    }

    #[test]
    fn an_agents_files_are_those_it_changed() {
        let call = Call::from_details(&json!({ "mode": "single", "results": [{
            "agent": "worker", "task": "t", "status": "done",
            "messages": [
                { "role": "assistant", "content": [
                    { "type": "toolCall", "id": "1", "name": "write", "arguments": { "path": "hello.txt", "content": "hi" } },
                    { "type": "toolCall", "id": "2", "name": "edit", "arguments": { "path": "locked.txt" } },
                    { "type": "toolCall", "id": "3", "name": "read", "arguments": { "path": "other.txt" } }
                ] },
                { "role": "toolResult", "toolCallId": "1", "isError": false },
                { "role": "toolResult", "toolCallId": "2", "isError": true },
                { "role": "assistant", "content": [{ "type": "toolCall", "id": "4", "name": "edit", "arguments": { "path": "hello.txt" } }] }
            ]
        }] }))
        .unwrap();
        assert_eq!(call.agents[0].files, ["hello.txt"]);
    }

    #[test]
    fn a_worktree_path_that_climbs_out_is_refused() {
        let at = |path: &str| worktree(&serde_json::json!({ "path": path, "branch": "pier/a", "base": "abc", "repo": "C:/r" })).is_some();
        assert!(at("C:/t/pier/worktrees/r/a"));
        assert!(!at("C:/t/pier/worktrees/../../../Users/pier/worktrees/r/a"));
    }
}
