// The design of the indexed-lookup probe: every shape probe.c asks about.
module top;
    reg [7:0] mem [0:3];
    reg [1:0] grid [1:2][0:3];
    reg flags [3:0];
    reg cells [0:1][1:0];
    reg [7:0] mixed [-2:2];
    reg [7:0] bus;
    reg [0:7] asc;
    reg signed [-2:2] neg;
    reg [3:0][7:0] packed2;
    reg scalar;
    int words [0:1];
    wire [7:0] wbus;
    wire [7:4] wmem [1:0];
    assign wbus = bus;
    assign wmem[0] = bus[3:0];
    assign wmem[1] = bus[7:4];

    initial begin
        bus = 8'h00;
        mem[3] = 8'h00;
        #1;
        bus = 8'ha4;
        mem[3] = 8'h5a;
        #1;
        $finish;
    end
endmodule
