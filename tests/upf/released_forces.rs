//! Fix: a signal that a testbench forced and then released while its domain
//! was off kept the forced value, or took that of its drivers, instead of x.
//! IEEE 1801-2024 §4.4 corrupts the signal for as long as the domain is off;
//! IEEE 1800-2023 §10.6.2 ends only the testbench's own `force`.
use crate::support::{Case, ONE_DOMAIN};

const SOURCE: &str = r#"
module blk(input clk, input [3:0] d, output [3:0] q);
  typedef struct packed {logic [3:0] hi; logic [3:0] lo;} ps_t; typedef struct {logic [3:0] a; logic [7:0] b;} us_t;
  ps_t ps; us_t us; reg [3:0] r; wire [3:0] n = 4'd5; reg [2047:0] big; reg [3:0] few[0:3];
  reg [31:0] m[0:131071]; real re = 1.5; reg [3:0] e, c; assign q = r; always_comb c = d;
  always @(posedge clk) begin
    r <= d; ps <= {d, d}; us.a <= d; us.b <= d; big <= {512{d}}; few[1] <= d; m[9] <= d; e <= d; re = d;
  end
endmodule
module dut(input clk, input [3:0] d, output [3:0] q); blk u_d(clk, d, q); endmodule
module tb; import UPF::*; reg clk = 0, s; reg [3:0] d = 4'b1010; wire [3:0] q; int k;
  dut u(clk, d, q); always #5 clk = ~clk;
  task show(string t);
    $display("R:%s r=%b q=%b n=%b ps=%b us=%b,%b big=%b,%b few=%b m=%h re=%0.1f c=%b", t, u.u_d.r, q,
      u.u_d.n, u.u_d.ps, u.u_d.us.a, u.u_d.us.b, u.u_d.big[2047], u.u_d.big[3:0], u.u_d.few[1],
      u.u_d.m[9], u.u_d.re, u.u_d.c);
  endtask
  task take;
    k = 1; force u.u_d.r = 3; force u.u_d.n = 3; force u.u_d.ps.lo = 3; force u.u_d.us = '{3, 3};
    force u.u_d.big[3:0] = 3; force u.u_d.few[k] = 3; force u.u_d.m[9] = 3; force u.u_d.re = 9.5;
    force {u.u_d.c, u.u_d.e[1:0]} = 6'b001111;
  endtask
  task give;
    release u.u_d.r; release u.u_d.n; release u.u_d.ps.lo; release u.u_d.us; release u.u_d.big[3:0];
    release u.u_d.few[k]; release u.u_d.m[9]; release u.u_d.re; release {u.u_d.c, u.u_d.e[1:0]};
  endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); #12 show("on");
    take; #1 give; #1 show("on_released"); #10;
    s = supply_off("/tb/u/VDD"); #1 show("off"); take; #1 show("forced"); give; show("released");
    #20 show("clock");
    force u.u_d.r = 7; #1 release u.u_d.r[1:0]; #1 $display("R:part %b", u.u_d.r);
    release u.u_d.r; #1 $display("R:whole %b", u.u_d.r);
    assign u.u_d.e = 5; force u.u_d.e = 6; #1 release u.u_d.e; #1 $display("R:assigned %b", u.u_d.e);
    deassign u.u_d.e;
    s = supply_on("/tb/u/VDD", 1.0); #1 show("up"); #10 show("written"); $finish;
  end
endmodule
"#;

