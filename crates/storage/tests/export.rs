use std::{
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn disposable_browser_object() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_export-preferences"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            br##"{"locale":"ja","ambient":"1","account":"excluded","accentColor":"#123abc"}"##,
        )
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&result.stdout).unwrap(),
        serde_json::json!({"settings":{"locale":"ja","ambient":"1","accentColor":"#123abc"},"version":1})
    );
}
