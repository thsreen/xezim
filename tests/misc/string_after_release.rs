//! Fix: a `string` that a clocked block writes the same value to every time
//! kept the forced value for good after a `release`. A clocked block whose
//! inputs did not change is not run again; a release runs the blocks that
//! write the signal, but those that write a string were not found. IEEE
//! 1800-2023 §10.6.2: the next procedural assignment replaces the value. With
//! a UPF power-down, which forces strings to "", the string stayed empty.
use std::process::Command;

const SOURCE: &str = r#"
module blk(input clk); string l; always @(posedge clk) l = "on"; endmodule
module tb; reg clk = 0; blk u(clk); always #5 clk = ~clk;
  initial begin
    #12 force u.l = ""; #10 $display("R:'%s'", u.l); release u.l; $display("R:'%s'", u.l);
    #10 $display("R:'%s'", u.l); $finish;
  end
endmodule
"#;

#[test]
fn a_clocked_block_writes_a_string_again_after_its_release() {
    let dir = std::env::temp_dir().join(format!("xezim_string_release_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.sv"), SOURCE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_xezim"))
        .current_dir(&dir)
        .args(["--no-cache", "-s", "tb", "t.sv"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let text = String::from_utf8_lossy(&out.stdout);
    let got: Vec<_> = text.lines().filter_map(|l| l.strip_prefix("R:")).collect();
    assert_eq!(got, ["''", "''", "'on'"], "{text}");
}
