//! IEEE 1800-2023 §10.7 and §11.8.3: an assignment to a wider target extends a
//! signed value by its top bit, x included. A constant expression that folds
//! to x and is then made signed kept only its own x bits; the rest read 0.
use crate::select_bounds::check;

#[test]
fn a_signed_constant_x_extends_as_x() {
    check(
        "signed_x",
        "reg signed [3:0] n, a, e, b, t, dl; reg [7:0] part; reg signed [99:0] wide; reg [3:0] m[0:1];
         wire signed [3:0] c; assign c = $signed(!8'hzz);
         always @(posedge clk) n <= $signed(!8'hzz);
         always @(posedge clk) a <= $signed(&8'hzz);
         always @(posedge clk) e <= $signed(8'hzz == 8'd1);
         always @(posedge clk) b = $signed(!8'hzz);
         always @(posedge clk) dl <= #1 $signed(!8'hzz);
         always @(posedge clk) part[5:2] <= $signed(!8'hzz);
         always @(posedge clk) wide <= $signed(!8'hzz);
         always @(posedge clk) m[1] <= $signed(!8'hzz);
         always @(posedge clk) begin : copy reg signed s; s = !8'hzz; t <= s; end",
        r#"u.n = 0; u.a = 0; u.e = 0; u.b = 0; u.t = 0; u.dl = 0; u.part = 0; u.wide = 0; u.m[1] = 0; TICK
           $display("R:%b %b %b %b %b", u.n, u.a, u.e, u.b, u.c);
           $display("R:%b %b %b %b", u.t, u.dl, u.part, u.m[1]);
           $display("R:%b", u.wide === 'x);"#,
        &["xxxx xxxx xxxx xxxx xxxx", "xxxx xxxx 00xxxx00 xxxx", "1"],
    );
}

#[test]
fn an_unsigned_constant_x_extends_with_zeros() {
    check(
        "unsigned_x",
        "reg signed [3:0] n, u2, one; reg signed s1;
         always @(posedge clk) n <= !8'hzz;
         always @(posedge clk) u2 <= $unsigned($signed(!8'hzz));
         always @(posedge clk) one <= $signed({1'b0, !8'hzz});
         always @(posedge clk) s1 <= $signed(!8'hzz);",
        r#"u.n = 0; u.u2 = 0; u.one = 0; u.s1 = 0; TICK
           $display("R:%b %b %b %b", u.n, u.u2, u.one, u.s1);"#,
        &["000x 000x 000x x"],
    );
}
