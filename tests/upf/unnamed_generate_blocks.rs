//! IEEE 1800-2023 §27.6: an unnamed generate block is `genblk<n>`, `n` being
//! the position of its construct in the scope. The names were given after the
//! power intent had been applied, so the intent named the signals inside such
//! blocks by a path that did not exist ("Undeclared identifier").
use crate::support::{Case, ONE_DOMAIN};

const SOURCE: &str = r#"
module leaf(input clk, input d, output reg q); always @(posedge clk) q <= d; endmodule
module sub #(parameter N = 1) (input clk, input d, output y, output [3:0] z);
  localparam M = N + 1;
  generate
    if (N == 1) begin
      wire a = ~d;
      wire [3:0] mask;
      assign mask = {4{d}} | 4'b0001;
      leaf u_leaf(.clk(clk), .d(a), .q(y));
      if (M == 2) begin wire deep = a; end
      assign z = mask;
    end else begin assign y = d; assign z = 0; end
  endgenerate
  for (genvar i = 0; i < 2; i++) begin reg [1:0] r = i; end
  if (N != 1) begin wire b1 = d; end else begin wire b2 = d; end
endmodule
module dut(input clk, input d, output y, output [3:0] z);
  sub u_d(.clk(clk), .d(d), .y(y), .z(z));
endmodule
module tb; import UPF::*; reg clk = 0, d = 0; wire y; wire [3:0] z; reg s; always #5 clk = ~clk;
  dut u(.clk(clk), .d(d), .y(y), .z(z));
  task show(input string t);
    $display("R:%s a=%b y=%b z=%b deep=%b r=%b b2=%b", t, u.u_d.genblk1.a, y, z,
      u.u_d.genblk1.genblk1.deep, u.u_d.genblk2[1].r, u.u_d.genblk3.b2);
  endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    #22 show("on"); s = supply_off("/tb/u/VDD"); #1 show("off");
    s = supply_on("/tb/u/VDD", 1.0); #20 show("up"); $finish;
  end
endmodule
"#;

#[test]
fn signals_of_unnamed_generate_blocks_are_corrupted() {
    let run = Case::new("genblk", SOURCE).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(
        run.results(),
        [
            "on a=1 y=1 z=0001 deep=1 r=01 b2=0",
            "off a=x y=x z=xxxx deep=x r=xx b2=x",
            "up a=1 y=1 z=0001 deep=1 r=xx b2=0",
        ]
    );
}
