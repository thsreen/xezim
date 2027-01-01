//! IEEE 1801-2024 §4.4: a powered-off domain reads x. When xezim cannot
//! corrupt what the intent names, the run has to fail: it used to print a
//! warning, or nothing, and let the domain keep its values.
use crate::support::{Case, ONE_DOMAIN, Run};

const TB: &str = r#"
module tb; import UPF::*; reg clk = 0; reg s; wire [3:0] q; always #5 clk = ~clk;
  dut u(.clk(clk), .q(q));
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0);
    #22 $display("R:on known=%b", ^q !== 1'bx);
    s = supply_off("/tb/u/VDD"); #1 $display("R:off q=%b", q);
    $finish;
  end
endmodule
module dut(input clk, output [3:0] q); block u_d(.clk(clk), .q(q)); endmodule
"#;

const BLOCK: &str = "module block(input clk, output reg [3:0] q = 0);
  always @(posedge clk) q <= q + 1;
endmodule
";

fn fails(run: &Run, why: &str) {
    assert!(!run.ok, "the run must fail:\n{}{}", run.out, run.err);
    assert!(
        run.err.contains(why) || run.out.contains(why),
        "no `{why}` in:\n{}{}",
        run.out,
        run.err
    );
    assert!(
        run.results().iter().all(|l| !l.starts_with("off")),
        "{}",
        run.out
    );
}

#[test]
fn a_design_file_module_is_corrupted() {
    let run = Case::new("corrupt_plain", &format!("{TB}{BLOCK}"))
        .upf(ONE_DOMAIN)
        .run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(run.results(), ["on known=1", "off q=xxxx"]);
}

/// A module found with `-y` was loaded after the intent had been applied, so
/// the domain had no signals.
#[test]
fn a_library_module_is_corrupted() {
    let run = Case::new("corrupt_library", TB)
        .upf(ONE_DOMAIN)
        .file(
            "lib/block.v",
            "module block(input clk, output [3:0] q); cnt u_c(clk, q); endmodule\n",
        )
        .file(
            "lib/cnt.v",
            "module cnt(input clk, output reg [3:0] q); initial q = 0;
               always @(posedge clk) q <= q + 1; endmodule\n",
        )
        .args(&["-y", "lib", "+libext+.v"])
        .run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(run.results(), ["on known=1", "off q=xxxx"]);
}

#[test]
fn an_element_that_does_not_exist_is_an_error() {
    let run = Case::new("missing_element", &format!("{TB}{BLOCK}"))
        .upf(&ONE_DOMAIN.replace("{u_d}", "{u_d u_gone}"))
        .run();
    fails(&run, "u_gone");
}

#[test]
fn an_element_without_signals_is_an_error() {
    let run = Case::new(
        "empty_element",
        &format!(
            "{}{}",
            TB.replace("block u_d(.clk(clk), .q(q));", "block u_d(); assign q = 0;"),
            "module block; endmodule\n"
        ),
    )
    .upf(ONE_DOMAIN)
    .run();
    fails(&run, "u_d");
}

/// A domain whose definition is found only at run time to hold nothing stops
/// the run when it is powered down.
#[test]
fn powering_down_a_domain_without_elements_is_fatal() {
    let run = Case::new("no_elements", &format!("{TB}{BLOCK}"))
        .upf(&ONE_DOMAIN.replace(" -elements {u_d}", ""))
        .run();
    fails(&run, "powered down but has no elements");
}

