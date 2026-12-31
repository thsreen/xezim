// IEEE 1800-2023 §7.4.1, §7.4.6, §11.5.1: an indexed part-select of a packed
// array stores whole elements, and only those that exist, in a class member,
// a task local and a module variable alike.
module tb;
  class C;
    bit [5:0][3:0] m;
    reg [2:9][3:0] a;
    reg [7:0] v;
  endclass
  C c = new;
  reg [5:0][3:0] g;
  reg [2:9][3:0] h;
  int errors = 0;

  task automatic run(input int k, input [23:0] down, input [23:0] up, input [31:0] asc);
    reg [5:0][3:0] l;
    reg [2:9][3:0] b;
    l = 0; l[k -: 3] = 12'habc;
    c.m = 0; c.m[k -: 3] = 12'habc;
    g = 0; g[k -: 3] = 12'habc;
    if (l !== down || c.m !== down || g !== down) begin
      errors++; $display("FAIL down %0d: %h %h %h, expected %h", k, l, c.m, g, down);
    end
    l = 0; l[k +: 3] = 12'habc;
    c.m = 0; c.m[k +: 3] = 12'habc;
    g = 0; g[k +: 3] = 12'habc;
    if (l !== up || c.m !== up || g !== up) begin
      errors++; $display("FAIL up %0d: %h %h %h, expected %h", k, l, c.m, g, up);
    end
    b = 0; b[k + 2 +: 3] = 12'habc;
    c.a = 0; c.a[k + 2 +: 3] = 12'habc;
    h = 0; h[k + 2 +: 3] = 12'habc;
    if (b !== asc || c.a !== asc || h !== asc) begin
      errors++; $display("FAIL ascending %0d: %h %h %h, expected %h", k, b, c.a, h, asc);
    end
  endtask

  initial begin
    run(3, 24'h00abc0, 24'habc000, 32'h000abc00);
    run(1, 24'h0000ab, 24'h00abc0, 32'h0abc0000);
    run(-1, 24'h000000, 24'h0000ab, 32'hbc000000);
    run(-3, 24'h000000, 24'h000000, 32'h00000000);
    run(5, 24'habc000, 24'hc00000, 32'h00000abc);
    run(7, 24'hc00000, 24'h000000, 32'h0000000a);
    c.v = 0; c.v[4 +: 3] = 8'hff;
    if (c.v !== 8'h70) begin errors++; $display("FAIL vector %b", c.v); end
    if (errors == 0) $display("TEST_PASS"); else $display("TEST_FAIL");
  end
endmodule
