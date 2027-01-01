//! Fix: the variables of an interface or a program in a powered-off domain
//! kept their values, with only a warning to say so. IEEE 1801-2024 §4.4
//! corrupts everything an off domain holds; an interface instance belongs to
//! the instance it is declared in, as a module instance does.
use crate::support::{Case, ONE_DOMAIN};

const SOURCE: &str = r#"
typedef struct {logic [7:0] a; logic [3:0] b[2];} us_t;
interface leaf_if #(parameter W = 4)(input logic clk, input logic [3:0] d);
  logic [W-1:0] v = 1; logic [3:0] mem [0:3]; bit [3:0] two = 5; us_t us; wire [3:0] w = v;
  logic [2047:0] big = 7; modport mp(input v, output mem);
  always @(posedge clk) begin v <= d; mem[1] <= d; us.a <= d; us.b[1] <= d; big <= {512{d}}; end
endinterface
interface outer_if(input logic clk, input logic [3:0] d); leaf_if #(6) n(clk, d); endinterface
program prg(input logic clk); logic [3:0] p = 3; initial forever @(posedge clk) p = 9; endprogram
module blk(input clk, input [3:0] d, output [3:0] q);
  leaf_if one(clk, d); leaf_if arr[1:0](clk, d); outer_if o(clk, d); prg pg(clk);
  if (1) begin : g leaf_if gi(clk, d); end
  assign q = one.v;
endmodule
module dut(input clk, input [3:0] d, output [3:0] q);
  blk u_d(clk, d, q); leaf_if live(clk, d);
endmodule
module tb; import UPF::*; reg clk = 0, s; reg [3:0] d = 4'b1010; wire [3:0] q;
  dut u(clk, d, q); always #5 clk = ~clk;
  task show(string t);
    $display("R:%s q=%b v=%b mem=%b two=%b us=%b,%b w=%b big=%b", t, q, u.u_d.one.v,
      u.u_d.one.mem[1], u.u_d.one.two, u.u_d.one.us.a, u.u_d.one.us.b[1], u.u_d.one.w, ^u.u_d.one.big);
    $display("R:%s arr=%b,%b nested=%b program=%b generate=%b live=%b", t, u.u_d.arr[0].v,
      u.u_d.arr[1].v, u.u_d.o.n.v, u.u_d.pg.p, u.u_d.g.gi.v, u.live.v);
  endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); #12 show("on");
    s = supply_off("/tb/u/VDD"); #1 show("off"); #20 show("clock");
    s = supply_on("/tb/u/VDD", 1.0); #20 show("up"); $finish;
  end
endmodule
"#;

/// Scalars, memories, structures, 2048 bits and 2-state variables (which read
/// 0, as they hold no x), in an interface that is single, in an array, nested,
/// parameterized or in a generate block, and in a program. An interface of a
/// domain that stays on keeps its values.
#[test]
fn interfaces_and_programs_of_an_off_domain_are_corrupted() {
    let run = Case::new("interface_off", SOURCE).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    let live = |t: &str, two: &str| {
        [
            format!("{t} q=1010 v=1010 mem=1010 two={two} us=00001010,1010 w=1010 big=0"),
            format!("{t} arr=1010,1010 nested=001010 program=1001 generate=1010 live=1010"),
        ]
    };
    let off = |t: &str| {
        [
            format!("{t} q=xxxx v=xxxx mem=xxxx two=0000 us=xxxxxxxx,xxxx w=xxxx big=x"),
            format!("{t} arr=xxxx,xxxx nested=xxxxxx program=xxxx generate=xxxx live=1010"),
        ]
    };
    let want = [
        live("on", "0101"),
        off("off"),
        off("clock"),
        live("up", "0000"),
    ]
    .concat();
    assert_eq!(run.results(), want);
}
