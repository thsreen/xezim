//! IEEE 1800-2023 §7.4.6 and §11.5.1: bits selected outside a vector read x
//! and are not written, however far outside, and an unknown index selects
//! nothing. The label arithmetic was done in 32 bits: a large unsigned index
//! came out negative or small, so it read a real bit, and a part-select store
//! with one overwrote the whole vector.
use crate::support::{Case, ONE_DOMAIN};

/// Runs `body` in a module, as a UPF run and a plain one, with the executor
/// that keeps x bits and with the general one, and expects `want` of each.
pub fn check(name: &str, body: &str, stimulus: &str, want: &[&str]) {
    for (upf, executor) in [(true, "1"), (true, "0"), (false, "1"), (false, "0")] {
        let supply = if upf {
            "s = supply_on(\"/tb/u/VDD\", 1.0); s = supply_on(\"/tb/u/VSS\", 0.0);"
        } else {
            ""
        };
        let import = if upf { "import UPF::*; reg s;" } else { "" };
        let source = format!(
            "module blk; reg clk = 0; task tick; #1 clk = 1; #1 clk = 0; #1; endtask\n{body}\nendmodule
             module dut; blk u_d(); endmodule
             module tb; {import} dut u(); initial begin {supply} #1\n{}\n$finish; end endmodule",
            stimulus.replace("u.", "u.u_d.").replace("TICK", "u.u_d.tick;")
        );
        let label = format!("{name}_{upf}_{executor}");
        let case = Case::new(&label, &source).env("XEZIM_TS_X", executor);
        let run = if upf { case.upf(ONE_DOMAIN) } else { case }.run();
        assert!(run.ok, "{label}\n{}{}", run.out, run.err);
        assert_eq!(run.results(), want, "{label}");
    }
}

#[test]
fn a_part_select_store_far_outside_writes_nothing() {
    check(
        "far_store",
        "reg [63:0] q, p, n; reg [47:0] w; reg [31:0] i; reg [40:5] u; reg [2:0] j; reg [2047:0] big;
         always @(posedge clk) begin
           q[w +: 3] <= 5; q[i +: 3] <= 5; p[w -: 3] = 5; p[i -: 3] = 5; n[i -: 3] <= 5;
           u[j +: 3] <= 5; u[w] <= 0; big[i +: 1024] <= 0; big[w -: 1500] = 0;
         end",
        r#"u.q = 64'h12345678; u.p = u.q; u.n = u.q; u.u = '1; u.big = '1;
           u.w = 48'hffff_ffff_ffff; u.i = 32'hffff_ffff; u.j = 0; TICK
           $display("R:%h %h %h %h %b", u.q, u.p, u.n, u.u, &u.big);
           u.w = 48'h1_0000_0007; u.i = 32'h8000_0000; TICK
           $display("R:%h %h %h %h %b", u.q, u.p, u.n, u.u, &u.big);
           u.w = 1; u.i = 'x; u.j = 4; TICK
           $display("R:%h %h %h %h %b", u.q, u.p, u.n, u.u, &u.big);"#,
        &[
            "0000000012345678 0000000012345678 0000000012345678 fffffffff 1",
            "0000000012345678 0000000012345678 0000000012345678 fffffffff 1",
            "000000001234567a 000000001234567a 0000000012345678 ffffffffe 0",
        ],
    );
}