/// Variables, a net, members, a memory element, parts of 2048 bits, a real
/// and a concatenation. While forced they have the forced value. Released
/// while off they are x at once and stay so over clock edges. A part that is
/// released is x and the rest stays forced. After power-up the domain works as
/// before, and with the domain on a release still works as IEEE 1800 says.
#[test]
fn a_signal_released_while_its_domain_is_off_is_x_again() {
    let run = Case::new("release_off", SOURCE).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    let x = "r=xxxx q=xxxx n=xxxx ps=xxxxxxxx us=xxxx,xxxxxxxx big=x,xxxx few=xxxx m=xxxxxxxx re=0.0 c=xxxx";
    let on =
        "r=1010 q=1010 n=0101 ps=10101010 us=1010,00001010 big=1,1010 few=1010 m=0000000a re=10.0";
    assert_eq!(
        run.results(),
        [
            format!("on {on} c=1010"),
            "on_released r=0011 q=0011 n=0101 ps=10100011 us=0011,00000011 big=1,0011 few=0011 m=00000003 re=9.5 c=0011".into(),
            format!("off {x}"),
            "forced r=0011 q=xxxx n=0011 ps=xxxx0011 us=0011,00000011 big=x,0011 few=0011 m=00000003 re=9.5 c=0011".into(),
            format!("released {x}"),
            format!("clock {x}"),
            "part 01xx".into(),
            "whole xxxx".into(),
            "assigned xxxx".into(),
            "up r=xxxx q=xxxx n=0101 ps=xxxxxxxx us=xxxx,xxxxxxxx big=x,xxxx few=xxxx m=xxxxxxxx re=0.0 c=1010".into(),
            format!("written {on} c=1010"),
        ]
    );
}

/// The release of the UVM backdoor (`uvm_hdl_release`) does the same.
#[test]
fn a_backdoor_release_while_off_gives_x() {
    let source = r#"
module blk(input clk, input [3:0] d); reg [3:0] r; always @(posedge clk) r <= d; endmodule
module dut(input clk, input [3:0] d); blk u_d(clk, d); endmodule
module tb; import UPF::*; reg clk = 0, s; int ok; dut u(clk, 4'd9); always #5 clk = ~clk;
  import "DPI-C" context function int uvm_hdl_force(string path, logic [1023:0] value);
  import "DPI-C" context function int uvm_hdl_release(string path);
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); #12;
    s = supply_off("/tb/u/VDD"); #1 $display("R:off %b", u.u_d.r);
    ok = uvm_hdl_force("tb.u.u_d.r", 3); #1 $display("R:forced %b %0d", u.u_d.r, ok);
    ok = uvm_hdl_release("tb.u.u_d.r"); #20 $display("R:released %b %0d", u.u_d.r, ok);
    s = supply_on("/tb/u/VDD", 1.0); #10 $display("R:up %b", u.u_d.r); $finish;
  end
endmodule
"#;
    let run = Case::new("release_backdoor", source).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(
        run.results(),
        ["off xxxx", "forced 0011 1", "released xxxx 1", "up 1001"]
    );
}

/// An isolated output goes back to its clamp, not to x, while it is isolated
/// (IEEE 1801-2024 §6.44).
#[test]
fn an_isolated_output_released_while_off_is_clamped_again() {
    let source = r#"
module blk(input clk, input [3:0] d, output reg [3:0] o); always @(posedge clk) o <= d; endmodule
module dut(input clk, input [3:0] d, input iso, output [3:0] out); blk u_d(.clk(clk), .d(d), .o(out)); endmodule
module tb; import UPF::*; reg clk = 0, s, iso = 0; wire [3:0] out; dut u(clk, 4'd9, iso, out); always #5 clk = ~clk;
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); s = supply_on("/tb/u/VAO", 1.0);
    #12 iso = 1; s = supply_off("/tb/u/VDD"); #1 $display("R:off %b", out);
    force u.out = 3; #1 $display("R:forced %b", out); release u.out; #20 $display("R:released %b", out);
    s = supply_on("/tb/u/VDD", 1.0); #10 iso = 0; #1 $display("R:up %b", out); $finish;
  end
endmodule
"#;
    let intent = format!(
        "{ONE_DOMAIN}create_supply_net VAO
create_supply_port VAO
connect_supply_net VAO -ports VAO
set_isolation ISO -domain PD -isolation_power_net VAO -isolation_ground_net VSS -clamp_value 1 -applies_to outputs -isolation_signal iso -isolation_sense high -location parent
"
    );
    let run = Case::new("release_isolated", source).upf(&intent).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(
        run.results(),
        ["off 1111", "forced 0011", "released 1111", "up 1001"]
    );
}
