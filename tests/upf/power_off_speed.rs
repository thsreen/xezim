//! Speed of a run while a domain is off. IEEE 1801-2024 §4.4 corruption holds
//! every signal of the domain with a `force`, and each of these used to cost
//! time in the number of forces, or its square, at every clock edge or every
//! power-down.
//!
//! Each case checks two things. A time limit stops the run and fails the test
//! when it is far slower than it should be; the limits are many times what
//! the run takes, so a loaded machine does not reach them, while the old code
//! did. Counters from the `[PROF]` report check the reason, whatever the
//! machine.
use crate::support::{Case, ONE_DOMAIN, Run};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(90);

fn registers(lanes: usize, cycles: usize, off: bool, limit: Duration) -> Run {
    let source = format!(
        r#"
module lane(input clk, input [7:0] d); reg [7:0] a = 0, b = 0;
  always @(posedge clk) begin a <= d + 8'd1; b <= a ^ d; end
endmodule
module dom(input clk, input [7:0] d);
  for (genvar i = 0; i < {lanes}; i++) begin : g lane u(.clk(clk), .d(d)); end
endmodule
module dut(input clk, input [7:0] d); dom u_d(.clk(clk), .d(d));
  reg [31:0] live = 0; always @(posedge clk) live <= live + 1;
endmodule
module tb; import UPF::*; reg clk = 0; reg [7:0] d = 1; reg s; dut u(.clk(clk), .d(d));
  always #5 clk = ~clk; always @(negedge clk) d <= d + 1;
  initial begin s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    #12 if ({off}) s = supply_off("/tb/u/VDD");
    repeat ({cycles}) @(posedge clk);
    #1 $display("R:live=%0d a=%b b=%b", u.live, u.u_d.g[0].u.a, u.u_d.g[{last}].u.b);
    s = supply_on("/tb/u/VDD", 1.0);
    #1 $display("R:up a=%b", u.u_d.g[0].u.a);
    @(posedge clk); #1 $display("R:edge known=%b", ^u.u_d.g[0].u.a !== 1'bx);
    $finish;
  end
endmodule
"#,
        off = off as u8,
        last = lanes - 1
    );
    Case::new(&format!("speed_regs_{lanes}_{off}"), &source)
        .upf(ONE_DOMAIN)
        .args(&["--verbose"])
        .run_within(limit)
}

/// A clock running into a powered-off domain: the domain's registers cannot
/// change, so running them is a waste, and each run used to be checked
/// against every force of the design.
#[test]
fn a_powered_off_domain_does_not_slow_the_clock() {
    let start = Instant::now();
    let on = registers(1000, 1000, false, LIMIT);
    let took = start.elapsed();
    assert!(on.ok, "{}{}", on.out, on.err);
    assert_eq!(on.count("powered_off_skips"), 0);
    // Powered off there is less to do than powered on.
    let off = registers(1000, 1000, true, (took * 4).max(Duration::from_secs(20)));
    assert!(off.ok, "{}{}", off.out, off.err);
    assert_eq!(
        off.results(),
        [
            "live=1001 a=xxxxxxxx b=xxxxxxxx",
            "up a=xxxxxxxx",
            "edge known=1"
        ]
    );
    let skips = off.count("powered_off_skips");
    // Lanes that share a clock may be compiled into one block.
    assert!(
        skips >= 50 * 1000,
        "only {skips} register runs were left out"
    );
}

/// Powering a memory down forced each word on its own.
#[test]
fn a_large_memory_powers_down_at_once() {
    let source = r#"
module ram(input clk); reg [31:0] m[0:(1<<20)-1]; int two[0:(1<<20)-1];
  always @(posedge clk) begin m[3] <= 5; two[3] <= 5; end
endmodule
module dut(input clk); ram u_d(.clk(clk)); endmodule
module tb; import UPF::*; reg clk = 0; reg s; dut u(.clk(clk)); always #5 clk = ~clk;
  initial begin s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); #12;
    $display("R:%h %0d", u.u_d.m[3], u.u_d.two[3]);
    repeat (50) begin
      s = supply_off("/tb/u/VDD"); #1; s = supply_on("/tb/u/VDD", 1.0); #1;
    end
    s = supply_off("/tb/u/VDD"); #20;
    $display("R:%h %h %0d", u.u_d.m[3], u.u_d.m[(1<<20)-1], u.u_d.two[3]);
    $finish;
  end
endmodule
"#;
    let run = Case::new("speed_ram", source)
        .upf(ONE_DOMAIN)
        .run_within(LIMIT);
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(run.results(), ["00000005 5", "xxxxxxxx xxxxxxxx 0"]);
}

/// IEEE 1800-2023 §10.6.2: a `force` with an expression follows its operands.
/// Finding the forces due took time in the square of their number.
#[test]
fn many_forces_follow_their_operands_in_linear_work() {
    let run = |n: usize| {
        let mut source = String::from("module tb; reg clk = 0;\n");
        for i in 0..n {
            source +=
                &format!("reg [7:0] s{i} = 0, t{i} = 0; always @(posedge clk) s{i} <= s{i} + 1;\n");
        }
        source += "always #5 clk = ~clk; initial begin #1;\n";
        for i in 0..n {
            source += &format!("force t{i} = s{i} + 1;\n");
        }
        let last = n - 1;
        source += &format!(
            "repeat (100) @(posedge clk); #1 $display(\"R:%0d %0d\", t0, t{last}); $finish; end\nendmodule\n"
        );
        let run = Case::new(&format!("speed_forces_{n}"), &source)
            .args(&["--verbose"])
            .run_within(LIMIT);
        assert!(run.ok, "{}{}", run.out, run.err);
        assert_eq!(run.results(), ["101 101"]);
        run.count("active_force_scans")
    };
    let (small, large) = (run(250), run(1000));
    assert!(
        large <= small * 6,
        "4 times the forces took {small} -> {large} looks"
    );
}

/// A `force` elsewhere used to be compared with the targets of every
/// two-state block that ran.
#[test]
fn unrelated_forces_do_not_slow_other_blocks() {
    let source = r#"
module tb; reg clk = 0; always #5 clk = ~clk;
  reg [7:0] held[0:3999];
  for (genvar i = 0; i < 4000; i++) begin : h reg [7:0] q = 0; initial force q = 8'h5a; end
  for (genvar i = 0; i < 400; i++) begin : g
    reg [31:0] n = i; always @(posedge clk) n <= (n << 1) ^ (n >> 3) ^ 32'd7;
  end
  initial begin repeat (2000) @(posedge clk); #1 $display("R:%h %b", h[3999].q, ^g[7].n); $finish; end
endmodule
"#;
    let run = Case::new("speed_unrelated", source).run_within(LIMIT);
    assert!(run.ok, "{}{}", run.out, run.err);
    assert!(run.results()[0].starts_with("5a "), "{}", run.out);
}
