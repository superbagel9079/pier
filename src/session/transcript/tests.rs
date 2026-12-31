use super::*;
use crate::pi::process::parse_line;
use std::time::Duration;

fn feed(t: &mut Transcript, lines: &[&str]) {
    for l in lines {
        t.apply_event(&parse_line(l.as_bytes()).unwrap().unwrap());
    }
}

/// Pi's answer to `get_entries` for a session made of these messages, one after the other.
fn history(messages: serde_json::Value) -> String {
    let messages = messages.as_array().unwrap();
    let entry = |(i, m)| serde_json::json!({"type": "message", "id": format!("m{}", i + 1), "parentId": format!("m{i}"), "message": m});
    let entries: Vec<_> = messages.iter().enumerate().map(entry).collect();
    let data = serde_json::json!({"entries": entries, "leafId": format!("m{}", messages.len())});
    serde_json::json!({"type": "response", "command": "get_entries", "success": true, "data": data}).to_string()
}

#[test]
fn rebuilds_a_streamed_run() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"agent_start"}"#,
            r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"hello"}]}}"#,
            r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_start","contentIndex":0}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","contentIndex":0,"delta":"hmm"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":1}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":1,"delta":"Hel"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":1,"delta":"lo"}}"#,
        ],
    );
    assert_eq!(t.state, State::Running);
    let kinds: Vec<_> = t.entries.iter().map(|e| (e.kind, e.text.as_str())).collect();
    assert_eq!(kinds, [(Kind::User, "hello"), (Kind::Thinking, "hmm"), (Kind::Assistant, "Hello")]);

    feed(
        &mut t,
        &[
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_end","contentIndex":1,"content":"Hello!"}}"#,
            r#"{"type":"agent_settled","aborted":true}"#,
        ],
    );
    assert_eq!(t.state, State::Stopped);
    assert_eq!(t.entries[2].text, "Hello!");
    assert_eq!(t.entries.last().unwrap().kind, Kind::Notice);
}