/// The intent is applied before the hierarchy exists. Where the source does
/// not settle which generate blocks there are, the elaborated design does.
fn everything_is_x(name: &str, extra: &str, block: &str, probes: &[&str]) {
    let shown: String = probes
        .iter()
        .map(|p| format!("$display(\"R:{p}=%b\", u.u_d.{p});"))
        .collect();
    let src = format!(
        "module tb; import UPF::*; reg clk = 0; reg s; wire [3:0] q; always #5 clk = ~clk;
           dut u(.clk(clk), .q(q)); {extra}
           initial begin
             s = supply_on(\"/tb/u/VDD\", 1.0); s = supply_on(\"/tb/u/VSS\", 0.0);
             #22 {shown} s = supply_off(\"/tb/u/VDD\"); #1 {shown} $finish;
           end
         endmodule
         module dut(input clk, output [3:0] q); block u_d(.clk(clk), .q(q)); endmodule
         {block}"
    );
    let run = Case::new(name, &src).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    let results = run.results();
    assert_eq!(results.len(), 2 * probes.len(), "{}", run.out);
    let (on, off) = results.split_at(probes.len());
    for line in on {
        assert!(!line.contains('x'), "{line} while on:\n{}", run.out);
    }
    for (line, probe) in off.iter().zip(probes) {
        let value = &line[probe.len() + 1..];
        assert!(
            value.chars().all(|c| c == 'x'),
            "{line} while off:\n{}",
            run.out
        );
    }
}

#[test]
fn blocks_chosen_by_package_constants_are_corrupted() {
    everything_is_x(
        "corrupt_package_constants",
        "",
        "package p;
           typedef enum logic [1:0] {SLOW, FAST} mode_e;
           typedef struct packed {logic [7:0] w; logic en;} cfg_t;
           localparam mode_e MODE = FAST;
           localparam cfg_t C = '{w: 8'd5, en: 1'b1};
           function automatic int twice(int a); return 2 * a; endfunction
         endpackage
         module block(input clk, output reg [3:0] q); import p::*;
           initial q = 0; always @(posedge clk) q <= q + 1;
           if (MODE == FAST) begin : g reg a = 1; end else begin : g reg b = 1; end
           if (C.en) begin : e reg [C.w-1:0] a = 0; end
           for (genvar i = 0; i < twice(2); i++) begin : l reg a = 0; end
           case (MODE) FAST: begin : c reg a = 1; end default: begin : c reg b = 1; end endcase
         endmodule",
        &["g.a", "e.a", "l[0].a", "l[3].a", "c.a"],
    );
}

#[test]
fn blocks_made_by_a_defparam_are_corrupted() {
    everything_is_x(
        "corrupt_defparam",
        "defparam u.u_d.N = 3;",
        "module block #(parameter N = 1)(input clk, output reg [3:0] q);
           initial q = 0; always @(posedge clk) q <= q + 1;
           for (genvar i = 0; i < N; i++) begin : l reg a = 0; end
           if (N > 1) begin : big reg a = 1; end
         endmodule",
        &["q", "l[0].a", "l[2].a", "big.a"],
    );
}

/// The whole of what a domain can hold, none of it left with its value: the
/// run would fail (`verify_corruption`) if anything had been missed, and must
/// not fail for what holds no value of its own.
#[test]
fn every_kind_of_declaration_is_covered() {
    everything_is_x(
        "corrupt_every_kind",
        "",
        "interface bus_if(input logic clk); logic [3:0] v = 4; endinterface
         module leaf(output a, input b); buf (a, b); wire w = b; endmodule
         module block #(parameter type T = logic [3:0])(input clk, output T q);
           typedef struct {logic [3:0] a; logic b[2];} us_t; us_t us; event ev; string str;
           union packed {logic [3:0] x; logic [3:0] y;} un = 0; reg [3:0] mem [0:1][0:3];
           function automatic int f1(int k); int z; z = k; return z; endfunction
           function static int f2(int k); int sz; sz = k; return sz; endfunction
           task t1; int tl; tl = 3; endtask
           initial begin : ini int loc; q = 0; us.a = 1; str = \"on\"; loc = 1; mem[1][2] = 7; end
           always @(posedge clk) begin : seq
             automatic int au = 3; static int st = 0; st = f1(1) + f2(2) + au; q <= q + 1; end
           assign implicit = q[0] | 1'b1;
           leaf u_l(.a(implicit2), .b(1'b1)); leaf u_a[1:0](.a(), .b(2'b11));
           bus_if bi(clk);
           property p1; @(posedge clk) 1; endproperty ap: assert property (p1);
         endmodule",
        &[
            "q",
            "us.a",
            "un",
            "mem[1][2]",
            "implicit",
            "implicit2",
            "u_l.w",
            "u_a[1].w",
            "bi.v",
        ],
    );
}

/// `bind` puts the instance in the domain of the instance it is bound to,
/// wherever it is written and however it names its target.
#[test]
fn bound_instances_are_corrupted() {
    everything_is_x(
        "corrupt_bind",
        "more m();",
        "module block(input clk, output reg [3:0] q);
           initial q = 0; always @(posedge clk) q <= q + 1;
         endmodule
         module chk(input clk, input [3:0] d); reg [3:0] last = 0;
           always @(posedge clk) last <= d; endmodule
         bind block chk u_module(.clk(clk), .d(q));
         module more; bind tb.u.u_d chk u_path(.clk(clk), .d(q));
           bind block chk u_inside(.clk(clk), .d(q)); endmodule",
        &["u_module.last", "u_path.last", "u_inside.last"],
    );
}

/// A domain that drives a bidirectional port drives x onto it when it is off
/// (§4.4: its drivers are corrupted), and leaves it alone when it only reads.
#[test]
fn a_driven_bidirectional_port_is_corrupted() {
    let src = "module tb; import UPF::*; reg s; reg oe = 1; reg [3:0] drv = 4'bz;
           wire [3:0] p, g, r; wire k; assign r = 4'd9; assign p = drv;
           dut u(oe, p, g, r, k);
           initial begin
             s = supply_on(\"/tb/u/VDD\", 1.0); s = supply_on(\"/tb/u/VSS\", 0.0);
             #22 $display(\"R:on p=%b g=%b r=%b k=%b\", p, g, r, k);
             s = supply_off(\"/tb/u/VDD\"); #1 $display(\"R:off p=%b g=%b r=%b k=%b\", p, g, r, k);
             s = supply_on(\"/tb/u/VDD\", 1.0); oe = 0; drv = 4'd6;
             #1 $display(\"R:up p=%b g=%b r=%b k=%b\", p, g, r, k); $finish;
           end
         endmodule
         module dut(input oe, inout [3:0] p, g, r, output k); block u_d(oe, p, g, r, k); endmodule
         module block(input oe, inout [3:0] p, g, r, output k);
           assign p = oe ? 4'd5 : 4'bz; bufif1 (g[0], 1'b1, oe); assign k = r[0];
         endmodule";
    let run = Case::new("corrupt_inout", src).upf(ONE_DOMAIN).run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(
        run.results(),
        [
            "on p=0101 g=zzz1 r=1001 k=1",
            "off p=xxxx g=zzzx r=1001 k=x",
            "up p=0110 g=zzzz r=1001 k=1",
        ]
    );
}
