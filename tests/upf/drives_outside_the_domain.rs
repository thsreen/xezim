//! Fix: what an off domain drives but does not declare kept its last value,
//! and nothing said so: a variable of an interface connected to a port of the
//! domain, or one written by hierarchical name. IEEE 1801-2024 §4.4 corrupts
//! what the logic of the domain drives. What cannot be corrupted is an error.
use crate::support::{Case, ONE_DOMAIN};
use std::fmt::Write;

/// Two instances of `blk`, one in the domain and one that stays on, each with
/// an interface (or an array of two) declared outside them.
fn source(port: &str, body: &str, read: &str) -> String {
    let (own, other) = if port.ends_with(']') {
        ("ia", "ja")
    } else {
        ("i", "j")
    };
    format!(
        r#"package pk; logic [3:0] g; endpackage
typedef struct packed {{logic [3:0] hi, lo;}} ps_t; typedef struct {{logic [3:0] a; logic [7:0] b;}} us_t;
interface bus(input logic clk); logic [3:0] v; logic [3:0] m[0:3]; logic [3:0] m2[0:1][0:2]; ps_t ps;
  us_t us; us_t ua[0:2]; logic [2047:0] big; real re; string st; int q[$]; wire [3:0] n; logic [7:0] sh;
  logic [3:0] keep = 7; modport drv(output v, import put); modport mon(input v, keep);
  task send(input [3:0] x); v = x; endtask function void put(input [3:0] x); v = x; endfunction
  clocking cb @(posedge clk); output v; endclocking
endinterface
module sub(input clk, input [3:0] d, bus c); always @(posedge clk) c.v <= d; endmodule
module subo(input clk, input [3:0] d, output logic [3:0] o); always @(posedge clk) o <= d; endmodule
module blk(input clk, input [3:0] d, {port}); reg own = 1; {body} endmodule
module dut(input clk, input [3:0] d); reg [3:0] h; wire [3:0] hn;
  bus i(clk); bus j(clk); bus ia[2](clk); bus ja[2](clk); blk u_d(clk, d, {own}); blk u_e(clk, d, {other});
endmodule
module tb; import UPF::*; reg clk = 0, s; reg [3:0] d = 9; dut u(clk, d); always #5 clk = ~clk;
  initial begin
    s = supply_on("/tb/u/VDD", 1.0); s = supply_on("/tb/u/VSS", 0.0); #12 $display("R:%0h", u.{own}{read});
    s = supply_off("/tb/u/VDD"); #1 $display("R:%0h %0h", u.{own}{read}, u.{other}{read});
    d = 6; #20 $display("R:%0h", u.{own}{read});
    s = supply_on("/tb/u/VDD", 1.0); #10 $display("R:%0h", u.{own}{read}); $finish;
  end
endmodule
"#
    )
}