#[test]
fn a_select_far_outside_reads_x() {
    check(
        "far_read",
        "reg [31:0] v; reg [6:-9] n; reg [0:23] a; reg [3:0][7:0] p; reg [2047:0] big;
         reg [47:0] w; reg [31:0] i; reg [69:0] h; reg [2:0] e; wire [2:0] v3, n3, a3; wire n1; wire [7:0] pe;
         wire [1023:0] b;
         assign v3 = v[w +: 3], n3 = n[i +: 3], n1 = n[i], a3 = a[w -: 3], pe = p[h], b = big[w +: 1024];
         always @(posedge clk) e <= v[i +: 3];",
        r#"u.v = 32'h87654321; u.n = 16'h1234; u.a = 24'habcdef; u.p = u.v; u.big = {64{32'h1}};
           u.w = 48'h1_0000_0002; u.i = 32'hffff_fffd; u.h = {2'b01, 68'd2}; TICK
           $display("R:%b %b %b %b %b %b %b", u.v3, u.n3, u.n1, u.a3, u.pe, u.e, u.b === 'x);
           u.w = 30; u.i = 32'hffff_ffff; u.h = 2; TICK
           $display("R:%b %b %b %b %b %b %b", u.v3, u.n3, u.n1, u.a3, u.pe, u.e, ^u.b);
           u.w = 1500; TICK $display("R:%b %b", u.b[547:0] === u.big[2047:1500], u.b[1023:548] === 'x);"#,
        &[
            "xxx xxx x xxx xxxxxxxx xxx 1",
            "x10 xxx x xxx 01100101 xxx 0",
            "1 1",
        ],
    );
}

/// A store that starts below bit 0 writes the bits that are inside, in an
/// element of a memory as in a vector.
#[test]
fn a_store_partly_outside_writes_the_rest() {
    check(
        "partly",
        "reg [7:0] m[0:1], b[0:1]; reg [7:0] v; reg signed [2:0] k; reg [31:0] i;
         always @(posedge clk) begin m[1][k +: 3] <= 3'b101; b[1][k +: 3] = 3'b101; v[k +: 3] <= 3'b101; end
         always @(posedge clk) b[0][i -: 4] = 4'b1111;",
        r#"u.m[1] = 0; u.b[1] = 0; u.b[0] = 0; u.v = 0; u.k = -2; u.i = 1; TICK
           $display("R:%b %b %b %b", u.m[1], u.b[1], u.v, u.b[0]);
           u.k = -1; u.i = 32'hffff_ffff; TICK
           $display("R:%b %b %b %b", u.m[1], u.b[1], u.v, u.b[0]);"#,
        &[
            "00000001 00000001 00000001 00000011",
            "00000010 00000010 00000010 00000011",
        ],
    );
}

/// `s[k][j] = 1` with an unknown `k` stored to `s[0]`.
#[test]
fn an_unknown_word_index_writes_no_word() {
    check(
        "unknown_word",
        "reg [9:2] s[0:3]; reg [7:0] m[0:3]; reg signed [2:0] k; reg [2:0] j;
         task put; begin s[k][j] = 1; m[k][j] = 1; s[k][5] = 1; end endtask",
        r#"for (int n = 0; n < 4; n++) begin u.s[n] = 0; u.m[n] = 0; end
           u.k = 'x; u.j = 3; u.put; #1 $display("R:%b %b", u.s[0], u.m[0]);
           u.k = 3'b0z0; u.put; #1 $display("R:%b %b", u.s[0], u.m[0]);
           u.k = 1; u.put; #1 $display("R:%b %b %b", u.s[0], u.s[1], u.m[1]);"#,
        &[
            "00000000 00000000",
            "00000000 00000000",
            "00000000 00001010 00001000",
        ],
    );
}

/// §10.7, §11.8.2: a word is extended by its own type when it is stored in a
/// wider register: `reg [31:0] q <= s[i]` read `0000fffb` from a signed
/// 16-bit -5, and an unknown unsigned word filled the upper bits with x.
#[test]
fn a_memory_word_is_extended_by_its_own_type() {
    check(
        "extend",
        "reg signed [15:0] s[0:3]; reg [15:0] m[0:3]; reg signed [1000:0] w[0:3]; reg [2:0] i;
         reg [31:0] a, b; reg [2047:0] c; wire [31:0] d = s[i];
         always @(posedge clk) begin a <= s[i]; b <= m[i]; c <= w[i]; end",
        r#"u.s[1] = -5; u.m[1] = -5; u.w[1] = -5; u.i = 1; TICK
           $display("R:%h %h %h %b", u.a, u.b, u.d, u.c === {{2045{1'b1}}, 3'b011});
           u.i = 5; TICK $display("R:%h %h %h %b", u.a, u.b, u.d, u.c === 'x);
           u.i = 'x; TICK $display("R:%h %h %h %b", u.a, u.b, u.d, u.c === 'x);"#,
        &[
            "fffffffb 0000fffb fffffffb 1",
            "xxxxxxxx 0000xxxx xxxxxxxx 1",
            "xxxxxxxx 0000xxxx xxxxxxxx 1",
        ],
    );
}

/// Memories declared in a task or function, which are compiled to registers:
/// the index was cut to 64 bits, so 2**69 + 1 selected word 1.
#[test]
fn a_local_memory_takes_the_whole_index() {
    check(
        "local_memory",
        "reg [69:0] i; reg [7:0] r, w1, b; reg [31:0] all;
         function automatic [7:0] get(input [69:0] k); reg [7:0] m[1:4]; begin
           m[1] = 1; m[2] = 2; m[3] = 3; m[4] = 4; get = m[k]; end endfunction
         function automatic [7:0] pick(input [69:0] k); reg [7:0] m[0:2][1:2]; begin
           foreach (m[a, c]) m[a][c] = 8'hff; pick = {7'b0, m[k][1][3]}; end endfunction
         task automatic put(input [69:0] k, output [31:0] o); reg [0:7] m[0:3]; begin
           foreach (m[a]) m[a] = a; m[k] = 8'h99; m[2][k +: 3] = 3'b111;
           o = {m[0], m[1], m[2], m[3]}; end endtask
         always @(posedge clk) begin r <= get(i); b <= pick(i); put(i, all); end",
        r#"u.i = 1; TICK $display("R:%h %h %h", u.r, u.b, u.all);
           u.i = {1'b1, 69'd1}; TICK $display("R:%h %b %h", u.r, u.b, u.all);
           u.i = 'x; TICK $display("R:%h %b %h", u.r, u.b, u.all);
           u.i = 6; TICK $display("R:%h %b %h", u.r, u.b, u.all);"#,
        &[
            "01 01 00997203",
            "xx 0000000x 00010203",
            "xx 0000000x 00010203",
            "xx 0000000x 00010303",
        ],
    );
}

/// Bases at the ends of an `int`: the position of an element is the index
/// times its width, which wrapped at 32 bits and read element 2.
#[test]
fn an_element_position_does_not_wrap() {
    check(
        "elements",
        "reg signed [31:0] i; reg [63:0][31:0] h; reg [159:0] up, dn; wire [159:0] w = h[i +: 5];
         always @(posedge clk) begin up <= h[i +: 5]; dn <= h[i -: 5]; end",
        r#"u.h = {64{32'h1234_5678}}; u.i = 32'h8000_0002; TICK
           $display("R:%h %h %h", u.up, u.dn, u.w);
           u.i = 4; TICK $display("R:%h %h %h", u.up, u.dn, u.w);"#,
        &[
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx \
             xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx \
             xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "1234567812345678123456781234567812345678 \
             1234567812345678123456781234567812345678 \
             1234567812345678123456781234567812345678",
        ],
    );
}

/// §10.4.2: a nonblocking store keeps the index it was scheduled with, at
/// its whole width. An index above 64 bits stayed a variable, and one of
/// 2**69 stored to bit 0 of an ascending vector.
#[test]
fn a_nonblocking_store_keeps_its_whole_index() {
    check(
        "nba_index",
        "reg [69:0] i, k; reg [0:99] a; reg [7:0] m [0:1][0:1];
         always @(posedge clk) begin k = i; a[k] <= 1; m[k][1] <= 8'h77; k = 1; end",
        r#"u.a = 0; u.m[0][1] = 0; u.m[1][1] = 0; u.i = {1'b1, 69'd0}; TICK
           $display("R:%h %h %h", u.a, u.m[0][1], u.m[1][1]);
           u.i = 0; TICK $display("R:%h %h %h", u.a, u.m[0][1], u.m[1][1]);"#,
        &[
            "0000000000000000000000000 00 00",
            "8000000000000000000000000 77 00",
        ],
    );
}

/// Packed arrays declared in a task: a part-select wholly below element 0
/// stored to bit 0, and a base at the end of 64 bits read a narrower value.
#[test]
fn a_local_packed_array_drops_elements_outside() {
    check(
        "local_packed",
        "reg signed [63:0] i; reg [69:0] j; reg [23:0] st; reg [3:0] rd; reg b;
         task automatic t(input signed [63:0] k, input [69:0] n, output [23:0] s, output [3:0] r, output o);
           reg [5:0][3:0] l; reg [1:4][2:0][4:0] g; reg [0:7] v[0:1]; begin
             l = 0; l[k -: 2] = 8'hff; s = l; g = '1; r = {2'b00, g[3][1][k +: 2]};
             v[0] = 8'hff; v[1] = 8'hff; o = v[1][n]; end endtask
         always @(posedge clk) t(i, j, st, rd, b);",
        r#"u.i = -3; u.j = 0; TICK $display("R:%h %b %b", u.st, u.rd, u.b);
           u.i = 64'h7fff_ffff_ffff_ffff; u.j = {1'b1, 69'd3}; TICK
           $display("R:%h %b %b", u.st, u.rd, u.b);
           u.i = 1; u.j = 7; TICK $display("R:%h %b %b", u.st, u.rd, u.b);"#,
        &["000000 00xx 1", "000000 00xx x", "0000ff 0011 1"],
    );
}

/// Members of packed structs: an unknown index of a packed array reads x in
/// every bit of the element, where a struct held in an array gave one x bit
/// and zeros above it; an ascending member takes the right bits of a value
/// that is stored partly outside it.
#[test]
fn a_struct_member_select_keeps_every_bit() {
    check(
        "struct_member",
        "typedef struct packed { logic [2:0] a; logic [3:0][7:0] p; logic [1:4][4:0] g;
           logic [0:23] f; logic z; } st;
         logic [3:0] i; st s, m [0:1]; reg [7:0] r, u; reg [4:0] q; wire [7:0] w = m[1].p[i];
         always @(posedge clk) begin r = m[1].p[i]; u = s.p[i]; q <= m[1].g[i];
           s.f = 0; s.f[i + 5'd20 +: 3] = 3'b110; end",
        r#"u.m[0] = '1; u.m[1] = '1; u.s = '1;
           u.i = 'x; TICK $display("R:%b %b %b %b %h", u.r, u.u, u.w, u.q, u.s.f);
           u.i = 2; TICK $display("R:%b %b %b %b %h", u.r, u.u, u.w, u.q, u.s.f);
           u.i = 9; TICK $display("R:%b %b %b %b %h", u.r, u.u, u.w, u.q, u.s.f);"#,
        &[
            "xxxxxxxx xxxxxxxx xxxxxxxx xxxxx 000000",
            "11111111 11111111 11111111 11111 000003",
            "xxxxxxxx xxxxxxxx xxxxxxxx xxxxx 000000",
        ],
    );
}

/// A part-select base no vector can reach, on a member of a struct held in an
/// array: every bit reads x at the width of the select, and a store is lost.
#[test]
fn a_far_base_on_a_struct_member_selects_nothing() {
    check(
        "struct_member_far",
        "typedef struct packed { logic [3:0][7:0] p; logic [1:4][4:0] g; logic [0:23] f; } st;
         logic signed [63:0] i; st m [0:1]; reg [23:0] r; wire [15:0] w = m[1].p[i -: 2];
         wire [9:0] v = m[1].g[i +: 2]; wire [2:0] b = m[1].f[i +: 3];
         always @(posedge clk) begin r = m[1].p[i -: 3]; m[1].f[i +: 3] = 3'b000; end",
        r#"u.m[0] = '1; u.m[1] = '1;
           u.i = 64'h7fff_ffff_ffff_fffd; TICK
           $display("R:%b %b %b %b %h", u.r, u.w, u.v, u.b, u.m[1].f);
           u.i = 64'h8000_0000_0000_0001; TICK
           $display("R:%b %b %b %b %h", u.r, u.w, u.v, u.b, u.m[1].f);
           u.i = 2; TICK $display("R:%b %b %b %b %h", u.r, u.w, u.v, u.b, u.m[1].f);"#,
        &[
            "xxxxxxxxxxxxxxxxxxxxxxxx xxxxxxxxxxxxxxxx xxxxxxxxxx xxx ffffff",
            "xxxxxxxxxxxxxxxxxxxxxxxx xxxxxxxxxxxxxxxx xxxxxxxxxx xxx ffffff",
            "111111111111111111111111 1111111111111111 1111111111 000 c7ffff",
        ],
    );
}
