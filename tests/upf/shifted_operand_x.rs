//! IEEE 1800-2023 §11.4.3 and §11.6.1: a sum is x when any bit of an operand
//! is, also a bit above the target. A shift in the sum is computed at the
//! width of the whole expression, but its result was cut to the target's
//! width before the addition, so an x shifted above it was lost.
use crate::select_bounds::check;

#[test]
fn an_x_shifted_above_the_target_makes_the_sum_x() {
    check(
        "shifted_x",
        "reg [31:0] r; reg s; reg [3:0] v; reg signed [31:0] rs; reg signed [1:0] ss;
         reg [3:0] a, b, c, d, e, f; reg one; reg [7:0] part; reg [3:0] m[0:1];
         always @(posedge clk) begin
           one <= r + (s << v); a <= r + (s << v); b <= (s << v) - r; c <= r * (s << v);
           d <= rs + (ss <<< v); e <= (s + (s << v)) & r; f <= r + (s ? r : (s << v));
           part[4:4] <= r + (s << v); m[1] = r + (s << 4);
         end",
        r#"u.part = 0; u.r = 7; u.rs = 7; u.s = 'x; u.ss = 'x; u.v = 4; TICK
           $display("R:%b %b %b %b %b %b %b", u.one, u.a, u.b, u.c, u.d, u.e, u.f);
           $display("R:%b %b", u.part, u.m[1]);
           u.s = 1; u.ss = -1; u.v = 1; TICK
           $display("R:%b %b %b %b %b %b %b", u.one, u.a, u.b, u.c, u.d, u.e, u.f);
           $display("R:%b %b", u.part, u.m[1]);"#,
        &[
            "x xxxx xxxx xxxx xxxx 0xxx xxxx",
            "000x0000 xxxx",
            "1 1001 1011 1110 0101 0011 1110",
            "00010000 0111",
        ],
    );
}

#[test]
fn an_x_shifted_out_of_the_expression_is_gone() {
    check(
        "shifted_out",
        "reg [7:0] r; reg s; reg [3:0] v, a, b; reg [31:0] w;
         always @(posedge clk) begin a <= r + (s << v); b <= w[3:0] & (s << v); end",
        r#"u.r = 7; u.w = '1; u.s = 'x; u.v = 8; TICK
           $display("R:%b %b", u.a, u.b);
           u.v = 7; TICK $display("R:%b %b", u.a, u.b);"#,
        &["0111 0000", "xxxx 0000"],
    );
}
