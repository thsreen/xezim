//! IEEE 1801-2024 §6.24 `create_supply_net -resolve`: a net that several
//! switches drive. The option was ignored, and the net failed to elaborate or
//! took the last switch's value.
use crate::support::{Case, ONE_DOMAIN, Run};

const SOURCE: &str = r#"
module core(input clk, output reg q = 0); always @(posedge clk) q <= ~q; endmodule
module dut(input clk, input w, input s, output q); core u_d(.clk(clk), .q(q)); endmodule
module tb; import UPF::*; reg clk = 0, w = 0, s = 0; wire q; reg r; always #5 clk = ~clk;
  dut u(.clk(clk), .w(w), .s(s), .q(q));
  task show(input string t);
    #20 $display("R:%s off=%b", t, u.u_d.q === 1'bx);
  endtask
  initial begin
    r = supply_on("/tb/u/VDD", 1.0); r = supply_on("/tb/u/VSS", 0.0);
    force u.u_d.q = 0; release u.u_d.q;
    show("none"); w = 1; show("weak"); s = 1; show("both"); w = 0; show("strong"); s = 0; show("none");
    $finish;
  end
endmodule
"#;

/// The register is x while off and, having no reset, after power-up too, so
/// the domain's state is read from a combinational copy.
fn run(name: &str, resolve: &str) -> Run {
    let source = SOURCE.replace(
        "output reg q = 0); always @(posedge clk) q <= ~q;",
        "output q); assign q = clk ^ clk;",
    );
    let source = source.replace("    force u.u_d.q = 0; release u.u_d.q;\n", "");
    let intent = ONE_DOMAIN
        .replace("create_power_domain", &format!("create_supply_net VDDSW {resolve}\ncreate_power_domain"))
        .replace("-primary_power_net VDD", "-primary_power_net VDDSW")
        + "create_power_switch SWW -domain PD -output_supply_port {o VDDSW} -input_supply_port {i VDD} \
           -control_port {c w} -on_state {on i {c}} -off_state {off {!c}}
create_power_switch SWS -domain PD -output_supply_port {o VDDSW} -input_supply_port {i VDD} \
           -control_port {c s} -on_state {on i {c}} -off_state {off {!c}}\n";
    Case::new(name, &source).upf(&intent).run()
}

#[test]
fn parallel_switches_power_the_net_when_any_is_on() {
    let r = run("res_parallel", "-resolve parallel");
    assert!(r.ok, "{}{}", r.out, r.err);
    assert_eq!(
        r.results(),
        [
            "none off=1",
            "weak off=0",
            "both off=0",
            "strong off=0",
            "none off=1"
        ]
    );
}

/// `one_hot`: two sources on at once leave the net without a known state.
#[test]
fn one_hot_switches_must_not_both_be_on() {
    let r = run("res_one_hot", "-resolve one_hot");
    assert!(r.ok, "{}{}", r.out, r.err);
    assert_eq!(
        r.results(),
        [
            "none off=1",
            "weak off=0",
            "both off=1",
            "strong off=0",
            "none off=1"
        ]
    );
}

#[test]
fn several_drivers_without_a_resolution_are_an_error() {
    let r = run("res_none", "");
    assert!(!r.ok, "{}{}", r.out, r.err);
    assert!(
        r.err.contains("VDDSW") && r.err.contains("-resolve"),
        "{}",
        r.err
    );
}

/// The same intent gives the same messages in the same order every run
/// (aionhw/xezim-core#744): they came from hash tables in a new order each time.
#[test]
fn messages_come_in_the_same_order_every_run() {
    let mut intent = String::from("set_design_top tb\n");
    for i in 1..=4 {
        intent += &format!(
            "create_supply_net N{i}\ncreate_supply_port A{i}\ncreate_supply_port B{i}
connect_supply_net N{i} -ports {{A{i}}}\nconnect_supply_net N{i} -ports {{B{i}}}
create_supply_port P{i}\nconnect_supply_net NONE{i} -ports {{P{i}}}\n"
        );
    }
    let logs: Vec<String> = (0..6)
        .map(|i| {
            let source = "module tb; initial #1 $finish; endmodule\n";
            Case::new(&format!("order_{i}"), source)
                .upf(&intent)
                .run()
                .err
        })
        .collect();
    for name in ["N1", "N4", "NONE1", "NONE4"] {
        assert!(logs[0].contains(name), "no {name} in:\n{}", logs[0]);
    }
    assert!(
        logs.iter().all(|l| *l == logs[0]),
        "{}\n---\n{}",
        logs[0],
        logs[1]
    );
}