/// Run all cases, four at a time, and report each that fails.
fn check<T: Sync>(cases: &[T], run: impl Fn(&T) -> Option<String> + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(String::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(case) =
                    cases.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    if let Some(failure) = run(case) {
                        writeln!(failures.lock().unwrap(), "{failure}").unwrap();
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{failures}");
}

/// Each way to drive the variable: x for as long as the driver is off, also
/// over clock edges; the same variable of the instance that stays on keeps its
/// value; the driver's value is back after power-up. Where the element that is
/// written depends on a variable, which is x after power-up, all are x.
#[test]
fn interface_variables_driven_by_an_off_domain_are_x() {
    // Name, port, body, what to read, its value after power-up.
    let cases = [
        (
            "nonblocking",
            "bus b",
            "always @(posedge clk) b.v <= d;",
            ".v",
            "6",
        ),
        (
            "modport",
            "bus.drv b",
            "always @(posedge clk) b.v <= d;",
            ".v",
            "6",
        ),
        (
            "generic",
            "interface b",
            "always @(posedge clk) b.v <= d;",
            ".v",
            "6",
        ),
        ("assign_net", "bus b", "assign b.n = d;", ".n", "6"),
        ("assign_variable", "bus b", "assign b.v = d;", ".v", "6"),
        ("always_comb", "bus b", "always_comb b.v = d;", ".v", "6"),
        (
            "concatenation",
            "bus b",
            "reg [3:0] l; always @(posedge clk) {b.v, l} <= {d, d};",
            ".v",
            "6",
        ),
        (
            "part",
            "bus b",
            "always @(posedge clk) b.sh[3:0] <= d;",
            ".sh[3:0]",
            "6",
        ),
        (
            "variable_part",
            "bus b",
            "reg [2:0] k = 0; always @(posedge clk) b.sh[k +: 4] <= d;",
            ".sh[3:0]",
            "x",
        ),
        (
            "memory",
            "bus b",
            "always @(posedge clk) b.m[1] <= d;",
            ".m[1]",
            "6",
        ),
        (
            "variable_word",
            "bus b",
            "reg [1:0] k = 1; always @(posedge clk) b.m[k] <= d;",
            ".m[1]",
            "x",
        ),
        (
            "two_dimensions",
            "bus b",
            "reg [1:0] k = 1; always @(posedge clk) b.m2[1][k] <= d;",
            ".m2[1][1]",
            "x",
        ),
        (
            "packed_member",
            "bus b",
            "always @(posedge clk) b.ps.lo <= d;",
            ".ps.lo",
            "6",
        ),
        (
            "member",
            "bus b",
            "always @(posedge clk) b.us.a <= d;",
            ".us.a",
            "6",
        ),
        (
            "structure",
            "bus b",
            "always @(posedge clk) b.us <= '{d, d};",
            ".us.a",
            "6",
        ),
        (
            "array_of_structures",
            "bus b",
            "always @(posedge clk) b.ua[1].a <= d;",
            ".ua[1].a",
            "6",
        ),
        (
            "2048_bits",
            "bus b",
            "always @(posedge clk) b.big <= {512{d}};",
            ".big[2047:2044]",
            "6",
        ),
        (
            "loop",
            "bus b",
            "always @(posedge clk) for (int k = 0; k < 4; k++) b.v[k] <= d[k];",
            ".v",
            "6",
        ),
        (
            "generate",
            "bus b",
            "for (genvar k = 0; k < 4; k++) always @(posedge clk) b.v[k] <= d[k];",
            ".v",
            "6",
        ),
        (
            "gate",
            "bus b",
            "buf (b.n[0], d[0]), (b.n[1], d[1]);",
            ".n[1:0]",
            "2",
        ),
        (
            "own_task",
            "bus b",
            "task t; b.v = d; endtask always @(posedge clk) t;",
            ".v",
            "6",
        ),
        (
            "output_argument",
            "bus b",
            "task t(output [3:0] z); z = d; endtask always @(posedge clk) t(b.v);",
            ".v",
            "6",
        ),
        (
            "interface_task",
            "bus b",
            "always @(posedge clk) b.send(d);",
            ".v",
            "6",
        ),
        (
            "interface_function",
            "bus.drv b",
            "always @(posedge clk) b.put(d);",
            ".v",
            "6",
        ),
        ("below", "bus b", "sub s(clk, d, b);", ".v", "6"),
        ("output_port", "bus b", "subo s(clk, d, b.v);", ".v", "6"),
        (
            "interface_array",
            "bus b[2]",
            "always @(posedge clk) b[1].v <= d;",
            "[1].v",
            "6",
        ),
    ];
    check(&cases, |(name, port, body, read, up)| {
        let run = Case::new(&format!("outside_{name}"), &source(port, body, read))
            .upf(ONE_DOMAIN)
            .run();
        let on = if *name == "gate" { "1" } else { "9" };
        let want = [on, &format!("x {on}"), "x", up];
        (!run.ok || run.results() != want)
            .then(|| format!("{name}: {:?} {}", run.results(), run.err))
    });
}

/// A variable of the module around the domain, written by hierarchical name
/// from the domain, by a process or a continuous assignment.
#[test]
fn hierarchical_writes_of_an_off_domain_are_x() {
    let cases = [
        ("upward", "always @(posedge clk) if (own) dut.h <= d;", "h"),
        (
            "from_the_top",
            "always @(posedge clk) if (own) tb.u.h <= d;",
            "h",
        ),
        ("assigned", "assign dut.hn = d;", "hn"),
    ];
    check(&cases, |(name, body, read)| {
        let source = source("bus b", body, ".v")
            .replace("blk u_e(clk, d, j);", "")
            .replace("u.i.v", &format!("u.{read}"))
            .replace("u.j.v", "u.i.keep");
        let run = Case::new(&format!("outside_{name}"), &source)
            .upf(ONE_DOMAIN)
            .run();
        // `own` is x after power-up, so the process does not write.
        let up = if *name == "assigned" { "6" } else { "x" };
        (!run.ok || run.results() != ["9", "x 7", "x", up])
            .then(|| format!("{name}: {:?} {}", run.results(), run.err))
    });
}

/// What the intent cannot corrupt stops the run and is named.
#[test]
fn a_drive_that_cannot_be_corrupted_is_an_error() {
    let cases = [
        (
            "clocking",
            "always @(posedge clk) b.cb.v <= d;",
            "'u.i.cb.v'",
        ),
        ("package", "always @(posedge clk) pk::g <= d;", "'pk.g'"),
        (
            "variable_structure",
            "reg [1:0] k = 1; always @(posedge clk) b.ua[k].a <= d;",
            "'u.i.ua[?].a'",
        ),
    ];
    check(&cases, |(name, body, named)| {
        let run = Case::new(&format!("outside_{name}"), &source("bus b", body, ".v"))
            .upf(ONE_DOMAIN)
            .run();
        let all = format!("{}{}", run.out, run.err);
        (run.ok || !all.contains("cannot determine what 'u.u_d' drives") || !all.contains(named))
            .then(|| format!("{name}: {all}"))
    });
}

/// A domain that only reads an interface leaves it alone.
#[test]
fn an_interface_that_an_off_domain_reads_keeps_its_values() {
    let body =
        "reg [3:0] z; always @(posedge clk) begin : n logic [3:0] h; h = b.keep; z <= h; end";
    let run = Case::new("outside_read", &source("bus.mon b", body, ".keep"))
        .upf(ONE_DOMAIN)
        .run();
    assert!(run.ok, "{}{}", run.out, run.err);
    assert_eq!(run.results(), ["7", "7 7", "7", "7"]);
}
