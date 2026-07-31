use std::fs;
use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_rushlang")
}

fn eco_files(dir: &str) -> Vec<String> {
    let mut out = vec![];
    let read = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return out,
    };
    for entry in read {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("eco") {
            out.push(path.to_string_lossy().to_string());
        }
    }
    out.sort();
    out
}

#[test]
fn good_programs_compile_and_run() {
    let files = eco_files("tests/good");
    assert!(!files.is_empty(), "expected at least one tests/good/*.eco file");
    for f in files {
        let output = Command::new(bin()).arg(&f).output().expect("failed to run rushlang");
        assert!(
            output.status.success(),
            "expected {f} to succeed, but it failed.\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
}

#[test]
fn bad_programs_fail_with_expected_error() {
    let files = eco_files("tests/bad");
    assert!(!files.is_empty(), "expected at least one tests/bad/*.eco file");
    for f in files {
        let expected_path = Path::new(&f).with_extension("expected");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|_| panic!("missing expected file: {}", expected_path.display()));

        let output = Command::new(bin()).arg(&f).output().expect("failed to run rushlang");
        assert!(!output.status.success(), "expected {f} to fail, but it succeeded");

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stderr, expected,
            "stderr mismatch for {f}\n--- expected ---\n{expected}\n--- actual ---\n{stderr}"
        );
    }
}

#[test]
fn golden_programs_match_snapshot() {
    let files = eco_files("tests/golden");
    assert!(!files.is_empty(), "expected at least one tests/golden/*.eco file");
    for f in files {
        let expected_path = Path::new(&f).with_extension("stdout");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|_| panic!("missing golden file: {}", expected_path.display()));

        let output = Command::new(bin()).arg(&f).output().expect("failed to run rushlang");
        assert!(
            output.status.success(),
            "expected golden {f} to succeed.\nstderr: {}",
            String::from_utf8_lossy(&output.stderr),
        );

        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            stdout, expected,
            "stdout mismatch for {f}\n--- expected ---\n{expected}\n--- actual ---\n{stdout}"
        );
    }
}
