use super::*;
use crate::checkpoint::Repo;
use crate::session::transcript::Entry;

#[test]
fn the_session_name_titles_the_tab() {
    use crate::pi::process::parse_line;
    let mut tab = Tab::offline("a");
    let feed = |tab: &mut Tab, line: &str| tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    feed(&mut tab, r#"{"type":"message_start","message":{"role":"user","content":"run the tests"}}"#);
    assert_eq!(tab.title(), "run the tests");
    feed(&mut tab, r#"{"type":"response","command":"get_state","success":true,"data":{"sessionName":"Parser tests"}}"#);
    assert_eq!(tab.title(), "Parser tests", "a name beats the first prompt");
    feed(&mut tab, r#"{"type":"session_info_changed","name":"A name that is far too long for a tab"}"#);
    assert_eq!(tab.title(), "A name that is far too long for a tab", "whole: the tab fades it out");
    feed(&mut tab, r#"{"type":"session_info_changed"}"#);
    assert_eq!(tab.title(), "run the tests", "cleared name: back to the prompt");
    feed(&mut tab, r#"{"type":"response","command":"set_session_name","success":true}"#);
    assert_eq!(tab.t.outbox, [Command::GetState], "the name is read back from Pi");
}

#[test]
fn a_fork_lets_the_original_go_before_its_own_file_is_written() {
    let file = std::env::temp_dir().join(format!("pier-held-{}", std::process::id()));
    std::fs::write(&file, "").unwrap();
    let mut tab = Tab::offline("a");
    tab.held = Some((file.clone(), std::fs::File::open(&file).unwrap()));
    tab.update(Instant::now());
    assert!(tab.held.is_some());
    tab.t.session_file = Some(file.with_extension("not-written-yet"));
    tab.update(Instant::now());
    assert!(tab.held.is_none());
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn nothing_is_sent_before_supervision() {
    let mut tab = Tab::offline("a");
    tab.input = "rm -rf".into();
    tab.submit();
    assert_eq!(tab.input, "rm -rf", "kept for later, not sent");
    assert_eq!(tab.t.entries.last().map(|e| e.text.as_str()), Some("Not sent: Pi is not ready yet."));
}

#[test]
fn edit_waits_for_pi_list_and_picks_the_right_occurrence() {
    use crate::pi::process::parse_line;
    let mut tab = Tab::offline("a");
    let list = r#"{"type":"response","command":"get_fork_messages","success":true,"data":{"messages":[{"entryId":"e1","text":"one"},{"entryId":"e2","text":"two"},{"entryId":"e3","text":"one"}]}}"#;
    // The first "one" is on a branch left behind: Pi's list has it, the tab does not show it.
    tab.t.entries = vec![Entry::new(Kind::User, "two"), Entry::new(Kind::User, "one")];
    tab.edit_message("one ", 0, false);
    assert_eq!(tab.edit_pending.as_ref().unwrap().after, 0, "the last one in Pi's list too (e3)");
    tab.update(Instant::now());
    assert!(tab.edit_pending.is_some(), "waits for Pi's answer");
    tab.t.apply_event(&parse_line(list.as_bytes()).unwrap().unwrap());
    tab.update(Instant::now());
    assert!(tab.edit_pending.is_none());
    assert!(!tab.t.entries.iter().any(|e| e.text.contains("no longer")), "the second \"one\" (e3) exists");

    tab.t.entries = vec![Entry::new(Kind::User, "one"); 3];
    tab.edit_message("one", 0, false);
    tab.t.apply_event(&parse_line(list.as_bytes()).unwrap().unwrap());
    tab.update(Instant::now());
    assert!(tab.t.entries.iter().any(|e| e.text.contains("no longer")), "there is no third \"one\"");
}

#[test]
fn a_first_message_waits_for_supervision_then_goes() {
    let mut tab = Tab::offline("a");
    tab.input = "write the notes".into();
    tab.send_when_ready = true;
    tab.update(Instant::now());
    assert!(tab.send_when_ready && tab.t.entries.is_empty(), "nothing tried before Pi is supervised");
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    tab.update(Instant::now());
    assert!(!tab.send_when_ready);
    // Tried (an offline tab has no Pi, so the send itself fails): the message comes back instead of being lost.
    assert!(tab.t.entries.iter().any(|e| e.text.starts_with("Cannot send")));
    assert_eq!(tab.input, "write the notes");
}

#[test]
fn a_message_pi_refuses_comes_back_with_its_images() {
    use crate::pi::process::parse_line;
    use crate::pi::protocol::ImageContent;
    let mut tab = Tab::offline("a");
    let image = ImageContent { kind: "image", data: "AAAA".into(), mime_type: "image/png".into() };
    // As if sent: Pier's own mode switch first, then the user's message; Pi answers in order.
    tab.t.prompt_sent(String::new(), None);
    tab.t.prompt_sent(String::new(), Some(("fix the bug".into(), vec![image.clone()])));
    let refused = r#"{"type":"response","command":"prompt","success":false,"error":"busy"}"#;
    tab.t.apply_event(&parse_line(r#"{"type":"response","command":"prompt","success":true}"#.as_bytes()).unwrap().unwrap());
    tab.t.apply_event(&parse_line(refused.as_bytes()).unwrap().unwrap());
    tab.input = "and the tests".into();
    tab.update(Instant::now());
    assert_eq!(tab.input, "fix the bug\nand the tests", "back before what was typed since");
    assert_eq!(tab.images.len(), 1);
    assert_eq!(tab.images[0].content, image);

    // A refusal of Pier's own prompt gives nothing back.
    tab.input.clear();
    tab.images.clear();
    tab.t.prompt_sent(String::new(), None);
    tab.t.apply_event(&parse_line(refused.as_bytes()).unwrap().unwrap());
    tab.update(Instant::now());
    assert!(tab.input.is_empty() && tab.images.is_empty());
}

#[test]
fn messages_pi_never_answered_come_back_when_it_exits() {
    let mut tab = Tab::offline("a");
    tab.t.prompt_sent(String::new(), Some(("one".into(), vec![])));
    tab.t.prompt_sent(String::new(), None);
    tab.t.prompt_sent(String::new(), Some(("two".into(), vec![])));
    tab.t.apply(crate::pi::process::Incoming::Exited);
    tab.update(Instant::now());
    assert_eq!(tab.input, "one\ntwo");
}

#[test]
fn a_message_waits_for_its_checkpoint_and_restore_waits_for_the_run() {
    let root = std::env::temp_dir().join(format!("pier-ws-checkpoint-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let work = root.join("project");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("a.txt"), "one").unwrap();
    let mut tab = Tab::offline(work.to_str().unwrap());
    tab.checkpoints = Some(Checkpoints::new(Worker::start(Repo::new(&root.join("shadow"), &work), || {})));
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let settle = |tab: &mut Tab| {
        for _ in 0..1200 {
            tab.update(Instant::now());
            if tab.waiting.is_empty() && !tab.restoring {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("checkpoint never finished");
    };

    tab.input = "change a.txt".into();
    tab.submit();
    assert_eq!(tab.waiting.len(), 1, "held until the files are saved");
    tab.input = "and b".into();
    tab.submit();
    assert!(
        matches!(tab.waiting.back(), Some(Command::Prompt { streaming_behavior: Some(_), .. })),
        "a second message before the first reached Pi is a steer"
    );
    settle(&mut tab);
    let saved: Vec<_> = tab.t.entries.iter().filter_map(|e| e.checkpoint.clone()).collect();
    assert_eq!(saved.len(), 2);

    std::fs::write(work.join("a.txt"), "two").unwrap();
    tab.t.state = State::Running;
    tab.restore(&saved[0]);
    assert!(!tab.restoring, "refused during a run");
    assert_eq!(std::fs::read_to_string(work.join("a.txt")).unwrap(), "two");

    tab.t.state = State::Completed;
    tab.restore(&saved[0]);
    settle(&mut tab);
    assert_eq!(std::fs::read_to_string(work.join("a.txt")).unwrap(), "one");
    assert_eq!(tab.t.entries.iter().filter(|e| e.kind == Kind::Checkpoint).count(), 3, "plus the undo point");
    assert!(tab.t.journal.iter().any(|r| matches!(r, Record::CheckpointRestored { .. })));
    // The list comes after the cleanup: no git is left in the folder.
    let line = tab.checkpoints.take().unwrap();
    line.send(Job::ListFiles);
    line.done.recv().unwrap();
    drop(tab);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_document_a_program_changed_shows_what_changed_then_and_once_reopened() {
    let root = std::env::temp_dir().join(format!("pier-ws-documents-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let work = root.join("project");
    std::fs::create_dir_all(&work).unwrap();
    let write = |name: &str, text: &str| {
        std::fs::write(work.join("from.csv"), text).unwrap();
        crate::document::make(&work.join("from.csv"), &work.join(name)).unwrap();
    };
    write("prices.xlsx", "Tea,Price\nMint,3\n");
    let mut tab = Tab::offline(work.to_str().unwrap());
    tab.checkpoints = Some(Checkpoints::new(Worker::start(Repo::new(&root.join("shadow"), &work), || {})));
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let until = |tab: &mut Tab, done: &dyn Fn(&Tab) -> bool| {
        for _ in 0..1200 {
            tab.update(Instant::now());
            if done(tab) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("never done");
    };
    // Two messages of one run, a change after each: both are the run's.
    for (text, price) in [("four", "4"), ("and five", "5")] {
        tab.input = text.into();
        tab.t.state = State::Running;
        tab.submit();
        until(&mut tab, &|t| t.waiting.is_empty());
        tab.t.state = State::Running;
        write("prices.xlsx", &format!("Tea,Price\nMint,{price}\n"));
        if price == "4" {
            write("new.docx", "Tea\n");
        }
    }
    std::fs::write(work.join("~$new.docx"), "kept by Word while it is open").unwrap();
    let first = tab.t.entries.iter().find_map(|e| e.checkpoint.clone()).unwrap();
    let mut message = Entry::new(Kind::User, "four");
    message.sent_at = Some(7);
    tab.t.entries.push(message);
    let documents = |t: &Tab| t.t.entries.iter().flat_map(|e| e.documents.clone()).collect::<Vec<_>>();
    let settled = |tab: &mut Tab| {
        tab.t.apply_event(&crate::pi::process::parse_line(br#"{"type":"agent_settled"}"#).unwrap().unwrap());
    };
    settled(&mut tab);
    until(&mut tab, &|t| !documents(t).is_empty());
    // Started again by an extension, with no message: of the same one.
    write("later.docx", "Tea\n");
    settled(&mut tab);
    until(&mut tab, &|t| documents(t).len() == 3);
    let mut seen = documents(&tab);
    let later = seen.remove(0);
    assert_eq!(later.path, "later.docx");
    let names: Vec<_> = seen.iter().map(|d| (d.path.as_str(), d.counts)).collect();
    assert_eq!(names, [("new.docx", (seen[0].counts.0, 0)), ("prices.xlsx", (1, 1))]);
    assert!(seen[1].diff.contains("-Mint,3\n+Mint,5"), "{}", seen[1].diff);

    // Read back from Pi's file: only the message and its time are known.
    write("prices.xlsx", "Tea,Price\nMint,9\n");
    let mut message = Entry::new(Kind::User, "four");
    message.sent_at = Some(7);
    tab.t.entries = vec![message];
    // What reading a message noted, had Pi been there.
    tab.checkpoints.as_ref().unwrap().send(Job::Note { sent_at: 7, id: first });
    tab.t.history_loaded = true;
    until(&mut tab, &|t| !documents(t).is_empty());
    seen.insert(0, later);
    assert_eq!(documents(&tab), seen, "not what was changed since by someone else");
    drop(tab);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn images_wait_for_a_model_that_reads_them_and_mentions_complete() {
    use crate::pi::protocol::ModelInfo;
    let mut tab = Tab::offline("a");
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let model = |input: &[&str]| ModelInfo {
        id: "m".into(),
        provider: "p".into(),
        name: None,
        reasoning: false,
        input: input.iter().map(|s| s.to_string()).collect(),
    };
    tab.t.model = Some(model(&["text"]));
    tab.attach(Image::from_rgba(1, 1, &[0, 0, 0, 255]));
    tab.attach(Err("big.png: too big".into()));
    assert_eq!(tab.images.len(), 1);
    tab.submit();
    assert_eq!(tab.images.len(), 1, "kept: the model would not see it");
    assert!(tab.t.entries.last().unwrap().text.contains("does not read images"));
    tab.t.model = Some(model(&["text", "image"]));
    tab.submit();
    assert!(tab.images.is_empty(), "an image alone, without text, is a message too");
    tab.update(Instant::now());
    assert!(tab.images.len() == 1 && tab.input.is_empty(), "offline the send fails: the image comes back, no empty line");
    tab.images.clear();

    let (go, wait) = std::sync::mpsc::channel::<()>();
    tab.attach_later(move || {
        let _ = wait.recv(); // held until the test lets it finish
        Image::from_rgba(1, 1, &[0, 0, 0, 255])
    });
    tab.input = "look".into();
    tab.submit();
    assert_eq!(tab.input, "look", "not sent while the image is being prepared");
    go.send(()).unwrap();
    for _ in 0..100 {
        tab.update(Instant::now());
        if tab.preparing_images() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(tab.images.len(), 1, "the prepared image joins the next message");

    tab.files = ["src/main.rs", "src/app/mod.rs"].map(String::from).to_vec();
    tab.input = "look at @mai".into();
    assert_eq!(tab.file_suggestions(8), Some((vec!["src/main.rs".to_owned()], 1)));
    tab.mention("src/main.rs");
    assert_eq!(tab.input, "look at @src/main.rs ");
    assert_eq!(tab.file_suggestions(8), None);
    assert!(!tab.files_asked, "the next @ asks for a fresh list");
}

#[test]
fn the_queue_is_edited_away_from_pi_and_sent_back_in_order() {
    use crate::session::transcript::QueueItem;
    let root = std::env::temp_dir().join(format!("pier-ws-queue-{}", std::process::id()));
    let work = root.join("project");
    std::fs::create_dir_all(&work).unwrap();
    let mut tab = Tab::offline(work.to_str().unwrap());
    // A checkpoint worker holds each message in `waiting`, where the test can read what would go to Pi.
    tab.checkpoints = Some(Checkpoints::new(Worker::start(Repo::new(&root.join("shadow"), &work), || {})));
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    tab.t.state = State::Running;
    tab.input = "after you're done".into();
    tab.queue_after();
    assert!(matches!(tab.waiting.back(), Some(Command::Prompt { streaming_behavior: Some(StreamingBehavior::FollowUp), .. })));

    tab.t.queued = vec![QueueItem { text: "x".into(), after: false }];
    tab.edit_queue();
    assert!(tab.t.queue_edit_pending);
    for _ in 0..1200 {
        tab.update(Instant::now());
        if tab.waiting.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    tab.t.state = State::Completed; // the run ended while the user was editing
    tab.t.queue_draft = Some(vec![
        QueueItem { text: "first".into(), after: false },
        QueueItem { text: "  ".into(), after: false },
        QueueItem { text: "last".into(), after: true },
    ]);
    tab.send_queue_back();
    let sent: Vec<_> = tab
        .waiting
        .iter()
        .map(|c| match c {
            Command::Prompt { message, streaming_behavior, .. } => (message.as_str(), *streaming_behavior),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(sent, [("first", None), ("last", Some(StreamingBehavior::FollowUp))], "blank dropped; the first starts a run");
    assert!(tab.t.queue_draft.is_none());
    drop(tab);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn checkpoints_pair_with_their_message_by_text_even_after_stop() {
    let root = std::env::temp_dir().join(format!("pier-ws-pairing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let work = root.join("project");
    std::fs::create_dir_all(&work).unwrap();
    let mut tab = Tab::offline(work.to_str().unwrap());
    tab.checkpoints = Some(Checkpoints::new(Worker::start(Repo::new(&root.join("shadow"), &work), || {})));
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let settle = |tab: &mut Tab| {
        for _ in 0..1500 {
            tab.update(Instant::now());
            if tab.waiting.is_empty() && tab.orphan_snapshots == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("checkpoints never came back");
    };
    tab.t.state = State::Running;
    tab.input = "X".into();
    tab.submit(); // a steer…
    tab.stop(); // …taken back before it reached Pi
    assert!(tab.waiting.is_empty() && tab.t.restored == ["X"], "back to the editor, not sent after the Stop");
    tab.t.state = State::Stopped;
    tab.t.restored.clear();
    for text in ["A", "B"] {
        tab.input = text.into();
        tab.submit();
        settle(&mut tab);
    }
    let pairs = tab.checkpoints_by_message();
    assert!(pairs.is_empty(), "Pi has read none of them yet");
    let orphan = tab.t.entries.iter().filter(|e| e.text == "Files saved (message not sent)").count();
    assert_eq!(orphan, 1);
    drop(tab);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_reopened_conversation_finds_its_checkpoints_again() {
    let root = std::env::temp_dir().join(format!("pier-ws-reopened-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let work = root.join("project");
    std::fs::create_dir_all(&work).unwrap();
    let open = || {
        let mut tab = Tab::offline(work.to_str().unwrap());
        tab.checkpoints = Some(Checkpoints::new(Worker::start(Repo::new(&root.join("shadow"), &work), || {})));
        tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
        tab
    };
    let feed = |tab: &mut Tab, line: &str| tab.t.apply_event(&crate::pi::process::parse_line(line.as_bytes()).unwrap().unwrap());
    let until = |tab: &mut Tab, done: &dyn Fn(&Tab) -> bool| {
        for _ in 0..1500 {
            tab.update(Instant::now());
            if done(tab) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the checkpoints never came");
    };

    let mut tab = open();
    // The first "go on" is lost on its way to Pi, then sent again: the message Pi read is the second.
    for (text, read_at) in [("go on", None), ("go on", Some(20)), ("go on", Some(30))] {
        tab.input = text.into();
        tab.submit();
        until(&mut tab, &|t| t.waiting.is_empty());
        if let Some(at) = read_at {
            feed(&mut tab, &format!(r#"{{"type":"message_start","message":{{"role":"user","content":"{text}","timestamp":{at}}}}}"#));
            tab.update(Instant::now());
        }
    }
    let taken: Vec<String> = tab.t.entries.iter().filter_map(|e| e.checkpoint.clone()).collect();
    assert_eq!(taken.len(), 3);
    // The list comes after the notes: they are written.
    let line = tab.checkpoints.take().unwrap();
    line.send(Job::ListFiles);
    line.done.recv().unwrap();
    drop((tab, line));

    let mut tab = open();
    feed(
        &mut tab,
        r#"{"type":"response","command":"get_entries","success":true,"data":{"leafId":"c","entries":[
            {"type":"message","id":"a","parentId":null,"message":{"role":"user","content":"go on","timestamp":10}},
            {"type":"message","id":"b","parentId":"a","message":{"role":"user","content":"go on","timestamp":20}},
            {"type":"message","id":"c","parentId":"b","message":{"role":"user","content":"go on","timestamp":30}}]}}"#,
    );
    until(&mut tab, &|t| t.t.entries.iter().any(|e| e.checkpoint.is_some()));
    let pairs = tab.checkpoints_by_message();
    assert_eq!((pairs.get(&0), pairs.get(&1), pairs.get(&2)), (None, Some(&taken[1].as_str()), Some(&taken[2].as_str())));
    drop(tab);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_same_words_sent_twice_keep_each_their_checkpoint() {
    let mut tab = Tab::offline("a");
    let entry = |kind, text: &str| Entry::new(kind, text);
    let saved =
        |id: &str, before: &str| Entry { checkpoint: Some(id.into()), before: Some(before.into()), ..Entry::new(Kind::Checkpoint, "") };
    tab.t.entries = vec![
        entry(Kind::User, "continue"), // from a resumed conversation: no checkpoint of its own
        saved("c1", "continue"),
        entry(Kind::User, "continue"),
        saved("lost", "continue"), // taken back before Pi read it…
        saved("c2", "continue"),   // …then sent again
        entry(Kind::User, "continue"),
    ];
    let pairs = tab.checkpoints_by_message();
    assert_eq!((pairs.get(&0), pairs.get(&2), pairs.get(&5)), (None, Some(&"c1"), Some(&"c2")));
    tab.edit_message("continue", 1, true);
    assert_eq!(tab.edit_pending.as_ref().unwrap().checkpoint.as_deref(), Some("c1"));
}

#[test]
fn answers_out_of_order_give_back_the_message_refused() {
    let mut tab = Tab::offline("a");
    tab.t.prompt_sent("pier-1".into(), Some(("first".into(), vec![])));
    assert!(tab.busy() && tab.run_going(), "the next one is queued, not refused");
    tab.t.prompt_sent("pier-2".into(), Some(("second".into(), vec![])));
    for line in [
        r#"{"id":"pier-2","type":"response","command":"prompt","success":false,"error":"busy"}"#,
        r#"{"id":"pier-1","type":"response","command":"prompt","success":true,"data":{"disposition":"started"}}"#,
    ] {
        tab.t.apply_event(&crate::pi::process::parse_line(line.as_bytes()).unwrap().unwrap());
    }
    tab.update(Instant::now());
    assert_eq!(tab.input, "second");
    assert!(!tab.busy());
}

#[test]
fn a_queued_messages_images_come_back_on_stop_or_exit_unless_read() {
    use crate::pi::protocol::ImageContent;
    let queued = || {
        let mut tab = Tab::offline("a");
        let image = ImageContent { kind: "image", data: "AAAA".into(), mime_type: "image/png".into() };
        tab.t.prompt_sent("p".into(), Some(("look".into(), vec![image])));
        feed(&mut tab, r#"{"id":"p","type":"response","command":"prompt","success":true,"data":{"disposition":"queued"}}"#);
        feed(&mut tab, r#"{"type":"queue_update","steering":["look"],"followUp":[]}"#);
        tab
    };
    fn feed(tab: &mut Tab, line: &str) {
        tab.t.apply_event(&crate::pi::process::parse_line(line.as_bytes()).unwrap().unwrap());
    }
    let mut stopped = queued();
    feed(&mut stopped, r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":["look"],"followUp":[]}}"#);
    stopped.update(Instant::now());
    assert_eq!((stopped.input.as_str(), stopped.images.len()), ("look", 1));

    let mut dead = queued();
    dead.t.apply(crate::pi::process::Incoming::Exited);
    dead.update(Instant::now());
    assert_eq!((dead.input.as_str(), dead.images.len()), ("look", 1));

    let mut read = queued();
    // Made smaller by Pi: neither the words nor the picture are quite those sent.
    feed(
        &mut read,
        r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"look\n\n[Image: original 4000x2000]"},{"type":"image","data":"BBBB","mimeType":"image/png"}]}}"#,
    );
    feed(&mut read, r#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":[],"followUp":[]}}"#);
    read.update(Instant::now());
    assert!(read.images.is_empty(), "Pi has read it");
}

#[test]
fn retry_sends_the_last_message_again_and_keeps_the_draft() {
    use crate::pi::process::parse_line;
    let mut tab = Tab::offline("a");
    let feed = |tab: &mut Tab, line: &str| tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    feed(
        &mut tab,
        r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"TEST"},{"type":"image","data":"/9j/AAAA","mimeType":"image/jpeg"}]}}"#,
    );
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    tab.input = "half written".into();
    tab.retry();
    // Tried (an offline tab has no Pi): the retried message is what came back, with its image; the draft is kept.
    assert_eq!(tab.input, "half written");
    assert!(tab.t.entries.iter().any(|e| e.text.starts_with("Cannot send")), "the retry was sent");
    tab.update(Instant::now());
    assert!(tab.input.starts_with("TEST"), "the retried text, given back: {:?}", tab.input);
    assert_eq!(tab.images.last().map(|i| i.content.mime_type.as_str()), Some("image/jpeg"));
}

#[test]
fn retry_carries_on_when_pi_had_done_part_of_the_work() {
    let mut tab = Tab::offline("a");
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let step = |ok| Entry { ok: Some(ok), ..Entry::new(Kind::Tool, "write {}") };
    let message = Entry { images: vec!["/9j/AAAA".into()], ..Entry::new(Kind::User, "Port the parser") };
    // An offline tab has no Pi: what was sent comes back to the editor.
    let sent = |tab: &mut Tab| {
        (tab.input, tab.images) = (String::new(), vec![]);
        tab.retry();
        tab.update(Instant::now());
        (tab.input.clone(), tab.images.len())
    };
    tab.t.entries = vec![step(true), message.clone(), step(false), Entry::new(Kind::Error, "429")];
    assert_eq!(sent(&mut tab), ("Port the parser".into(), 1), "nothing done for this message");
    tab.t.entries = vec![message, step(true), Entry::new(Kind::Error, "429")];
    assert_eq!(sent(&mut tab), (CARRY_ON.into(), 0));
}

#[test]
fn a_tab_opened_again_keeps_its_place_and_what_was_written() {
    let mut old = Tab::offline("a");
    let id = old.id;
    old.t.prompt_sent(String::new(), Some(("sent as Pi quit".into(), vec![])));
    old.t.apply(crate::pi::process::Incoming::Exited);
    old.update(Instant::now());
    old.attach(Image::from_rgba(1, 1, &[0, 0, 0, 255]));
    let mut tab = Tab::offline("a");
    tab.take_over(&mut old);
    assert_eq!((tab.id, tab.input.as_str(), tab.images.len()), (id, "sent as Pi quit", 1));
    assert!(!old.has_additions() && old.input.is_empty());
}

#[test]
fn a_tab_opened_again_keeps_the_undo_of_a_restore() {
    let history = r#"{"type":"response","command":"get_entries","success":true,"data":{"leafId":"a","entries":[
        {"type":"message","id":"a","parentId":null,"message":{"role":"user","content":"go on"}}]}}"#;
    let undo = Entry { checkpoint: Some("c1".into()), ..Entry::new(Kind::Checkpoint, "Files before the restore") };
    for written in [true, false] {
        let mut old = Tab::offline("a");
        old.t.entries = vec![Entry::new(Kind::User, "go on"), undo.clone(), Entry::new(Kind::Notice, "Files restored.")];
        let mut tab = Tab::offline("a");
        tab.t.awaiting_history = written;
        tab.take_over(&mut old);
        // That Pi quits too, before its history came.
        let mut old = std::mem::replace(&mut tab, Tab::offline("a"));
        tab.t.awaiting_history = written;
        tab.take_over(&mut old);
        if written {
            tab.t.apply_event(&crate::pi::process::parse_line(history.as_bytes()).unwrap().unwrap());
        }
        assert_eq!(tab.t.entries.last().and_then(|e| e.checkpoint.as_deref()), Some("c1"));
    }
}

#[test]
fn compact_asks_pi_for_a_summary_instead_of_being_a_message() {
    use crate::pi::process::parse_line;
    let mut tab = Tab::offline("a");
    let feed = |tab: &mut Tab, line: &str| tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    assert_eq!(tab.compact_asked("/compact"), Some(""));
    assert_eq!(tab.compact_asked("/compact keep the API"), Some(" keep the API"));
    assert_eq!(tab.compact_asked("/compacted"), None);

    tab.t.state = State::Running;
    tab.input = "/compact".into();
    tab.submit();
    assert_eq!(tab.input, "/compact", "refused while Pi works: it would stop it");

    // As once Pi has the command: it takes no message until it is done, and Stop is there.
    tab.t.state = State::Completed;
    tab.t.summarising = true;
    feed(&mut tab, r#"{"type":"compaction_start","reason":"manual"}"#);
    assert!(tab.run_going());
    tab.input = "next".into();
    tab.submit();
    assert_eq!(tab.input, "next");
    let before = tab.t.entries.len();
    feed(
        &mut tab,
        r#"{"type":"compaction_end","reason":"manual","aborted":false,"errorMessage":"Compaction failed: Nothing to compact (session too small)"}"#,
    );
    feed(&mut tab, r#"{"type":"response","command":"compact","success":false,"error":"Nothing to compact (session too small)"}"#);
    assert_eq!(tab.t.entries.len(), before + 1, "said once");
    assert!(!tab.busy());

    let own = r#"{"type":"response","command":"get_commands","success":true,"data":{"commands":[{"name":"compact","source":"prompt"}]}}"#;
    feed(&mut tab, own);
    assert_eq!(tab.compact_asked("/compact"), None, "a template of that name goes to Pi as any other");
}

#[test]
fn stop_gives_back_a_waiting_message_with_its_images() {
    let mut tab = Tab::offline("a");
    let image = crate::pi::protocol::ImageContent { kind: "image", data: "/9j/AAAA".into(), mime_type: "image/jpeg".into() };
    tab.waiting.push_back(Command::Prompt { message: "look".into(), streaming_behavior: None, images: vec![image] });
    assert!(tab.unsent() == "look" && tab.unread_images(), "closing now would lose it");
    tab.stop();
    tab.update(Instant::now());
    assert_eq!(tab.input, "look");
    assert_eq!(tab.images.len(), 1, "the screenshot comes back with its text");
}

#[test]
fn an_image_that_cannot_be_prepared_still_lets_messages_go() {
    let mut tab = Tab::offline("a");
    tab.attach_later(|| panic!("a broken picture"));
    for _ in 0..100 {
        tab.update(Instant::now());
        if tab.preparing_images() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(tab.preparing_images(), 0, "the count comes down");
    assert!(tab.t.entries.iter().any(|e| e.text.contains("cannot read the image")));
}

#[test]
fn a_message_whose_picture_pi_made_smaller_keeps_its_checkpoint() {
    let mut tab = Tab::offline("a");
    let saved =
        |id: &str, before: &str| Entry { checkpoint: Some(id.into()), before: Some(before.into()), ..Entry::new(Kind::Checkpoint, "") };
    let line = "[Image: original 3840x2160, displayed at 2000x1125. Multiply coordinates by 1.92 to map to original image.]";
    tab.t.entries = vec![
        saved("c1", "look at this"),
        Entry::new(Kind::User, format!("look at this\n\n{line}")),
        saved("c2", ""),
        Entry::new(Kind::User, line),
        saved("c3", "look"),
        Entry::new(Kind::User, "look elsewhere"),
    ];
    let pairs = tab.checkpoints_by_message();
    assert_eq!((pairs.get(&1), pairs.get(&3), pairs.get(&5)), (Some(&"c1"), Some(&"c2"), None));
}

#[test]
fn a_message_pi_never_started_on_comes_back_when_stopped() {
    use crate::pi::process::parse_line;
    let mut tab = Tab::offline("a");
    tab.t.prompt_sent("pier-1".into(), Some(("go on".into(), vec![])));
    for line in [r#"{"type":"compaction_start","reason":"threshold"}"#, r#"{"type":"compaction_end","aborted":true,"willRetry":false}"#] {
        tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    }
    assert!(tab.busy());
    tab.t.apply_event(&parse_line(br#"{"type":"response","command":"abort","success":true}"#).unwrap().unwrap());
    tab.update(Instant::now());
    assert!(!tab.busy(), "the tab can be used again");
    assert_eq!(tab.input, "go on");
}

#[test]
fn a_message_sent_while_pi_is_stopping_stays_in_the_editor() {
    let mut tab = Tab::offline("a");
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    tab.t.state = State::Running;
    tab.stop();
    tab.input = "rather this".into();
    tab.submit();
    assert_eq!(tab.input, "rather this", "Pi would read it only to drop it");
    tab.t.state = State::Stopped;
    tab.update(Instant::now());
    tab.submit();
    tab.update(Instant::now());
    assert!(tab.stopping.is_none());
}

#[test]
fn stop_skips_a_question_asked_outside_a_run() {
    let mut tab = Tab::offline("a");
    let ask = br#"{"type":"extension_ui_request","id":"q","method":"input","title":"Name?"}"#;
    tab.t.apply_event(&crate::pi::process::parse_line(ask).unwrap().unwrap());
    tab.stop();
    assert!(tab.t.approvals.is_empty() && !tab.busy(), "Pi ends no run here: nothing else would free the tab");
    assert!(tab.stopping.is_none());
}

#[test]
fn stop_takes_away_the_request_that_holds_pi() {
    let mut tab = Tab::offline("a");
    let ask = br#"{"type":"extension_ui_request","id":"q","method":"confirm","title":"Allow bash?","message":"ls"}"#;
    for line in [br#"{"type":"agent_start"}"#.as_slice(), ask] {
        tab.t.apply_event(&crate::pi::process::parse_line(line).unwrap().unwrap());
    }
    assert_eq!(tab.t.state, State::Blocked);
    tab.stop();
    assert!(tab.t.approvals.is_empty() && tab.busy(), "nothing left to answer, and the run is still ending");
    assert_eq!(tab.t.outbox, [Command::cancel_dialog("q")]);
    tab.t.apply_event(&crate::pi::process::parse_line(br#"{"type":"agent_settled","aborted":true}"#).unwrap().unwrap());
    assert_eq!(tab.t.state, State::Stopped);
}

#[test]
fn a_first_message_waits_for_its_picture() {
    let mut tab = Tab::offline("a");
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let (go, wait) = std::sync::mpsc::channel::<()>();
    tab.attach_later(move || {
        let _ = wait.recv();
        Image::from_rgba(1, 1, &[0, 0, 0, 255])
    });
    (tab.input, tab.send_when_ready) = ("look".into(), true);
    tab.update(Instant::now());
    assert!(tab.send_when_ready && tab.input == "look");
    go.send(()).unwrap();
    for _ in 0..500 {
        tab.update(Instant::now());
        if !tab.send_when_ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!tab.send_when_ready, "sent once it is ready");
}

#[test]
fn a_film_gives_its_pictures_to_the_next_message_and_pi_is_told_when_each_was_taken() {
    use crate::film::{Filming, Moment};
    let until = |tab: &mut Tab, done: fn(&Tab) -> bool| {
        for _ in 0..200 {
            tab.update(Instant::now());
            if done(tab) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("too long");
    };
    let film = || {
        Filming::by("Snake".into(), |stop| {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            [0.0, 1.25].into_iter().map(|at| Image::from_film(1, 1, &[9; 3], Moment { title: "Snake".into(), at })).collect()
        })
    };
    let mut tab = Tab::offline("a");
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    tab.input = "the snake jumps".into();
    tab.preparing.film(film());
    tab.submit();
    assert_eq!(tab.input, "the snake jumps", "not sent while the film goes on");
    tab.preparing.filming().unwrap().stop();
    assert!(tab.preparing.filming().is_none() && tab.preparing_images() == 1, "its pictures are being made");
    until(&mut tab, |t| t.preparing_images() == 0);
    assert_eq!(tab.images.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Snake · 0.00 s", "Snake · 1.25 s"]);
    assert_eq!(tab.images[0].content.mime_type, "image/jpeg");

    // One given up brings nothing; one that fails says why, and messages go again.
    tab.preparing.film(film());
    tab.preparing.drop_film();
    assert_eq!((tab.preparing_images(), tab.images.len()), (0, 2));
    tab.preparing.film(Filming::by("Snake".into(), |_| panic!("broken")));
    until(&mut tab, |t| t.preparing_images() == 0);
    assert!(tab.t.entries.iter().any(|e| e.text.contains("Cannot film “Snake”")));

    tab.checkpoints = None;
    let sent = tab.with_films(tab.words());
    assert_eq!(sent, "the snake jumps \n\n(Images 1 to 2 are from a film of the window “Snake”, where it changed: 0.00 s, 1.25 s.)");
    // Handed back (a fork, a refusal), its words are the user's and its pictures a film's again.
    let mut back = Tab::offline("a");
    back.t.restored = vec![sent.clone()];
    back.t.restored_images = tab.images.iter().map(|i| i.content.clone()).collect();
    back.update(Instant::now());
    assert_eq!((back.input.as_str(), back.images[1].name.as_str()), ("the snake jumps", "Snake · 1.25 s"));
    assert_eq!(back.with_films(back.words()), sent);

    // Pi reads a command's name up to the first space, not to the end of its line.
    tab.input = "/skill:debug".into();
    assert_eq!(tab.with_films(tab.words()).split(' ').next(), Some("/skill:debug"));
    // Pier's own command does not take that line for its focus.
    tab.input = "/compact".into();
    assert_eq!(tab.compact_asked(&tab.words()), Some(""));
}

#[cfg(windows)]
#[test]
fn a_check_that_fails_goes_to_pi_twice_at_most() {
    use check::{FIXES, failed_check};
    let root = std::env::temp_dir().join(format!("pier-ws-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let work = root.join("project");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("a.txt"), "good").unwrap();
    let mut tab = Tab::offline(work.to_str().unwrap());
    tab.checkpoints = Some(Checkpoints::new(Worker::start(Repo::new(&root.join("shadow"), &work), || {})));
    tab.t.status.insert(crate::session::transcript::SUPERVISION_KEY.into(), "Supervised".into());
    let command = |_: &Path| Some("echo looked >> ..\\runs.txt& type a.txt& findstr good a.txt >nul".to_owned());
    let runs = || std::fs::read_to_string(root.join("runs.txt")).unwrap_or_default().lines().count();
    let settle = |tab: &mut Tab| {
        for _ in 0..1200 {
            tab.update(Instant::now());
            tab.step_check(command);
            if tab.waiting.is_empty() && !tab.checking() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("never done");
    };
    // Pi reads the message, `writes` in the file, and is done. No Pi here: what is sent to it comes back in the box.
    let pi = |tab: &mut Tab, writes: Option<&str>, end: State| {
        settle(tab);
        let asked = std::mem::take(&mut tab.input);
        tab.t.state = State::Running;
        tab.step_check(command);
        assert!(!tab.checking());
        if let Some(text) = writes {
            std::fs::write(work.join("a.txt"), text).unwrap();
        }
        (tab.t.state, tab.t.run_over) = (end, true);
        settle(tab);
        asked
    };
    let write = |tab: &mut Tab, text: &str| {
        tab.input = text.into();
        tab.submit();
    };

    write(&mut tab, "what is in it?");
    pi(&mut tab, None, State::Completed);
    assert_eq!((runs(), tab.check.last.is_none()), (0, true), "no file changed: nothing to check");

    write(&mut tab, "change it");
    pi(&mut tab, Some("good too"), State::Completed);
    assert_eq!((runs(), tab.check.last.as_ref().unwrap().passed.clone()), (1, Ok(true)));
    assert!(tab.input.is_empty(), "Pi is told nothing");

    write(&mut tab, "break it");
    pi(&mut tab, Some("bad 0"), State::Completed);
    for fix in 1..=FIXES {
        let asked = pi(&mut tab, Some(&format!("bad {fix}")), State::Completed);
        let (_, said) = failed_check(&asked).expect("what it printed goes to Pi");
        assert_eq!(said, format!("bad {}", fix - 1));
    }
    assert_eq!((runs(), tab.check.last.as_ref().unwrap().passed.clone()), (2 + FIXES, Ok(false)));
    assert!(tab.input.is_empty(), "then Pier stops asking");

    write(&mut tab, "again");
    pi(&mut tab, Some("bad"), State::Stopped);
    assert_eq!(runs(), 2 + FIXES, "stopped by the user: not done");
    write(&mut tab, "thanks");
    pi(&mut tab, None, State::Completed);
    assert_eq!(runs(), 3 + FIXES, "owed since the run that was stopped");
    // Pi says why and changes nothing: no second time for the same files.
    let asked = pi(&mut tab, None, State::Completed);
    assert!(failed_check(&asked).is_some());
    assert_eq!((runs(), tab.input.as_str()), (3 + FIXES, ""));

    let line = tab.checkpoints.take().unwrap();
    line.send(Job::ListFiles);
    line.done.recv().unwrap();
    drop(tab);
    std::fs::remove_dir_all(&root).unwrap();
}
