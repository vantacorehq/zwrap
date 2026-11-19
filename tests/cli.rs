use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &[u8]) -> (i32, Vec<u8>, Vec<u8>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_zwrap"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap(), out.stdout, out.stderr)
}

#[test]
fn cli_three_wrappers() {
    let src = b"abc abc abc abc";
    for cmd in ["raw", "zlib", "gzip"] {
        let (code, compressed, err) = run(&[cmd], src);
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        assert!(!compressed.is_empty() || src.is_empty());
        let (code, plain, err) = run(&[cmd, "-d"], &compressed);
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        assert_eq!(plain, src);
    }
}

#[test]
fn cli_usage() {
    let (code, _, err) = run(&[], b"");
    assert_eq!(code, 2);
    assert!(String::from_utf8_lossy(&err).contains("usage"));
}
