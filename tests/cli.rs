//! Runs the real binary. Nothing here plays audio or opens a terminal UI.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_generative-media-studio"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("binary runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn workdir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-out/cli")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("work directory");
    dir
}

fn path(dir: &std::path::Path, name: &str) -> String {
    dir.join(name).to_string_lossy().into_owned()
}

#[test]
fn without_arguments_or_a_terminal_it_prints_help() {
    let out = run_cli(&[]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(
        text.contains("audio") && text.contains("cinema") && text.contains("studio"),
        "{text}"
    );
}

#[test]
fn list_json_is_valid_and_filterable() {
    let out = run_cli(&["list", "feelings", "--json"]);
    assert!(out.status.success());
    let all: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("json");
    let all = all.as_array().expect("array");
    assert!(all.len() >= 100);
    assert!(
        all.iter()
            .all(|v| v["name"].is_string() && v["scale"].is_string())
    );

    let out = run_cli(&["list", "feelings", "--json", "--filter", "heroic"]);
    let some: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("json");
    let some = some.as_array().expect("array");
    assert!(!some.is_empty() && some.len() < all.len());
}

#[test]
fn unknown_names_get_suggestions_and_a_failing_exit_code() {
    let out = run_cli(&["audio", "--feeling", "heroik", "--no-export"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("did you mean heroic"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn audio_is_deterministic_and_writes_a_valid_wav() {
    let dir = workdir("audio");
    let args = |file: &str| {
        vec![
            "audio".to_string(),
            "-m".into(),
            "heroic".into(),
            "-t".into(),
            "cinematic".into(),
            "-r".into(),
            "global".into(),
            "-d".into(),
            "6".into(),
            "-q".into(),
            "arcade".into(),
            "-s".into(),
            "42".into(),
            "-o".into(),
            path(&dir, file),
        ]
    };
    for file in ["a.wav", "b.wav"] {
        let argv = args(file);
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let out = run_cli(&refs);
        assert!(out.status.success(), "{}", stderr(&out));
    }
    let (a, b) = (
        fs::read(dir.join("a.wav")).expect("a"),
        fs::read(dir.join("b.wav")).expect("b"),
    );
    assert_eq!(a, b, "same seed must give the same file");
    assert_eq!(&a[0..4], b"RIFF");
    assert_eq!(&a[8..12], b"WAVE");
    let declared = u32::from_le_bytes([a[4], a[5], a[6], a[7]]) as usize;
    assert_eq!(declared + 8, a.len());
    assert!(a.len() > 100_000);

    let other = {
        let mut argv = args("c.wav");
        let at = argv.iter().position(|a| a == "42").expect("seed");
        argv[at] = "43".into();
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        assert!(run_cli(&refs).status.success());
        fs::read(dir.join("c.wav")).expect("c")
    };
    assert_ne!(a, other, "different seed must differ");
}

#[test]
fn audio_no_export_writes_nothing() {
    let dir = workdir("noexport");
    let target = path(&dir, "x.wav");
    let out = run_cli(&[
        "audio",
        "-d",
        "4",
        "-q",
        "arcade",
        "-s",
        "1",
        "--no-export",
        "-o",
        &target,
    ]);
    assert!(out.status.success());
    assert!(!dir.join("x.wav").exists());
    assert!(stdout(&out).contains("nothing written"));
}

#[test]
fn cinema_exports_script_json_and_a_storyboard() {
    let dir = workdir("cinema");
    for (format, file) in [("md", "s.md"), ("json", "s.json"), ("png", "s.png")] {
        let target = path(&dir, file);
        let out = run_cli(&[
            "cinema", "-m", "scene", "-q", "draft", "-s", "9", "-f", format, "-o", &target,
        ]);
        assert!(out.status.success(), "{format}: {}", stderr(&out));
        assert!(
            fs::metadata(&target).expect(file).len() > 500,
            "{file} is empty"
        );
    }
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("s.json")).expect("json"))
            .expect("valid json");
    assert!(json.is_object() || json.is_array());
    let png = fs::read(dir.join("s.png")).expect("png");
    assert_eq!(&png[1..4], b"PNG");
}

#[test]
fn cinema_continuity_carries_between_runs() {
    let dir = workdir("continuity");
    let state = path(&dir, "world.json");
    let first = path(&dir, "one.md");
    let second = path(&dir, "two.md");
    let out = run_cli(&[
        "cinema",
        "-m",
        "show",
        "-s",
        "4",
        "-f",
        "md",
        "-o",
        &first,
        "--save-continuity",
        &state,
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = run_cli(&[
        "cinema",
        "-m",
        "show",
        "-s",
        "5",
        "-f",
        "md",
        "-o",
        &second,
        "--load-continuity",
        &state,
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.join("two.md").exists());

    let bad = path(&dir, "bad.json");
    fs::write(&bad, "{not json").expect("write");
    let out = run_cli(&[
        "cinema",
        "-f",
        "md",
        "-o",
        &second,
        "--load-continuity",
        &bad,
    ]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("continuity"));
}

#[test]
fn forks_can_be_chosen_on_the_command_line() {
    let dir = workdir("forks");
    let a = path(&dir, "a.json");
    let b = path(&dir, "b.json");
    assert!(
        run_cli(&[
            "cinema", "-m", "cutscene", "-s", "21", "-q", "draft", "-f", "json", "-o", &a
        ])
        .status
        .success()
    );
    let out = run_cli(&[
        "cinema", "-m", "cutscene", "-s", "21", "-q", "draft", "-f", "json", "-o", &b, "--choice",
        "EP1_B3=3",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("fork EP1_B3: deceptive"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn studio_replays_a_manifest_exactly() {
    let dir = workdir("studio");
    let base = path(&dir, "film");
    let out = run_cli(&[
        "studio",
        "-m",
        "scene",
        "-g",
        "thriller",
        "-t",
        "relentless",
        "-s",
        "5",
        "-q",
        "draft",
        "--audio-quality",
        "arcade",
        "--emit",
        "audio,script,manifest",
        "-o",
        &base,
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    for ext in ["wav", "md", "studio.json"] {
        assert!(
            dir.join(format!("film.{ext}")).exists(),
            "film.{ext} missing"
        );
    }
    let replay = path(&dir, "again");
    let out = run_cli(&[
        "studio",
        "--replay",
        &path(&dir, "film.studio.json"),
        "--emit",
        "audio",
        "-o",
        &replay,
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        fs::read(dir.join("film.wav")).expect("a"),
        fs::read(dir.join("again.wav")).expect("b")
    );
}

#[test]
fn shell_completions_are_generated() {
    for shell in ["bash", "zsh", "fish"] {
        let out = run_cli(&["completions", shell]);
        assert!(out.status.success(), "{shell}");
        assert!(stdout(&out).contains("generative-media-studio"), "{shell}");
    }
}
