use cook::pkg::validate_pkg_name;
use cook::run_captured;
use std::process::Command;

fn cook_bin() -> &'static str {
    env!("CARGO_BIN_EXE_cook")
}

#[test]
fn nested_spin_loops_2d_3d_dip_skip_and_closures() {
    let (_v, out) = run_captured(
        r#"
lowkey pairs = []
spin i in 0..3 {
    spin j in 0..3 {
        pairs.push("${i}${j}")
    }
}
yap(pairs.join(","))

lowkey total = 0
spin a in 0..3 {
    spin b in 0..3 {
        fr b == 1 { skip }
        spin c in 0..2 {
            fr a == 2 && c == 1 { dip }
            total += 1
        }
    }
}
yap(total)

lowkey fns = []
spin i in 0..2 {
    spin j in 0..2 {
        fns.push(cook() => i * 10 + j)
    }
}
yap(fns.map(f => f()).join(","))
"#,
    )
    .expect("nested spin loops should run");
    assert_eq!(out, "00,01,02,10,11,12,20,21,22\n10\n0,1,10,11\n");
}

#[test]
fn clock_range_pattern_falls_through_on_non_numeric_subjects() {
    let (_v, out) = run_captured(
        r#"
cook classify(v) {
    yeet clock v {
        era 3..=7 => "range",
        era 10..20 => "big",
        whatever => "other",
    }
}
yap(classify("hi"), classify(ghost), classify(nocap), classify([1]), classify({ a: 1 }), classify(5), classify(5.5))
"#,
    )
    .expect("clock range should not crash on non-numeric types");
    assert_eq!(out, "other other other other other range range\n");
}

#[test]
fn blueprint_init_arity_excludes_implicit_me() {
    let err = run_captured(
        r#"
blueprint Dog(name, breed) {
    cook init(name, breed) {
        me.name = name
        me.breed = breed
    }
}
Dog("OnlyName")
"#,
    )
    .expect_err("should fail with arity error");
    assert_eq!(err.code, "E304");
    assert!(
        err.message.contains("at least 2 arg(s), got 1"),
        "unexpected message: {}",
        err.message
    );
}

#[test]
fn i64_min_literal_works() {
    let (_v, out) = run_captured("yap(-9223372036854775808)\n").expect("i64::MIN should parse");
    assert_eq!(out, "-9223372036854775808\n");
}

#[test]
fn spawn_with_user_global_falls_back_cleanly() {
    let (_v, out) = run_captured(
        r#"
deadass offset = 100
cook add_offset(x) { yeet x + offset }
deadass t = spawn(add_offset, 23)
yap(holup t)
"#,
    )
    .expect("spawn referencing top-level global should work");
    assert_eq!(out, "123\n");
}

#[test]
fn pkg_name_validation_blocks_path_traversal() {
    assert!(validate_pkg_name("my_pkg-1").is_ok());
    for bad in ["", ".", "..", "../escape", "a/b", r"a\b", "pkg\0name", "pkg name"] {
        assert!(validate_pkg_name(bad).is_err(), "expected error for {bad:?}");
    }
}

#[test]
fn native_cli_deep_nesting_returns_e128_no_sigabrt() {
    let parens = format!("yap({}1{})", "(".repeat(2000), ")".repeat(2000));
    let out = Command::new(cook_bin())
        .args(["-e", &parens])
        .output()
        .expect("run cook");
    assert_eq!(out.status.code(), Some(1), "should exit 1 cleanly, not SIGABRT");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E128"), "stderr: {stderr}");

    let brackets = format!("lowkey x = {}1{}", "[".repeat(1000), "]".repeat(1000));
    let out2 = Command::new(cook_bin())
        .args(["-e", &brackets])
        .output()
        .expect("run cook");
    assert_eq!(out2.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out2.stderr).contains("E128"));
}

#[test]
fn cli_init_passes_fmt_check_and_doc_cli_works() {
    let tmp = std::env::temp_dir().join(format!("cook_v101_init_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let init = Command::new(cook_bin())
        .args(["init", tmp.to_str().unwrap()])
        .output()
        .expect("cook init");
    assert!(init.status.success(), "init failed: {}", String::from_utf8_lossy(&init.stderr));

    let fmt_check = Command::new(cook_bin())
        .args(["fmt", "--check", tmp.to_str().unwrap()])
        .output()
        .expect("cook fmt --check");
    assert!(
        fmt_check.status.success(),
        "fresh init should pass fmt --check: {}",
        String::from_utf8_lossy(&fmt_check.stdout)
    );

    let test_out = Command::new(cook_bin())
        .args(["test", tmp.to_str().unwrap()])
        .output()
        .expect("cook test");
    assert!(test_out.status.success());

    let doc = Command::new(cook_bin())
        .args(["doc", "cli"])
        .output()
        .expect("cook doc cli");
    assert!(doc.status.success());
    let doc_stdout = String::from_utf8_lossy(&doc.stdout);
    assert!(doc_stdout.contains("cook build") && doc_stdout.contains("cook fmt"), "doc cli: {doc_stdout}");

    let _ = std::fs::remove_dir_all(&tmp);
}
