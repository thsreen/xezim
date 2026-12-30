//! IEEE 1800-2023 §6.8, Table 6-7: an element of a 4-state memory is x until
//! it is written. A large memory was filled with x at the start, so it took
//! its whole size, twice that of its contents, however little of it a program
//! used. Elements nobody writes now take no memory, and still read x.
#![cfg(target_os = "linux")]
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

/// 32M words of 64 bits: 512 MB with their x bits.
const SOURCE: &str = r#"
module tb; localparam N = 1 << 25; logic [63:0] m[0:N-1]; logic [99:0] w[0:N/16-1]; int bad = 0;
  initial begin
    $display("R:%h %h %h", m[0], m[N-1], w[77]);
    m[5] = 64'h1234; m[N-1] = 64'hbeef; m[N/2] = 64'bz; m[N/2+1][7:0] = 8'h5a; w[9] = 100'h3;
    $display("R:%h %h %h %h %h", m[5], m[N-1], m[N/2], m[N/2+1], w[9]);
    $display("R:%h %h %h %h %h %h", m[4], m[6], m[N-2], m[N/2-1], w[8], w[10]);
    for (int i = 0; i < N; i += 997) if (i != 5 && m[i] !== 64'bx) bad++;
    $display("R:bad=%0d", bad);
    $fflush; $system("sleep 0.5"); $finish;
  end
endmodule
"#;

#[test]
fn a_large_memory_reads_x_and_takes_only_what_is_written() {
    let dir = std::env::temp_dir().join(format!("xezim_unwritten_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.sv"), SOURCE).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_xezim"))
        .current_dir(&dir)
        .args(["--no-cache", "-s", "tb", "t.sv"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let status = format!("/proc/{}/status", child.id());
    let mut peak_kb = 0u64;
    while child.try_wait().unwrap().is_none() {
        let text = std::fs::read_to_string(&status).unwrap_or_default();
        let hwm = text.lines().find_map(|l| l.strip_prefix("VmHWM:"));
        if let Some(kb) = hwm.and_then(|l| l.trim().trim_end_matches(" kB").parse().ok()) {
            peak_kb = peak_kb.max(kb);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let x = "x".repeat(16);
    let wx = "x".repeat(25);
    let lines: Vec<_> = out.lines().filter_map(|l| l.strip_prefix("R:")).collect();
    assert_eq!(
        lines,
        [
            format!("{x} {x} {wx}"),
            format!(
                "0000000000001234 000000000000beef {} {}5a {:0>25}",
                "z".repeat(16),
                "x".repeat(14),
                3
            ),
            format!("{x} {x} {x} {x} {wx} {wx}"),
            "bad=0".to_string(),
        ],
        "{out}"
    );
    assert!(peak_kb > 0);
    assert!(peak_kb < 200 * 1024, "the run took {} MB", peak_kb / 1024);
}