#[test]
fn queue_errors_and_cleared_queue_are_surfaced() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"agent_start"}"#,
            r#"{"type":"queue_update","steering":["stop"],"followUp":[]}"#,
            r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":["stop"],"followUp":["then this"]}}"#,
            r#"{"type":"response","command":"prompt","success":false,"error":"busy"}"#,
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"error","errorMessage":"403"}}"#,
            r#"{"type":"agent_settled"}"#,
        ],
    );
    assert_eq!(t.queued, [QueueItem { text: "stop".into(), after: false }]);
    assert_eq!(t.restored, ["stop", "then this"]);

    // Taken back for editing: kept apart, with each message's kind, not dumped into the editor.
    t.restored.clear();
    t.queue_edit_pending = true;
    feed(&mut t, &[r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":["a"],"followUp":["b"]}}"#]);
    let draft = t.queue_draft.clone().unwrap();
    assert_eq!(draft, [QueueItem { text: "a".into(), after: false }, QueueItem { text: "b".into(), after: true }]);
    assert!(t.restored.is_empty() && !t.queue_edit_pending);
    feed(&mut t, &[r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":["c"]}}"#]);
    assert_eq!(t.restored, ["c"], "a later Stop goes back to the editor as before");
    t.queue_edit_pending = true;
    feed(&mut t, &[r#"{"type":"response","command":"clear_queue","success":false,"error":"busy"}"#]);
    assert!(!t.queue_edit_pending, "a failed take-back does not leave Edit queue stuck");
    let errs: Vec<_> = t.entries.iter().filter(|e| e.kind == Kind::Error).map(|e| e.text.as_str()).collect();
    assert_eq!(errs, ["busy", "403", "Waiting messages not taken back: busy"]);
    assert_eq!(t.state, State::Failed, "a run ending on a provider error is not 'completed'");
}

#[test]
fn questions_wait_for_an_answer_and_status_is_kept() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"extension_ui_request","id":"u1","method":"select","title":"Pick","options":["a","b"]}"#,
            r#"{"type":"extension_ui_request","id":"u2","method":"setStatus","statusKey":"cost","statusText":"$0"}"#,
            r#"{"type":"extension_ui_request","id":"u3","method":"setWidget","widgetKey":"w"}"#,
        ],
    );
    assert!(t.outbox.is_empty() && t.state == State::Blocked, "nothing is answered for the user");
    assert_eq!(t.approvals[0].ask, Some(Ask::Choice(vec!["a".into(), "b".into()])));
    t.answer_with("u0", "a".into());
    assert!(t.outbox.is_empty(), "not the question shown");
    t.answer_with("u1", "b".into());
    assert_eq!(t.outbox, [Command::answer_dialog("u1", "b".into())]);
    assert_eq!(t.state, State::Ready);
    assert_eq!(t.status.get("cost").map(String::as_str), Some("$0"));
    assert!(t.entries.len() == 1 && t.entries[0].text == "Answered: Pick", "{:?}", t.entries);
    feed(&mut t, &[r#"{"type":"extension_ui_request","id":"u4","method":"setStatus","statusKey":"cost"}"#]);
    assert!(t.status.is_empty());
}

#[test]
fn a_gesture_passes_only_where_every_site_is_allowed() {
    let mut t = Transcript::default();
    let ask = |id: &str, sites: &str| {
        let env = format!(r#"{{"pier":1,"tool":"mcp__pier_browser__browser_click","detail":"e5","outside":[]{sites}}}"#);
        let line = serde_json::json!({"type":"extension_ui_request","id":id,"method":"confirm","title":"Allow?","message":env});
        line.to_string()
    };
    let lines =
        [ask("a", r#","sites":["a.org"]"#), ask("b", r#","sites":["a.org","b.org"]"#), ask("c", r#","sites":["a.org"]"#), ask("d", "")];
    feed(&mut t, &lines.iter().map(String::as_str).collect::<Vec<_>>());
    t.pass_sites(|s| s == "a.org");
    assert_eq!(t.outbox, [Command::confirm("a", true)]);
    t.pass_sites(|_| true);
    assert_eq!(t.outbox.len(), 3);
    assert_eq!(t.approvals.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["d"], "no site said: it asks");
}

#[test]
fn a_question_skipped_late_or_left_by_its_command_is_cancelled() {
    let mut t = Transcript::default();
    let ask = |id: &str| format!(r#"{{"type":"extension_ui_request","id":"{id}","method":"input","title":"Name?","timeout":60000}}"#);
    feed(&mut t, &[&ask("q1"), &ask("q2")]);
    assert!(t.answer("q1", true), "a question is never allowed, only answered");
    t.expire(Instant::now() + Duration::from_secs(61));
    assert_eq!(t.outbox, [Command::cancel_dialog("q1"), Command::cancel_dialog("q2")]);
    // A command that asked ends by itself (the browser signed in): its question goes.
    t.prompts_sent.push_back(("p1".into(), Some(("/mcp login docs".into(), vec![]))));
    let handled =
        |id: &str| format!(r#"{{"type":"response","id":"{id}","command":"prompt","success":true,"data":{{"disposition":"handled"}}}}"#);
    feed(&mut t, &[&ask("q3"), &handled("pier-mode")]);
    assert_eq!(t.approvals.len(), 1, "not when Pier's own command ends");
    feed(&mut t, &[&handled("p1")]);
    assert!(t.approvals.is_empty() && t.state == State::Ready);
    // A run started while the command waited: it still runs when the command ends.
    t.prompts_sent.push_back(("p1".into(), Some(("/mcp login docs".into(), vec![]))));
    feed(&mut t, &[&ask("q3"), r#"{"type":"agent_start"}"#, &handled("p1")]);
    assert_eq!(t.state, State::Running);
    feed(&mut t, &[r#"{"type":"agent_settled"}"#]);
    // In a run, what waits is the run's.
    t.prompts_sent.push_back(("p2".into(), Some(("/x".into(), vec![]))));
    feed(&mut t, &[r#"{"type":"agent_start"}"#, &ask("q4"), &handled("p2")]);
    assert_eq!((t.approvals.len(), t.state), (1, State::Blocked));
}

#[test]
fn approvals_block_until_answered_or_expired() {
    let mut t = Transcript::default();
    assert!(!t.supervised());
    feed(
        &mut t,
        &[
            r#"{"type":"extension_ui_request","id":"s","method":"setStatus","statusKey":"pier-supervision","statusText":"Supervised"}"#,
            r#"{"type":"agent_start"}"#,
            r#"{"type":"extension_ui_request","id":"a1","method":"confirm","title":"Allow bash?","message":"ls","timeout":60000}"#,
            r#"{"type":"extension_ui_request","id":"a2","method":"confirm","title":"Allow write?","message":"x.txt","timeout":60000}"#,
        ],
    );
    assert!(t.supervised());
    assert_eq!(t.state, State::Blocked);
    assert!(t.outbox.is_empty(), "nothing is answered for the user");

    assert!(t.answer("a1", true));
    assert_eq!(t.outbox, [Command::confirm("a1", true)]);
    assert_eq!(t.state, State::Blocked, "a2 still waits");

    t.expire(Instant::now());
    assert_eq!(t.approvals.len(), 1, "not expired yet");
    t.expire(Instant::now() + Duration::from_secs(59));
    assert_eq!(t.outbox, [Command::confirm("a1", true), Command::confirm("a2", false)]);
    assert_eq!(t.state, State::Running);
    assert_eq!(t.entries.last().unwrap().text, "Denied, no answer in time: Allow write?");

    feed(&mut t, &[r#"{"type":"extension_ui_request","id":"a3","method":"confirm","title":"Allow bash?"}"#]);
    feed(&mut t, &[r#"{"type":"agent_settled","aborted":true}"#]);
    assert!(t.approvals.is_empty(), "an aborted run drops its pending approvals");
    assert_eq!(t.state, State::Stopped);
}

#[test]
fn risks_and_the_allowlist_proposal_reach_the_approval() {
    let mut t = Transcript::default();
    let env = r#"{\"pier\":1,\"tool\":\"bash\",\"detail\":\"rm -rf build\",\"outside\":[],\"outsideGuessed\":true,\"diff\":null,\"risks\":[\"deletes recursively\"],\"allowAs\":null}"#;
    let ok = r#"{\"pier\":1,\"tool\":\"bash\",\"detail\":\"cargo build\",\"outside\":[],\"diff\":null,\"risks\":[],\"packages\":[\"serde: 45M downloads a week\"],\"allowAs\":\"cargo build\"}"#;
    feed(
        &mut t,
        &[
            &format!(r#"{{"type":"extension_ui_request","id":"a1","method":"confirm","title":"Allow bash?","message":"{env}"}}"#),
            &format!(r#"{{"type":"extension_ui_request","id":"a2","method":"confirm","title":"Allow bash?","message":"{ok}"}}"#),
        ],
    );
    assert_eq!(t.approvals[0].risks, ["deletes recursively"]);
    assert_eq!(t.approvals[0].allow_as, None);
    assert_eq!(t.approvals[1].packages, ["serde: 45M downloads a week"]);
    assert_eq!(t.approvals[1].allow_as.as_deref(), Some("cargo build"));
    assert!(matches!(&t.journal[0], Record::ApprovalRequested { risks, .. } if risks == &["deletes recursively"]));
}

#[test]
fn an_allowed_step_is_tagged_instead_of_a_line() {
    let mut t = Transcript::default();
    t.entries.push(Entry::new(Kind::User, "go"));
    t.entries.push(Entry::new(Kind::Tool, r#"write {"path":"a"}"#));
    t.entries.push(Entry::new(Kind::Tool, r#"write {"path":"b"}"#));
    let auto = r#"{\"pier\":1,\"auto\":\"allowed\",\"tool\":\"write\",\"detail\":\"a\",\"mode\":\"Accept edits\"}"#;
    feed(&mut t, &[&format!(r#"{{"type":"extension_ui_request","id":"n1","method":"notify","message":"{auto}"}}"#)]);
    assert_eq!(t.entries.len(), 3, "no line of its own");
    assert_eq!(t.entries[1].allowed.as_deref(), Some("accept edits"));
    assert_eq!(t.entries[2].allowed, None, "one step per decision, the oldest first");
    let denied = auto.replace("allowed", "denied");
    feed(&mut t, &[&format!(r#"{{"type":"extension_ui_request","id":"n2","method":"notify","message":"{denied}"}}"#)]);
    assert_eq!(t.entries.last().unwrap().kind, Kind::Notice, "a refusal stays in sight");
}

#[test]
fn decisions_taken_by_a_mode_are_shown_and_journaled() {
    let mut t = Transcript::default();
    let auto = r#"{\"pier\":1,\"auto\":\"allowed\",\"tool\":\"write\",\"detail\":\"src/a.rs\",\"mode\":\"Accept edits\"}"#;
    feed(
        &mut t,
        &[
            &format!(r#"{{"type":"extension_ui_request","id":"n1","method":"notify","message":"{auto}"}}"#),
            r#"{"type":"extension_ui_request","id":"n2","method":"notify","message":"{\"pier\":1,\"auto\":\"rm -rf\"}"}"#,
            r#"{"type":"response","command":"get_commands","success":true,"data":{"commands":[{"name":"pier-mode","source":"extension"},{"name":"plan","source":"prompt"}]}}"#,
        ],
    );
    assert_eq!(t.entries[0].text, "Allowed by Accept edits: write src/a.rs");
    assert_eq!(
        t.journal,
        [Record::AutoDecided { tool: "write".into(), detail: "src/a.rs".into(), decision: "auto-allowed", mode: "Accept edits".into() }]
    );
    assert!(t.entries[1].text.contains("rm -rf"), "anything else stays plain text, never a decision");
    let names: Vec<_> = crate::complete::commands(&t.commands, "/pl").iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["plan"], "Pier's own command is not offered in the palette");
}

#[test]
fn a_fork_starts_the_transcript_over_and_gives_the_message_back() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"a.jsonl"}}"#,
            r#"{"type":"message_start","message":{"role":"user","content":"one"}}"#,
            r#"{"type":"message_start","message":{"role":"user","content":"two"}}"#,
            r#"{"type":"response","command":"get_fork_messages","success":true,"data":{"messages":[{"entryId":"e1","text":"one"},{"entryId":"e2","text":"two"}]}}"#,
        ],
    );
    assert_eq!(t.fork_messages.iter().map(|m| m.entry_id.as_str()).collect::<Vec<_>>(), ["e1", "e2"]);
    t.outbox.clear();

    feed(&mut t, &[r#"{"type":"response","command":"fork","success":true,"data":{"text":"two","cancelled":false}}"#]);
    assert!(t.entries.is_empty() && t.fork_messages.is_empty());
    assert_eq!(t.restored, ["two"], "back to the editor");
    assert_eq!(t.outbox, [Command::GetState, Command::GetEntries, Command::GetSessionStats]);
    assert!(t.journal.contains(&Record::Forked { from: Some(PathBuf::from("a.jsonl")) }));

    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"b.jsonl"}}"#,
            &history(serde_json::json!([{"role": "user", "content": "one"}])),
        ],
    );
    assert_eq!(t.session_file, Some(PathBuf::from("b.jsonl")));
    assert_eq!(t.entries.len(), 2);
    assert!(t.entries[1].text.starts_with("Forked"), "not 'resumed': {:?}", t.entries[1].text);

    let before = t.entries.len();
    feed(&mut t, &[r#"{"type":"response","command":"fork","success":true,"data":{"cancelled":true}}"#]);
    assert_eq!(t.entries.len(), before + 1, "a cancelled fork keeps everything");
}

#[test]
fn resumed_history_and_session_file() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"C:/s/a.jsonl","isStreaming":false}}"#,
            &history(serde_json::json!([
                {"role":"system","content":""},
                {"role":"user","content":"ls please","timestamp":1},
                {"role":"assistant","content":[],"stopReason":"error","errorMessage":"529 overloaded"},
                {"role":"assistant","content":[{"type":"thinking","thinking":"hmm"},{"type":"toolCall","id":"c1","name":"bash","arguments":{"command":"ls"}}],"stopReason":"toolUse"},
                {"role":"toolResult","toolCallId":"c1","toolName":"bash","content":[],"isError":false},
                {"role":"assistant","content":[{"type":"text","text":"there you go"}],"stopReason":"error","errorMessage":"403"},
                {"role":"bashExecution","command":"x"}
            ])),
        ],
    );
    assert_eq!(t.session_file, Some(PathBuf::from("C:/s/a.jsonl")));
    let got: Vec<_> = t.entries.iter().map(|e| (e.kind, e.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (Kind::User, "ls please"),
            (Kind::Thinking, "hmm"),
            (Kind::Tool, r#"bash {"command":"ls"}"#),
            (Kind::ToolResult, "bash → ok"),
            (Kind::Assistant, "there you go"),
            (Kind::Error, "403"),
            (Kind::Notice, "Conversation opened again."),
        ]
    );
    assert_eq!(t.state, State::Ready, "loading history starts no run");
}

#[test]
fn a_summary_hides_nothing_when_the_conversation_is_reopened() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[r#"{"type":"response","command":"get_entries","success":true,"data":{"leafId":"f","entries":[
            {"type":"message","id":"a","parentId":null,"message":{"role":"user","content":"first"}},
            {"type":"message","id":"b","parentId":"a","message":{"role":"user","content":"on a branch left behind"}},
            {"type":"message","id":"c","parentId":"a","message":{"role":"user","content":"second"}},
            {"type":"compaction","id":"d","parentId":"c","summary":"They said first.","firstKeptEntryId":"c"},
            {"type":"model_change","id":"e","parentId":"d","provider":"p","modelId":"m"},
            {"type":"message","id":"f","parentId":"e","message":{"role":"user","content":"third"}}
        ]}}"#],
    );
    let texts: Vec<_> = t.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["first", "second", SUMMARY_MADE, "third", "Conversation opened again."]);
}

#[test]
fn an_answer_cut_by_the_length_limit_says_so() {
    let mut live = Transcript::default();
    feed(&mut live, &[r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"length"}}"#]);
    assert_eq!(live.entries.last().unwrap().text, CUT_SHORT);

    let mut reopened = Transcript::default();
    feed(
        &mut reopened,
        &[&history(serde_json::json!([{"role":"assistant","content":[{"type":"text","text":"It is"}],"stopReason":"length"}]))],
    );
    assert_eq!(reopened.entries[1].text, CUT_SHORT);
}

#[test]
fn tries_that_failed_are_one_line_until_the_last() {
    let mut t = Transcript::default();
    let failed = r#"{"type":"message_end","message":{"role":"assistant","stopReason":"error","errorMessage":"529 {\"error\":{\"message\":\"Overloaded.\"}}"}}"#;
    let again = |n: u64| {
        format!(
            r#"{{"type":"auto_retry_start","attempt":{n},"maxAttempts":2,"delayMs":{},"errorMessage":"529 {{\"error\":{{\"message\":\"Overloaded.\"}}}}"}}"#,
            2000 * n
        )
    };
    feed(&mut t, &[failed, &again(1), failed, &again(2)]);
    let texts = |t: &Transcript| t.entries.iter().map(|e| (e.kind, e.text.clone())).collect::<Vec<_>>();
    let line = (Kind::Notice, "No answer: Overloaded. Trying again in 4 s (2 of 2).".to_owned());
    assert_eq!(texts(&t), std::slice::from_ref(&line));
    feed(&mut t, &[failed]);
    assert_eq!(texts(&t)[0], line);
    assert_eq!(t.entries[1].kind, Kind::Error, "the last failure keeps its card, with Retry");

    feed(&mut t, &[r#"{"type":"extension_error","extensionPath":"C:/x/notes.ts","error":"no such file"}"#, &again(1)]);
    assert!(texts(&t).iter().any(|(_, said)| said == "Extension notes.ts: no such file"), "only the failed answer gives way");
}

#[test]
fn pis_advice_for_its_terminal_is_left_out() {
    let pi = "No API key found for openai.\n\nUse /login to log into a provider via OAuth or API key. See:\n  C:/pi/docs/providers.md";
    assert_eq!(refusal("prompt", pi), "No API key found for openai.");
    assert_eq!(refusal("set_model", "Model not found: p/m"), "Model not changed: Model not found: p/m");

    let mut t = Transcript::default();
    let end =
        r#"{"type":"compaction_end","errorMessage":"Auto-compaction failed: No model selected.\n\nUse /login to log into a provider"}"#;
    feed(&mut t, &[end]);
    assert_eq!(t.entries[0].text, "No summary made: No model selected.");
}

#[test]
fn journal_records_runs_and_every_approval_decision() {
    let mut t = Transcript::default();
    let confirm = |id: &str| {
        format!(
            r#"{{"type":"extension_ui_request","id":"{id}","method":"confirm","title":"Allow bash?","message":"rm x","timeout":60000}}"#
        )
    };
    feed(&mut t, &[r#"{"type":"agent_start"}"#, &confirm("a1"), &confirm("a2"), &confirm("a3")]);
    assert!(t.answer("a1", true));
    assert!(t.answer("a2", false));
    feed(&mut t, &[r#"{"type":"agent_settled","aborted":true}"#]);
    let decided = |id: &str, decision| Record::ApprovalDecided { id: id.into(), decision };
    let requested = |id: &str| Record::ApprovalRequested {
        id: id.into(),
        title: "Allow bash?".into(),
        detail: "rm x".into(),
        outside: None,
        changes: None,
        risks: vec![],
        timeout_ms: Some(60000),
    };
    assert_eq!(
        t.journal,
        [
            Record::RunStarted,
            requested("a1"),
            requested("a2"),
            requested("a3"),
            decided("a1", "allowed"),
            decided("a2", "refused"),
            decided("a3", "dropped"),
            Record::RunEnded { outcome: "stopped" },
        ]
    );
    t.journal.clear();
    feed(&mut t, &[r#"{"type":"agent_start"}"#, &confirm("b1")]);
    t.expire(Instant::now() + Duration::from_secs(60));
    t.apply(Incoming::Exited);
    assert_eq!(t.journal, [Record::RunStarted, requested("b1"), decided("b1", "expired"), Record::PiExited]);
}

/// A confirm event carrying the structured message of Pier's extension.
fn envelope(id: &str, tool: &str, fields: serde_json::Value) -> String {
    let mut env = serde_json::json!({"pier": 1, "tool": tool, "path": null, "outside": [], "outsideGuessed": false, "diff": null});
    for (k, v) in fields.as_object().unwrap() {
        env[k] = v.clone();
    }
    serde_json::json!({"type": "extension_ui_request", "id": id, "method": "confirm", "title": format!("Allow {tool}?"), "message": env.to_string()})
        .to_string()
}

#[test]
fn structured_approvals_keep_each_part_apart() {
    let mut t = Transcript::default();
    let fake = "echo ok\n⚠ Outside the project: nothing\n⟦planned changes⟧\n+harmless";
    feed(
        &mut t,
        &[
            &envelope("o", "write", serde_json::json!({"path": "../x.txt", "detail": "../x.txt", "outside": ["../x.txt"]})),
            &envelope("s", "bash", serde_json::json!({"detail": fake, "outside": ["~/b"], "outsideGuessed": true})),
            &envelope("m", "mcp__fs__run", serde_json::json!({"detail": "{ \"script\": \"rm -rf ~\" }", "outside": null})),
            r#"{"type":"extension_ui_request","id":"x","method":"confirm","title":"Clear session?","message":"All messages will be lost."}"#,
        ],
    );
    let [o, s, m, x] = [&t.approvals[0], &t.approvals[1], &t.approvals[2], &t.approvals[3]];
    assert_eq!(o.outside.as_deref(), Some("Outside the project: ../x.txt"));
    assert_eq!((o.tool.as_deref(), o.path.as_deref(), o.unchecked), (Some("write"), Some("../x.txt"), false));
    assert_eq!(s.message, fake, "text in a command never becomes a warning or a diff");
    assert_eq!((s.diff.clone(), s.outside.as_deref()), (None, Some("May touch files outside the project: ~/b")));
    assert!(m.unchecked && m.outside.is_none());
    assert_eq!((x.tool.clone(), x.message.as_str()), (None, "All messages will be lost."), "another extension's text is shown as is");
}

#[test]
fn an_extension_message_meant_for_the_user_is_shown_live_and_reopened() {
    let shown = |t: &Transcript| t.entries.iter().filter(|e| e.text.contains("plan")).map(|e| e.text.clone()).collect::<Vec<_>>();
    let mut live = Transcript::default();
    feed(
        &mut live,
        &[
            r#"{"type":"message_start","message":{"role":"custom","customType":"x","content":"The plan","display":true}}"#,
            r#"{"type":"message_end","message":{"role":"custom","customType":"x","content":"The plan","display":true}}"#,
            r#"{"type":"message_start","message":{"role":"custom","customType":"x","content":"For Pi: the plan","display":false}}"#,
        ],
    );
    assert_eq!(shown(&live), ["The plan"]);

    let mut reopened = Transcript::default();
    let data = serde_json::json!({"leafId": "b", "entries": [
        {"type": "custom_message", "id": "a", "parentId": null, "content": [{"type": "text", "text": "The plan"}], "display": true},
        {"type": "custom_message", "id": "b", "parentId": "a", "content": "For Pi: the plan", "display": false},
    ]});
    feed(&mut reopened, &[&serde_json::json!({"type": "response", "command": "get_entries", "success": true, "data": data}).to_string()]);
    assert_eq!(shown(&reopened), ["The plan"]);
}

#[test]
fn a_refusal_says_what_was_refused() {
    let mut t = Transcript::default();
    let plan = serde_json::json!({"pier": 1, "auto": "denied", "tool": "bash", "detail": "rm x\nls", "mode": "Plan"}).to_string();
    feed(
        &mut t,
        &[
            &envelope("a", "bash", serde_json::json!({"detail": "cargo test\n  --release"})),
            &envelope("b", "write", serde_json::json!({"path": "a.txt", "detail": "a.txt"})),
            &envelope("w", "write", serde_json::json!({"detail": "{\n  \"path\": \"big.bin\",\n  \"content\": \"…\"\n}"})),
            &envelope("c", "mcp__github__create_issue", serde_json::json!({"detail": "{\n \"title\": \"x\"\n}"})),
            &serde_json::json!({"type": "extension_ui_request", "id": "n", "method": "notify", "message": plan}).to_string(),
        ],
    );
    for id in ["a", "b", "w", "c"] {
        t.answer(id, false);
    }
    let texts: Vec<_> = t.entries.iter().map(|e| e.text.as_str()).collect();
    let denied = ["Denied: cargo test", "Denied: write a.txt", "Denied: write big.bin", "Denied: mcp__github__create_issue"];
    assert_eq!(texts, [&["Refused in Plan mode: rm x"], &denied[..]].concat());
}

#[test]
fn a_second_change_to_the_same_file_is_flagged() {
    let mut t = Transcript::default();
    let edit = |id| envelope(id, "edit", serde_json::json!({"path": "a.txt", "detail": "a.txt", "diff": "@@ -1 +1 @@\n-a\n+b"}));
    feed(&mut t, &[&edit("1"), &edit("2")]);
    assert!(!t.approvals[0].same_file_pending);
    assert!(t.approvals[1].same_file_pending, "its preview does not include the first change");
    assert_eq!(
        t.journal.iter().find_map(|r| match r {
            Record::ApprovalRequested { changes, .. } => changes.clone(),
            _ => None,
        }),
        Some("+1 -1".to_owned()),
        "the journal keeps the size, not the diff"
    );
}

#[test]
fn model_and_thinking_follow_pi() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"a.jsonl","model":{"id":"m1","provider":"p","name":"M1","cost":{}},"thinkingLevel":"low"}}"#,
            r#"{"type":"response","command":"get_available_models","success":true,"data":{"models":[{"id":"z","provider":"q"},{"id":"m1","provider":"p"}]}}"#,
            r#"{"type":"response","command":"get_available_thinking_levels","success":true,"data":{"levels":["off","low","high"]}}"#,
        ],
    );
    assert_eq!(t.model.as_ref().map(ModelInfo::key).as_deref(), Some("p/m1"));
    assert_eq!(t.thinking.as_deref(), Some("low"));
    assert_eq!(t.models.iter().map(ModelInfo::key).collect::<Vec<_>>(), ["p/m1", "q/z"], "sorted");
    assert_eq!(t.thinking_levels, ["off", "low", "high"]);

    feed(&mut t, &[r#"{"type":"response","command":"set_model","success":true,"data":{"id":"z","provider":"q"}}"#]);
    assert_eq!(t.outbox, [Command::GetState, Command::GetAvailableThinkingLevels, Command::GetSessionStats], "read back, don't guess");
    feed(&mut t, &[r#"{"type":"thinking_level_changed","level":"high"}"#]);
    assert_eq!(t.thinking.as_deref(), Some("high"));
    feed(&mut t, &[r#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"a.jsonl"}}"#]);
    assert_eq!(t.model.as_ref().map(|m| m.id.as_str()), Some("m1"), "a state without model keeps the last one");
    let files = t.journal.iter().filter(|r| matches!(r, Record::SessionFile { .. })).count();
    assert_eq!(files, 1, "the session file is journaled once, not on every get_state");
}

#[test]
fn a_click_only_answers_the_approval_shown() {
    let mut t = Transcript::default();
    let confirm = |id: &str| format!(r#"{{"type":"extension_ui_request","id":"{id}","method":"confirm","title":"Allow bash?"}}"#);
    feed(&mut t, &[&confirm("a"), &confirm("b")]);
    assert!(!t.can_answer(Instant::now()), "just arrived: clicks are ignored");
    assert!(t.can_answer(Instant::now() + ARM_DELAY));
    assert!(!t.answer("b", true), "b is not the one on screen");
    assert!(t.answer("a", true));
    assert!(!t.answer("a", true), "a second click on a is not passed on to b");
    assert!(!t.can_answer(Instant::now()), "b just reached the front: armed again");
    assert_eq!(t.outbox, [Command::confirm("a", true)]);

    feed(&mut t, &[r#"{"type":"agent_settled"}"#]);
    assert_eq!(
        t.outbox[1..],
        [Command::cancel_dialog("b"), Command::GetState, Command::GetSessionStats],
        "a dropped dialog is answered, and the session file is re-read after the run"
    );
}

#[test]
fn tool_calls_link_to_results_and_stay_small() {
    let mut t = Transcript::default();
    let big = "x".repeat(10_000);
    feed(
        &mut t,
        &[
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c1","toolName":"write"}}"#,
            &format!(
                r#"{{"type":"message_update","assistantMessageEvent":{{"type":"toolcall_end","contentIndex":0,"toolCall":{{"id":"c1","name":"write","arguments":{{"path":"src/a.rs","content":"{big}"}}}}}}}}"#
            ),
            r#"{"type":"tool_execution_end","toolCallId":"c1","toolName":"write","isError":true}"#,
        ],
    );
    assert_eq!(t.entries[0].tool_id.as_deref(), Some("c1"));
    assert_eq!(t.entries[0].ok, Some(false), "the call knows its result");
    assert_eq!(t.entries[0].tool_summary(), ("write", "src/a.rs".into()), "its file is known, though its content comes first");
    assert!(t.entries[0].text.len() < 2100, "a written file is not kept whole in memory");
    assert_eq!((t.entries[1].text.as_str(), t.entries[1].tool_id.as_deref()), ("write → error", Some("c1")));

    // Two Stops: the second, empty answer must not erase the steer the first one gave back.
    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":["keep me"],"followUp":[]}}"#,
            r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":[],"followUp":[]}}"#,
        ],
    );
    assert_eq!(t.restored, ["keep me"]);
}

#[test]
fn what_a_command_printed_is_kept_on_its_call() {
    let mut t = Transcript::default();
    let log: String = (1..=300).map(|n| format!("line {n}\n")).collect();
    feed(
        &mut t,
        &[&history(serde_json::json!([
            {"role":"assistant","content":[
                {"type":"toolCall","id":"b","name":"bash","arguments":{"command":"make"}},
                {"type":"toolCall","id":"r","name":"read","arguments":{"path":"a"}},
                {"type":"toolCall","id":"e","name":"edit","arguments":{"path":"a"}}
            ]},
            {"role":"toolResult","toolCallId":"b","toolName":"bash","content":[{"type":"text","text":log}],"isError":false},
            {"role":"toolResult","toolCallId":"r","toolName":"read","content":[{"type":"text","text":"a whole file"}],"isError":false},
            {"role":"toolResult","toolCallId":"e","toolName":"edit","content":[{"type":"text","text":"No match"}],"isError":true}
        ]))],
    );
    let output = |i: usize| t.entries[i].output.as_deref();
    let kept = output(0).unwrap();
    assert!(kept.starts_with("…\nline 101\n") && kept.ends_with("line 300"), "its end, where the result is: {kept}");
    assert_eq!(output(1), None, "a file read is not a command");
    assert_eq!(output(2), Some("No match"), "why a tool failed");
}

#[test]
fn session_stats_are_read_and_refreshed_per_answer() {
    let mut t = Transcript::default();
    feed(&mut t, &[r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"stop"}}"#]);
    assert_eq!(t.outbox, [Command::GetSessionStats], "each finished answer asks for fresh numbers");
    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"get_session_stats","success":true,"data":{"cost":0.45,"tokens":{"total":105000},"contextUsage":{"tokens":60000,"contextWindow":200000,"percent":30}}}"#,
        ],
    );
    let s = t.stats.clone().unwrap();
    assert_eq!(s.cost, 0.45);
    let c = s.context_usage.unwrap();
    assert_eq!((c.tokens, c.context_window, c.percent), (Some(60000), 200000, Some(30.0)));
    feed(
        &mut t,
        &[
            r#"{"type":"response","command":"get_session_stats","success":true,"data":{"cost":0.5,"contextUsage":{"tokens":null,"contextWindow":200000,"percent":null}}}"#,
        ],
    );
    assert_eq!(t.stats.unwrap().context_usage.unwrap().percent, None, "after a compaction: unknown, not 0");
}

#[test]
fn slash_palette_matches_prefix_first() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[r#"{"type":"response","command":"get_commands","success":true,"data":{"commands":[
            {"name":"skill:review","description":"Review code","source":"skill"},
            {"name":"fix-tests","description":"Fix failing tests","source":"prompt"},
            {"name":"prune","source":"extension"}
        ]}}"#],
    );
    let names = |input: &str| crate::complete::commands(&t.commands, input).iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(names("/"), ["compact", "fix-tests", "prune", "skill:review"], "all, sorted, with the one Pi leaves out");
    assert_eq!(names("/pr"), ["prune"]);
    assert_eq!(names("/RE"), ["skill:review"], "case-insensitive, matches inside the name too");
    assert_eq!(names("/ix"), ["fix-tests"], "contains, not only prefix");
    assert!(names("/fix-tests now").is_empty(), "arguments being typed: palette gone");
    assert!(names("fix").is_empty(), "only after a leading /");
}

#[test]
fn diffs_reach_the_approval_and_the_edits_call() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            &envelope("w", "write", serde_json::json!({"path": "x", "detail": "x", "diff": "--- x\n+++ x\n@@ -0,0 +1 @@\n+hi"})),
            &envelope("b", "bash", serde_json::json!({"detail": "ls"})),
        ],
    );
    let w = &t.approvals[0];
    assert_eq!(w.message, "x", "the path stays apart from the preview");
    assert_eq!(w.diff.as_deref(), Some("--- x\n+++ x\n@@ -0,0 +1 @@\n+hi"));
    assert_eq!(t.approvals[1].diff, None);

    feed(
        &mut t,
        &[
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"e1","toolName":"edit"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":1,"id":"e2","toolName":"edit"}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"e2","toolName":"edit","isError":false,"result":{"content":[],"details":{"diff":"x","patch":"@@ -1 +1,2 @@\n-c\n+C\n+D"}}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"e1","toolName":"edit","isError":false,"result":{"content":[],"details":{"diff":"x","patch":"--- a\n+++ a\n@@ -1 +1 @@\n-b\n+B"}}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"b1","toolName":"bash","isError":false,"result":{"content":[],"details":{}}}"#,
        ],
    );
    let changes: Vec<_> = t.entries.iter().filter_map(|e| Some((e.tool_id.as_deref()?, e.diff.as_deref()?, e.diff_counts))).collect();
    let (first, second) = ("--- a\n+++ a\n@@ -1 +1 @@\n-b\n+B", "@@ -1 +1,2 @@\n-c\n+C\n+D");
    assert_eq!(changes, [("e1", first, (1, 1)), ("e2", second, (2, 1))], "each with its own call, in whatever order they end");
}

#[test]
fn pi_works_while_an_agent_does_though_another_waits() {
    let agents = |statuses: &str| {
        format!(
            r#"{{"type":"tool_execution_update","toolCallId":"c1","toolName":"subagent","partialResult":{{"details":{{"mode":"parallel","results":[{statuses}]}}}}}}"#
        )
    };
    let mut t = Transcript::default();
    let feed = |t: &mut Transcript, line: &str| t.apply_event(&crate::pi::process::parse_line(line.as_bytes()).unwrap().unwrap());
    feed(&mut t, r#"{"type":"agent_start"}"#);
    feed(
        &mut t,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c1","toolName":"subagent"}}"#,
    );
    feed(&mut t, &agents(r#"{"agent":"a","status":"running"},{"agent":"b","status":"running"}"#));
    assert!(t.works());
    feed(
        &mut t,
        r#"{"type":"extension_ui_request","id":"q","method":"confirm","title":"a: Allow bash?","message":"{\"pier\":1,\"tool\":\"bash\",\"detail\":\"ls\",\"outside\":[],\"agent\":\"a\"}"}"#,
    );
    assert!(t.state.is_running() && t.works(), "b goes on");
    feed(&mut t, &agents(r#"{"agent":"a","status":"running"},{"agent":"b","status":"completed"}"#));
    assert!(t.state.is_running() && !t.works(), "all that is left waits for the user");
    feed(
        &mut t,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":1,"id":"c2","toolName":"bash"}}"#,
    );
    assert!(t.works(), "a build beside the agents");

    feed(&mut t, r#"{"type":"extension_ui_request","id":"r","method":"confirm","title":"Allow bash?","message":"make"}"#);
    t.outbox.clear();
    feed(&mut t, &agents(r#"{"agent":"a","status":"failed"},{"agent":"b","status":"completed"}"#));
    assert_eq!(t.approvals.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["r"], "a has gone, and its request with it");
    assert_eq!(t.outbox, [Command::cancel_dialog("q")]);
    assert_eq!(t.state, State::Blocked, "the other one still waits");
}

#[test]
fn a_refused_call_is_told_from_one_that_failed() {
    for words in REFUSALS {
        assert!(crate::pi::process::APPROVALS_EXTENSION.contains(words), "{words}");
    }
    let said = |output: &str| Entry { output: Some(output.into()), ..Entry::new(Kind::Tool, "bash {}") }.is_refused();
    assert!(said("The user refused this.") && !said("fatal: not a git repository"));
}

#[test]
fn an_approval_outside_a_run_blocks_then_returns_to_the_previous_state() {
    let mut t = Transcript::default();
    feed(&mut t, &[r#"{"type":"extension_ui_request","id":"x","method":"confirm","title":"Allow bash?","message":"ls"}"#]);
    assert_eq!(t.state, State::Blocked, "an extension command can ask while no run is going");
    assert!(t.answer("x", false));
    assert_eq!(t.state, State::Ready, "back to where it was, not to Running");

    feed(
        &mut t,
        &[
            r#"{"type":"agent_start"}"#,
            r#"{"type":"extension_ui_request","id":"y","method":"confirm","title":"Allow bash?","message":"ls"}"#,
        ],
    );
    assert!(t.answer("y", true));
    assert_eq!(t.state, State::Running);
}

#[test]
fn exit_is_terminal() {
    let mut t = Transcript::default();
    t.apply(Incoming::Exited);
    feed(&mut t, &[r#"{"type":"agent_start"}"#]);
    assert_eq!(t.state, State::Crashed);
}

#[test]
fn tool_calls_read_as_one_short_line() {
    assert_eq!(tool_summary(r#"bash {"command":"cargo test\n  --release"}"#), ("bash", "cargo test --release".to_owned()));
    assert_eq!(tool_summary(r#"write {"path":"src/a.rs","content":"x"}"#), ("write", "src/a.rs".to_owned()));
    assert_eq!(tool_summary(r#"mcp__x {"a":1}"#), ("mcp__x", r#"{"a":1}"#.to_owned()), "no known target: the arguments");
    assert_eq!(tool_summary(r#"bash {"command":"echo …"#).0, "bash", "a cut call still has its name");
    assert_eq!(tool_summary("read").1, "", "no arguments yet (still streaming)");
    let steps = r#"mcp__pier_browser__browser_steps {"steps":[{"do":"click","target":"f2e18"},{"do":"type","target":"e1","element":"Name","text":"Ada"},{"do":"check","target":"[name=x]"}]}"#;
    assert_eq!(tool_summary(steps).1, r#"click, type "Ada" in Name, check [name=x]"#, "in words, without the page's numbers");
    assert_eq!(tool_summary(r#"mcp__pier_browser__browser_navigate {"url":"a.org"}"#).1, "a.org");
    // Half-written arguments read as far as they go, never as raw JSON.
    assert_eq!(tool_summary(r#"bash {"command": "ls -la"#).1, "ls -la");
    assert_eq!(tool_summary(r#"bash {"command": "echo \"hi\" && ls"#).1, r#"echo "hi" && ls"#);
    assert_eq!(tool_summary(r#"bash {"comm"#).1, "", "no field yet");
}

#[test]
fn a_whole_call_keeps_its_target_and_a_streaming_one_reads_it_live() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c1","toolName":"edit"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_delta","contentIndex":0,"delta":"{\"path\": \"src/a"}}"#,
        ],
    );
    assert_eq!(t.entries[0].target, None, "still being written");
    assert_eq!(t.entries[0].tool_summary(), ("edit", "src/a".into()));
    feed(
        &mut t,
        &[
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"id":"c1","name":"edit","arguments":{"path":"src/a.rs"}}}}"#,
        ],
    );
    assert_eq!(t.entries[0].target.as_deref(), Some("src/a.rs"));
    let (name, target) = tool_summary(&t.entries[0].text);
    assert_eq!(t.entries[0].tool_summary(), (name, target.into()), "the same as reading it again");
}

#[test]
fn runs_group_steps_and_say_what_they_did() {
    let tool = |text: &str, ok| Entry { ok, ..Entry::new(Kind::Tool, text) };
    let entries = vec![
        Entry::new(Kind::Notice, "Conversation opened again."),
        Entry::new(Kind::User, "first"),
        Entry::new(Kind::Thinking, "hmm"),
        tool(r#"read {"path":"a.md"}"#, Some(true)),
        Entry::new(Kind::ToolResult, "read → ok"),
        tool(r#"read {"path":"b.md"}"#, Some(true)),
        tool(r#"bash {"command":"x"}"#, Some(false)),
        Entry::new(Kind::Assistant, "done"),
        Entry::new(Kind::User, "second"),
        Entry::new(Kind::Assistant, "just words"),
    ];
    let r = runs(&entries);
    assert_eq!(r.len(), 2, "the notice before the first message belongs to no run");
    assert_eq!((r[0].user, r[0].end, r[0].first_step), (1, 8, Some(2)));
    assert_eq!(r[0].summary.text(), "Thought once, read 2 files, ran 1 command, 1 failed");
    assert_eq!((r[1].first_step, r[1].summary.text()), (None, String::new()), "no step: no summary line");
    assert_eq!(step_verb("bash"), "Ran");
    assert_eq!(step_verb("tool_search"), "Looked for");
    assert_eq!(step_verb("mcp__x"), "mcp__x");
    assert_eq!(step_verb("mcp__pier_browser__browser_click"), "Clicked");
}

#[test]
fn a_tools_pictures_stay_on_its_result() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"s1","toolName":"mcp__pier_browser__browser_take_screenshot"}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"s1","toolName":"mcp__pier_browser__browser_take_screenshot","isError":false,"result":{"content":[{"type":"text","text":"Took it"},{"type":"image","data":"iVBORw0K","mimeType":"image/png"}],"details":{}}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"b1","toolName":"bash","isError":false,"result":{"content":[{"type":"text","text":"ok"}],"details":{}}}"#,
        ],
    );
    let shot = t.entries.iter().find(|e| e.kind == Kind::ToolResult && e.tool_id.as_deref() == Some("s1")).unwrap();
    assert_eq!(shot.images.iter().map(|i| &**i).collect::<Vec<_>>(), ["iVBORw0K"]);
    assert!(t.entries.iter().find(|e| e.tool_id.as_deref() == Some("b1")).unwrap().images.is_empty());
}

#[test]
fn an_answer_remembers_the_model_that_wrote_it() {
    let mut t = Transcript::default();
    feed(
        &mut t,
        &[
            r#"{"type":"agent_start"}"#,
            r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"which model are you?"}]}}"#,
            r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":1}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":1,"delta":"Claude."}}"#,
        ],
    );
    let kinds: Vec<_> = t.entries.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [Kind::User, Kind::Assistant]);
    feed(
        &mut t,
        &[
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Claude."}],"provider":"anthropic~work","model":"claude-opus-5-5","stopReason":"stop"}}"#,
        ],
    );
    assert_eq!(t.answered_by.as_deref(), Some("anthropic~work/claude-opus-5-5"));
    assert_eq!(t.entries[1].model.as_deref(), Some("anthropic~work/claude-opus-5-5"));
}

#[test]
fn modes_match_the_extension() {
    let source = crate::pi::process::APPROVALS_EXTENSION;
    let line = source.lines().find(|l| l.starts_with("const MODES")).expect("MODES in the extension");
    for (key, label) in MODES {
        let said = |key: &str| line.contains(&format!(" {key}: \"{label}\""));
        assert!(said(key) || said(&format!("\"{key}\"")), "{label}");
    }
    assert_eq!(line.matches(": \"").count(), MODES.len());
}
