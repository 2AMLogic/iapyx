"""The first bench of docs/vpi.md: clock, timer, edges, value get and set, ReadOnly."""

import cocotb
from cocotb.clock import Clock
from cocotb.triggers import ReadOnly, RisingEdge, Timer


@cocotb.test()
async def first_bench(dut):
    clock = Clock(dut.clk, 10, unit="ns")
    cocotb.start_soon(clock.start())

    dut.rst_n.value = 0
    dut.data_in.value = 0
    await Timer(25, "ns")
    dut.rst_n.value = 1

    for i in range(4):
        await RisingEdge(dut.clk)
        dut.data_in.value = i

    await RisingEdge(dut.clk)
    await Timer(1, "ns")
    assert dut.data_out.value == 4

    await ReadOnly()
    assert dut.data_out.value == 4
