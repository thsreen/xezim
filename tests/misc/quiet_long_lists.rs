//! A message repeated for every module or scope of a design is one line, and
//! `--verbose` prints them all: a design of many modules without a
//! `timescale`, or a long `--wave-suppress` list, filled the log.
use std::process::Command;

fn run(count: usize, verbose: bool) -> String {
    let dir = std::env::temp_dir().join(format!(
        "xezim_lists_{count}_{verbose}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut source = String::from("`timescale 1ns/1ps\nmodule top;\n");
    for i in 0..count {
        source += &format!("m{i} u{i}();\n");
    }
    source += "initial #5 $finish;\nendmodule\n`resetall\n";
    let mut suppress = Vec::new();
    for i in 0..count {
        source += &format!("module m{i}; reg a = 0, b = 0; endmodule\n");
        suppress.push(format!("top.u{i}"));
    }
    std::fs::write(dir.join("t.sv"), source).unwrap();
    let list = suppress.join(",");
    let mut args = vec![
        "--no-cache",
        "-s",
        "top",
        "--fst",
        "t.fst",
        "--wave-suppress",
        &list,
        "t.sv",
    ];
    if verbose {
        args.push("--verbose");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_xezim"))
        .current_dir(&dir)
        .args(&args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    std::fs::remove_dir_all(&dir).ok();
    String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout)
}

fn lines<'a>(log: &'a str, with: &str) -> Vec<&'a str> {
    log.lines().filter(|l| l.contains(with)).collect()
}

#[test]
fn long_lists_are_one_line_unless_verbose() {
    let log = run(30, false);
    let suppressed = lines(&log, "] Suppressed ");
    assert_eq!(suppressed.len(), 1, "{log}");
    assert!(
        suppressed[0].contains("60 signals under 30 "),
        "{}",
        suppressed[0]
    );
    let timescale = lines(&log, "no timescale directive");
    assert_eq!(timescale.len(), 1, "{log}");
    assert!(timescale[0].contains("30 modules"), "{}", timescale[0]);

    let log = run(30, true);
    assert_eq!(lines(&log, "] Suppressed ").len(), 30, "{log}");
    assert_eq!(lines(&log, "no timescale directive").len(), 30, "{log}");
}

#[test]
fn short_lists_are_still_printed() {
    let log = run(3, false);
    assert_eq!(
        lines(&log, "] Suppressed 2 signals under scope").len(),
        3,
        "{log}"
    );
    assert_eq!(lines(&log, "no timescale directive").len(), 3, "{log}");
}
