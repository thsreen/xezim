//! Fix: inside a task, a `force` of a part or an element of a variable two or
//! more instances down (`force u.m.v[3:0] = 3;`) was an ordinary write, which
//! the next write replaced; its `release` did nothing. IEEE 1800-2023 §10.6.2
//! and §23.6: the name means the same in a task as in an `initial` block.
use std::process::Command;

const SOURCE: &str = r#"
module leaf(input clk, input [3:0] d);
  typedef struct packed {logic [3:0] hi, lo;} ps_t; ps_t ps;
  reg [2047:0] big; reg [31:0] sm; reg [3:0] few[0:3]; reg [31:0] m[0:131071];
  always @(posedge clk) begin big <= {512{d}}; sm <= {8{d}}; few[1] <= d; m[9] <= d; ps <= {d, d}; end
endmodule
module mid(input clk, input [3:0] d); leaf u_d(clk, d); endmodule
module tb; reg clk = 0; reg [3:0] d = 4'b1010; mid u(clk, d); always #5 clk = ~clk; int k = 1;
  task take; force u.u_d.big[3:0] = 3; force u.u_d.sm[3:0] = 3; force u.u_d.few[k] = 3;
    force u.u_d.m[9] = 3; force u.u_d.ps.lo[1:0] = 1; endtask
  task give; release u.u_d.big[3:0]; release u.u_d.sm[3:0]; release u.u_d.few[k];
    release u.u_d.m[9]; release u.u_d.ps.lo[1:0]; endtask
  task show; $display("R:%b %b %b %h %b", u.u_d.big[7:0], u.u_d.sm[7:0], u.u_d.few[1], u.u_d.m[9], u.u_d.ps); endtask
  initial begin #12 take; #20 show; give; #10 show; $finish; end
endmodule
"#;

#[test]
fn a_force_of_a_part_in_a_task_holds_until_its_release() {
    let dir = std::env::temp_dir().join(format!("xezim_force_in_task_{}", std::process::id()));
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
    assert_eq!(
        got,
        [
            "10100011 10100011 0011 00000003 10101001",
            "10101010 10101010 1010 0000000a 10101010"
        ],
        "{text}"
    );
}
