//! What a powered-off domain and its memories read (IEEE 1801-2024 §4.4), now
//! that a run with UPF leaves out the blocks of an off domain, and powers a
//! large memory down as a whole.
use crate::support::{Case, ONE_DOMAIN, Run};

const MEMORY: &str = r#"
module ram(input clk, input we, input [16:0] ad, input [31:0] d, output reg [31:0] q);
  reg [31:0] m[0:(1<<17)-1]; int two[0:(1<<17)-1]; logic [99:0] w[0:9999][0:1];
  always @(posedge clk) begin
    if (we) begin m[ad] <= d; two[ad] <= d; w[ad][1] <= {68'd1, d}; end
    q <= m[ad];
  end
endmodule
module dut(input clk, input we, input [16:0] ad, input [31:0] d); wire [31:0] q;
  ram u_d(.clk(clk), .we(we), .ad(ad), .d(d), .q(q));
endmodule
module tb; import UPF::*; reg clk = 0, we = 0; reg [16:0] ad = 3; reg [31:0] d = 32'h1234; reg s;
  dut u(.clk(clk), .we(we), .ad(ad), .d(d)); always #5 clk = ~clk;
  int unknown;
  task show(input string t);
    $display("R:%s m3=%h m9=%h end=%h two=%0d w=%h q=%h", t, u.u_d.m[3], u.u_d.m[9],
      u.u_d.m[(1<<17)-1], u.u_d.two[3], u.u_d.w[3][1], u.q);
  endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    #1 show("start"); we = 1; #20 show("write");
    s = supply_off("/tb/u/VDD"); #20 show("off");
    u.u_d.m[9] = 7; #1 show("store");
    force u.u_d.m[9] = 8; #1 show("force"); release u.u_d.m[9]; #1 show("release");
    we = 0; s = supply_on("/tb/u/VDD", 1.0); #1 show("up"); #20 show("clock");
    foreach (u.u_d.m[i]) if (i != 9 && u.u_d.m[i] === 32'hx) unknown++;
    $display("R:unknown=%0d", unknown);
    we = 1; #20 show("again"); $finish;
  end
endmodule
"#;

#[test]
fn a_memory_reads_x_until_it_is_written_and_after_power_off() {
    let run = Case::new("off_memory", MEMORY).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    let x = "xxxxxxxx";
    let wx = "x".repeat(25);
    let line = |t: &str, m3: &str, m9: &str, two: u32, w: &str, q: &str| {
        format!("{t} m3={m3} m9={m9} end={x} two={two} w={w} q={q}")
    };
    let w = "0000000000000000100001234";
    assert_eq!(
        run.results(),
        [
            line("start", x, x, 0, &wx, x),
            line("write", "00001234", x, 0x1234, w, "00001234"),
            line("off", x, x, 0, &wx, x),
            line("store", x, x, 0, &wx, x),
            line("force", x, "00000008", 0, &wx, x),
            line("release", x, "00000008", 0, &wx, x),
            line("up", x, "00000008", 0, &wx, x),
            line("clock", x, "00000008", 0, &wx, x),
            format!("unknown={}", (1 << 17) - 1),
            line("again", "00001234", "00000008", 0x1234, w, "00001234"),
        ]
    );
}

const MIXED: &str = r#"
module blk(input clk, input [3:0] d, output reg [3:0] out);
  reg [3:0] a = 0; int n = 0; reg [3:0] few[0:3]; initial out = 0;
  always @(posedge clk) begin a <= d; n <= n + 1; few[d[1:0]] <= d; end
  always @(posedge clk) begin a <= d; $display("R:ran"); end
  always @(posedge clk) out <= d;
endmodule
module dut(input clk, input [3:0] d, input iso, output [3:0] out);
  blk u_d(.clk(clk), .d(d), .out(out));
endmodule
module tb; import UPF::*; reg clk = 0; reg [3:0] d = 5; reg iso = 0; reg s; wire [3:0] out;
  dut u(.clk(clk), .d(d), .iso(iso), .out(out));
  task show(input string t);
    #1 $display("R:%s a=%b n=%0d s=%b out=%b", t, u.u_d.a, u.u_d.n, u.u_d.few[1], out);
  endtask
  task tick; #1 clk = 1; #1 clk = 0; endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); #1;
    tick; show("on"); iso = 1; s = supply_off("/tb/u/VDD"); #1 tick; show("off");
    s = supply_on("/tb/u/VDD", 1.0); show("up"); tick; show("edge"); $finish;
  end
endmodule
"#;

/// A block that prints still runs in an off domain; one that only writes
/// corrupted registers does not; the isolated output keeps its clamp.
#[test]
fn only_blocks_without_other_effects_are_left_out() {
    let intent = format!(
        "{ONE_DOMAIN}create_supply_net VAO
create_supply_port VAO
connect_supply_net VAO -ports VAO
set_isolation ISO -domain PD -isolation_power_net VAO -isolation_ground_net VSS -clamp_value 1 -applies_to outputs -isolation_signal iso -isolation_sense high -location parent
"
    );
    let source = MIXED.replace(
        "#1;\n    tick",
        "s = supply_on(\"/tb/u/VAO\", 1.0); #1;\n    tick",
    );
    let run = Case::new("off_mixed", &source)
        .upf(&intent)
        .args(&["--verbose"])
        .run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(
        run.results(),
        [
            "ran",
            "on a=0101 n=1 s=0101 out=0101",
            "ran",
            "off a=xxxx n=0 s=xxxx out=1111",
            "up a=xxxx n=0 s=xxxx out=1111",
            "ran",
            "edge a=0101 n=1 s=0101 out=1111",
        ]
    );
    assert!(run.count("powered_off_skips") > 0);
}

/// Runs a design whose domain is on, off, and on again,
/// with a process that keeps a variable across its waits, and shows what the
/// always-on logic made of it.
fn on_off_on(name: &str, end: &str, two_state: &str) -> Run {
    let source = r#"
module blk(input clk, input [7:0] d); reg [7:0] a = 0; always @(posedge clk) a <= d + a; endmodule
module dut(input clk, input [7:0] d); blk u_d(.clk(clk), .d(d)); wire [7:0] w = d ^ 8'h55; endmodule
module tb; import UPF::*; reg s; reg clk = 0; reg [7:0] d = 1; reg [15:0] sum = 0; reg [15:0] walk = 0;
  dut u(.clk(clk), .d(d)); always #5 clk = ~clk;
  always @(negedge clk) d <= d + 3;
  always @(posedge clk) sum <= sum + u.w;
  initial begin : process
    automatic int unsigned k = 7;
    forever begin #3 k = k * 5 + 1; #4 walk = walk ^ k[15:0]; end
  end
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    #1000 $display("R:on %b %h %h", ^u.u_d.a === 1'bx, sum, walk);
    END1
    s = supply_off("/tb/u/VDD"); #1000 $display("R:off %b %h %h", ^u.u_d.a === 1'bx, sum, walk);
    END2
    s = supply_on("/tb/u/VDD", 1.0); #1000 $display("R:up %b %h %h", ^u.u_d.a === 1'bx, sum, walk);
    $finish;
  end
endmodule
"#;
    let source = source
        .replace("END1", if end == "on" { "$finish;" } else { "" })
        .replace("END2", if end == "off" { "$finish;" } else { "" });
    let run = Case::new(name, &source)
        .upf(ONE_DOMAIN)
        .args(&["--verbose"])
        .env("XEZIM_TWO_STATE", two_state)
        .run();
    assert!(run.ok, "{}{}", run.out, run.err);
    run
}

/// The two-state executor holds no x: with UPF it never runs, on or off,
/// whatever the environment says. The one that keeps the x bits takes its
/// place; on the general one powered runs were about twice as slow.
#[test]
fn the_two_state_executor_never_runs_with_upf() {
    let runs = ["on", "off", "up"].map(|end| {
        let run = on_off_on(&format!("ts_{end}"), end, "1");
        assert_eq!(run.count("two_state_evals"), 0, "{end}");
        run.count("x_plane_runs")
    });
    // The powered logic stays on the fast executor beside an off domain.
    assert!(runs[0] > 200, "{runs:?}");
    assert!(runs[1] > runs[0] + 100, "{runs:?}");
    assert!(runs[2] > runs[1] + 100, "{runs:?}");
}

/// The values are those of the general four-state executor.
#[test]
fn the_x_plane_executor_does_not_change_a_value() {
    let both = on_off_on("ts_values_on", "up", "1");
    let four_state = on_off_on("ts_values_off", "up", "0");
    assert_eq!(both.results(), four_state.results());
    let flags: Vec<_> = both
        .results()
        .iter()
        .map(|l| l.split(' ').nth(1).unwrap().to_owned())
        .collect();
    assert_eq!(flags[..2], ["0", "1"], "{}", both.out);
    // The process does not depend on the supplies.
    let mut walk = 0u32;
    let mut k = 7u32;
    for _ in 0..1000 / 7 {
        k = k.wrapping_mul(5).wrapping_add(1);
        walk ^= k & 0xffff;
    }
    assert!(
        both.results()[0].ends_with(&format!(" {walk:04x}")),
        "{walk:04x}: {}",
        both.out
    );
}

/// `===` in an `if` was run as `==` by the x-plane executor, so x never
/// matched x (IEEE 1800-2023 §11.4.5), and `>>>` made every bit x when only
/// the vacated ones take an unknown sign bit (§11.4.10). Runs without UPF had
/// both, too.
#[test]
fn the_x_plane_executor_compares_x_and_shifts_an_unknown_sign() {
    let source = r#"
module blk(input clk, input [7:0] d); reg [7:0] a = 0; always @(posedge clk) a <= d; endmodule
module dut(input clk, input [7:0] a, b, input signed [7:0] c, input [2:0] n,
           output reg [7:0] q, output [7:0] s, output sb);
  blk u_d(.clk(clk), .d(a));
  always @(posedge clk) if (a === b) q <= a & 8'h0f; else q <= ~a;
  assign s = c >>> (n & 3'd7), sb = c >>> (n & 3'd7);
endmodule
module tb; import UPF::*; reg p; reg clk = 0; reg [7:0] a = 3, b = 4, c = 8'h84; reg [2:0] n = 2;
  wire [7:0] q, s; wire sb;
  dut u(clk, a, b, c, n, q, s, sb); always #5 clk = ~clk;
  initial begin
    p = supply_on("/tb/u/VDD", 1.0); p = supply_on("/tb/u/VSS", 0.0);
    #20 $display("R:%b %b %b", q, s, sb);
    a = 'x; b = 'x; c = 8'bz0000110; #10 $display("R:%b %b %b", q, s, sb);
    a = 8'b1x; b = 8'b10; c = 8'bx01z0110; n = 4; #10 $display("R:%b %b %b", q, s, sb);
    c = 'z; n = 7; #10 $display("R:%b %b %b", q, s, sb);
    n = 3'b0x1; #10 $display("R:%b %b %b", q, s, sb);
    $finish;
  end
endmodule
"#;
    for upf in [true, false] {
        // Without UPF there is no package to import and nothing to supply.
        let source = if upf {
            source.to_owned()
        } else {
            source
                .replace("import UPF::*; reg p;", "")
                .replace("p = supply_on(\"/tb/u/VDD\", 1.0);", "")
                .replace("p = supply_on(\"/tb/u/VSS\", 0.0);", "")
        };
        for executor in ["1", "0"] {
            let name = format!("tsx_ops_{upf}_{executor}");
            let case = Case::new(&name, &source).env("XEZIM_TS_X", executor);
            let run = if upf { case.upf(ONE_DOMAIN) } else { case }.run();
            assert!(run.ok, "{}{}", run.out, run.err);
            assert_eq!(
                run.results(),
                [
                    "11111100 11100001 1",
                    "0000xxxx zzz00001 1",
                    "1111110x xxxxx01z z",
                    "1111110x zzzzzzzz z",
                    "1111110x xxxxxxxx x"
                ],
                "{name}"
            );
        }
    }
}

/// A whole-array copy (§7.6) and a loop over the elements, both of which can
/// move the array in one step, with live data in the source.
const BULK: &str = r#"
module src; reg [31:0] a[0:255]; endmodule
module blk(input clk);
  reg [31:0] b[0:255], c[0:255], d[0:255]; integer i;
  always @(posedge clk) b <= tb.live.a;
  always @(posedge clk) d = tb.live.a;
  always @(posedge clk) for (i = 0; i < 256; i = i + 1) c[i] <= tb.live.a[i];
endmodule
module dut(input clk); blk u_d(.clk(clk)); endmodule
module tb; import UPF::*; reg clk = 0; reg s; integer k, x, good;
  src live(); dut u(.clk(clk));
  task tick; #1 clk = 1; #1 clk = 0; #1; endtask
  task show(input string t);
    x = 0; good = 0;
    for (k = 0; k < 256; k = k + 1) begin
      x += (u.u_d.b[k] === 'x) + (u.u_d.c[k] === 'x) + (u.u_d.d[k] === 'x);
      good += (u.u_d.b[k] === k) + (u.u_d.c[k] === k) + (u.u_d.d[k] === k);
    end
    $display("R:%s x=%0d good=%0d", t, x, good);
  endtask
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    #1 for (k = 0; k < 256; k = k + 1) live.a[k] = k;
    tick; show("on");
    s = supply_off("/tb/u/VDD"); #1 show("off"); tick; tick; show("copied");
    s = supply_on("/tb/u/VDD", 1.0); #1 show("up"); tick; show("again"); $finish;
  end
endmodule
"#;

#[test]
fn a_bulk_copy_does_not_write_a_powered_off_memory() {
    for executor in ["1", "0"] {
        let run = Case::new(&format!("off_bulk_{executor}"), BULK)
            .env("XEZIM_TS_X", executor)
            .upf(ONE_DOMAIN)
            .run();
        assert!(run.ok, "{}{}", run.out, run.err);
        assert_eq!(
            run.results(),
            [
                "on x=0 good=768",
                "off x=768 good=0",
                "copied x=768 good=0",
                "up x=768 good=0",
                "again x=0 good=768",
            ],
            "XEZIM_TS_X={executor}"
        );
    }
}
