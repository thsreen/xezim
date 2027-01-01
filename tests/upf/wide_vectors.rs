//! x in wide vectors, through a power cycle. The widths are those of real
//! designs: 2048 bits is the HBM4 interface (JESD270-4), 16384 the longest
//! RISC-V vector register built, and 65536 both the longest that extension
//! allows and the least every tool has to support for a packed array
//! (IEEE 1800-2023 §7.4.1). 131072 is a group of eight 16384-bit registers.
use crate::support::{Case, ONE_DOMAIN};

const INTENT: &str = "\
set_isolation ISO -domain PD -applies_to outputs -clamp_value 0 -isolation_signal iso \
-isolation_sense high -location parent
set_retention RET -domain PD -elements {u_d/kept} -save_signal {save posedge} \
-restore_signal {restore posedge}
";

const DESIGN: &str = r#"
module blk(input clk, input [WIDTH-1:0] d, output [WIDTH-1:0] o);
  reg [WIDTH-1:0] r, kept, m[0:1];
  always @(posedge clk) begin r <= d; kept <= d; m[d[0]] <= ~d; end
  assign o = r;
endmodule
module dut(input clk, iso, save, restore, input [WIDTH-1:0] d, input [31:0] k,
           output reg [15:0] f, output [WIDTH-1:0] o);
  blk u_d(.clk(clk), .d(d), .o(o));
  wire [WIDTH-1:0] sum = o + 1'b1, inv = ~o, up = o << 65, mux = o[k] ? o : ~o;
  wire signed [WIDTH-1:0] so = o; wire [WIDTH-1:0] down = so >>> (WIDTH - 2);
  reg [WIDTH-1:0] q; always @(posedge clk) begin q <= o; q[k +: 70] <= o[k -: 70]; end
  // One bit for each question, asked by compiled logic outside the domain.
  always_comb begin
    f[15] = ^o === 1'bx;            f[14] = o === {WIDTH{1'bx}};
    f[13] = (o == d) === 1'bx;      f[12] = o === d;
    f[11] = sum === {WIDTH{1'bx}};  f[10] = inv[k] === 1'bx;
    f[9] = ^inv[63:0] === 1'bx;     f[8] = up === {o[WIDTH-66:0], 65'b0};
    f[7] = down === {{WIDTH-2{o[WIDTH-1]}}, o[WIDTH-1 -: 2]};
    f[6] = mux === {WIDTH{1'bx}};   f[5] = (o & 1'b0) === 0;
    f[4] = (|(o | 1'b1)) === 1'b1;  f[3] = o[k +: 100] === {100{1'bx}};
    f[2] = q === {WIDTH{1'bx}};     f[1] = (o < d) === 1'bx;
    f[0] = {o, o} === {2{o}};
  end
endmodule
module tb; import UPF::*; reg s; reg clk = 0, iso = 0, save = 0, restore = 0;
  reg [WIDTH-1:0] d, old; reg [31:0] k = WIDTH / 2 + 3; wire [15:0] f; wire [WIDTH-1:0] o;
  dut u(clk, iso, save, restore, d, k, f, o);
  task tick; begin #5 clk = 1; #5 clk = 0; end endtask
  task show(input string t);
    #1 $display("R:%s %b r=%b kept=%b m0=%b", t, f, u.u_d.r === {WIDTH{1'bx}},
                u.u_d.kept === old, u.u_d.m[0] === {WIDTH{1'bx}});
  endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    d = {WIDTH/32{32'h1234_5678}}; old = d; tick; tick; show("on");
    // One x bit in the middle: the bits around it stay known.
    d[k] = 1'bx; tick; tick; show("one x"); d[k] = 1'b1; old = d; tick; tick;
    #1 save = 1; #1 save = 0; iso = 1; #1 s = supply_off("/tb/u/VDD"); tick; show("isolated");
    iso = 0; tick; tick; show("off");
    s = supply_on("/tb/u/VDD", 1.0); show("on again");
    #1 restore = 1; #1 restore = 0; show("restored");
    d = ~d; tick; tick; show("written");
    $finish;
  end
endmodule
"#;

#[test]
fn x_spreads_and_stops_in_wide_vectors_as_in_narrow_ones() {
    for width in [128, 2048, 16_384, 65_536, 131_072] {
        for executor in ["1", "0"] {
            let name = format!("wide_{width}_{executor}");
            let run = Case::new(&name, &DESIGN.replace("WIDTH", &width.to_string()))
                .upf(&format!("{ONE_DOMAIN}{INTENT}"))
                .env("XEZIM_TS_X", executor)
                .run();
            assert!(run.ok, "{}{}", run.out, run.err);
            assert_eq!(run.results(), EXPECTED, "{name}");
        }
    }
}

const EXPECTED: [&str; 7] = [
    "on 0001000110110001 r=0 kept=1 m0=0",
    "one x 1011110111110011 r=0 kept=0 m0=0",
    "isolated 0000000110110001 r=1 kept=0 m0=1",
    "off 1110111111111111 r=1 kept=0 m0=1",
    "on again 1110111111111111 r=1 kept=0 m0=1",
    "restored 1110111111111111 r=1 kept=1 m0=1",
    "written 0001000110110001 r=0 kept=0 m0=1",
];

/// A vector of more than 2**20 copies of a bit read 0, not x: the copies were
/// counted against a limit, and the result left empty, without a word.
#[test]
fn a_replication_of_more_than_a_million_copies_keeps_its_x() {
    let source = r#"
module tb; localparam N = (1 << 20) + 70; reg p = 0; wire [N-1:0] o; reg [N-1:0] r;
  assign o = p ? 0 : {N{1'bx}};
  initial begin
    #1 r = {N/2{2'b1x}};
    $display("R:%b %b %b %b", o === 'x, o[N-1], r[N-1 -: 4], r[3:0]);
  end
endmodule
"#;
    let run = Case::new("replicate_million", source).run();
    assert_eq!(run.results(), ["1 x 1x1x 1x1x"], "{}{}", run.out, run.err);
}
