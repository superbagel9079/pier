//! The commands Pi's extension runs, with the real program.

use std::process::Command;

/// Reading a PDF ended in a failure after its text was written: a graphics driver failed as the program closed.
#[test]
#[cfg(windows)]
fn a_pdf_made_and_read_by_the_program_ends_well() {
    let dir = std::env::temp_dir().join(format!("pier-command-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.md"), "# Tea\n\nGreen tea is good for you, and this page says so.\n").unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_pier")).arg("document").args(args).current_dir(&dir).output().unwrap();
    let made = run(&["make", "a.md", "a.pdf"]);
    assert!(made.status.success() && String::from_utf8_lossy(&made.stdout).starts_with("Made a.pdf"), "{made:?}");
    let read = run(&["read", "a.pdf"]);
    assert!(read.status.success() && String::from_utf8_lossy(&read.stdout).contains("Green tea is good"), "{read:?}");
    std::fs::write(dir.join("bad.pdf"), "%PDF-1.4 no").unwrap();
    let bad = run(&["read", "bad.pdf"]);
    assert_eq!(bad.status.code(), Some(1), "{bad:?}");
    assert!(String::from_utf8_lossy(&bad.stderr).contains("damaged"));
    std::fs::remove_dir_all(&dir).unwrap();
}
