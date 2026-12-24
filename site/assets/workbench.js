/* iapyx.2amlogic.com interactive SystemVerilog & Verilog-2005 front-end workbench.
 * Drives iapyx_wasm.wasm inside workbench-worker.js using JSON on stdin -> JSON on stdout
 * and renders live elaborated instance trees, 4-state iapyx-value Vec4 parameter tables,
 * lowered ports/signals/processes, clickable file:line:col diagnostics, and lossless CST views.
 */
"use strict";

const PRESETS = {
  gen_datapath: {
    id: "gen_datapath",
    language: "systemverilog",
    stopAfter: "elaboration",
    top: "",
    defines: "LANES=4 PIPE_OUTPUT=1",
    activeFile: "datapath.sv",
    files: [
      {
        name: "datapath_macros.svh",
        content: `// datapath_macros.svh — included virtual header (-D overrides LANES / PIPE_OUTPUT)
\`ifndef DATAPATH_MACROS_SVH
\`define DATAPATH_MACROS_SVH

\`ifndef LANES
  \`define LANES 4
\`endif

\`ifndef PIPE_OUTPUT
  \`define PIPE_OUTPUT 1
\`endif

\`define SAT_MAX(w) ((1 << ((w) - 1)) - 1)

\`endif
`
      },
      {
        name: "datapath.sv",
        content: `\`include "datapath_macros.svh"

module mac_lane #(
  parameter int DATA_W = 16,
  parameter int ACC_W  = 18,
  parameter int LANE_ID = 0,
  // 4-state parameter demonstrating iapyx-value Vec4 dual bit-planes (0, 1, x, z)
  parameter logic [7:0] PROBE_MASK = 8'b1010_xz01
) (
  input  logic                     clk,
  input  logic                     rst_n,
  input  logic signed [DATA_W-1:0] sample_i,
  input  logic signed [DATA_W-1:0] weight_i,
  output logic signed [ACC_W-1:0]  lane_sum_o
);
  localparam int COEFF_BIAS = (LANE_ID + 1) * 3;
  logic signed [ACC_W-1:0] prod_q;

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n)
      prod_q <= '0;
    else
      prod_q <= (sample_i * weight_i) + COEFF_BIAS;
  end

  assign lane_sum_o = prod_q;
endmodule

module datapath_top #(
  parameter int LANES    = \`LANES,
  parameter int DATA_W   = 16,
  parameter bit PIPE_REG = \`PIPE_OUTPUT
) (
  input  logic                                    clk,
  input  logic                                    rst_n,
  input  logic signed [LANES*DATA_W-1:0]          samples_flat_i,
  input  logic signed [DATA_W-1:0]                shared_weight_i,
  output logic signed [DATA_W+clog2_safe(LANES)-1:0] total_o
);
  // Constant function evaluated at elaboration time by iapyx::typing
  function automatic int clog2_safe(input int depth);
    int v;
    int bits;
    begin
      v = (depth <= 1) ? 1 : (depth - 1);
      bits = 0;
      while (v > 0) begin
        bits = bits + 1;
        v = v >> 1;
      end
      return (depth <= 1) ? 1 : bits;
    end
  endfunction

  localparam int GUARD_BITS = clog2_safe(LANES);
  localparam int ACC_W      = DATA_W + GUARD_BITS;
  localparam int SAT_LIMIT  = \`SAT_MAX(DATA_W);

  logic signed [ACC_W-1:0] lane_sums [0:LANES-1];
  logic signed [ACC_W-1:0] tree_acc;

  // Try changing -D LANES=8 above to watch 8 mac_lane scopes elaborate live
  for (genvar g = 0; g < LANES; g = g + 1) begin : lane
    mac_lane #(
      .DATA_W(DATA_W),
      .ACC_W(ACC_W),
      .LANE_ID(g)
    ) u_lane (
      .clk(clk),
      .rst_n(rst_n),
      .sample_i(samples_flat_i[g*DATA_W +: DATA_W]),
      .weight_i(shared_weight_i),
      .lane_sum_o(lane_sums[g])
    );
  end

  always_comb begin
    tree_acc = '0;
    for (int i = 0; i < LANES; i = i + 1) begin
      tree_acc = tree_acc + lane_sums[i];
    end
  end

  if (PIPE_REG) begin : gen_out_reg
    logic signed [ACC_W-1:0] out_q;
    always_ff @(posedge clk or negedge rst_n) begin
      if (!rst_n)
        out_q <= '0;
      else
        out_q <= tree_acc;
    end
    assign total_o = out_q;
  end else begin : gen_comb_bypass
    assign total_o = tree_acc;
  end
endmodule
`
      }
    ]
  },

  sv_pkg_pipeline: {
    id: "sv_pkg_pipeline",
    language: "systemverilog",
    stopAfter: "elaboration",
    top: "",
    defines: "",
    activeFile: "pipe_pkg.sv",
    files: [
      {
        name: "pipe_pkg.sv",
        content: `// IEEE 1800 package + typedef enum + typedef struct packed
// Parsed by iapyx-syntax & resolved by iapyx::names (see Packages & Types tab);
// iapyx::elab honestly reports exit 3 UNSUPPORTED on [packages] while lowering
// the 3-stage pipeline hierarchy in pipeline_top.sv around it.
package pipe_pkg;
  parameter int DATA_W = 16;

  typedef enum logic [1:0] {
    OP_NOP = 2'b00,
    OP_ADD = 2'b01,
    OP_XOR = 2'b10,
    OP_SUB = 2'b11
  } alu_op_e;

  typedef struct packed {
    logic              valid;
    alu_op_e           op;
    logic [DATA_W-1:0] lhs;
    logic [DATA_W-1:0] rhs;
  } issue_pkt_t;
endpackage
`
      },
      {
        name: "pipeline_top.sv",
        content: `module decode_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [1:0]   op_i,
  input  logic [W-1:0] a_i,
  input  logic [W-1:0] b_i,
  output logic         valid_o,
  output logic [1:0]   op_o,
  output logic [W-1:0] a_o,
  output logic [W-1:0] b_o
);
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      valid_o <= 1'b0;
      op_o    <= 2'b00;
      a_o     <= '0;
      b_o     <= '0;
    end else begin
      valid_o <= valid_i;
      op_o    <= op_i;
      a_o     <= a_i;
      b_o     <= b_i;
    end
  end
endmodule

module execute_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [1:0]   op_i,
  input  logic [W-1:0] a_i,
  input  logic [W-1:0] b_i,
  output logic         valid_o,
  output logic [W-1:0] result_o
);
  logic [W-1:0] alu_y;
  always_comb begin
    case (op_i)
      2'b01:   alu_y = a_i + b_i;
      2'b10:   alu_y = a_i ^ b_i;
      2'b11:   alu_y = a_i - b_i;
      default: alu_y = a_i;
    endcase
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      valid_o  <= 1'b0;
      result_o <= '0;
    end else begin
      valid_o  <= valid_i;
      result_o <= alu_y;
    end
  end
endmodule

module writeback_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [W-1:0] result_i,
  output logic         retire_valid_o,
  output logic [W-1:0] retire_data_o
);
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      retire_valid_o <= 1'b0;
      retire_data_o  <= '0;
    end else begin
      retire_valid_o <= valid_i;
      retire_data_o  <= result_i;
    end
  end
endmodule

module pipeline_top #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         issue_valid_i,
  input  logic [1:0]   issue_op_i,
  input  logic [W-1:0] issue_a_i,
  input  logic [W-1:0] issue_b_i,
  output logic         retire_valid_o,
  output logic [W-1:0] retire_data_o
);
  import pipe_pkg::*;

  issue_pkt_t   issue_monitor;
  logic         d_valid, x_valid;
  logic [1:0]   d_op;
  logic [W-1:0] d_a, d_b, x_res;

  decode_stage #(.W(W)) u_decode (
    .clk(clk), .rst_n(rst_n),
    .valid_i(issue_valid_i), .op_i(issue_op_i), .a_i(issue_a_i), .b_i(issue_b_i),
    .valid_o(d_valid), .op_o(d_op), .a_o(d_a), .b_o(d_b)
  );

  execute_stage #(.W(W)) u_execute (
    .clk(clk), .rst_n(rst_n),
    .valid_i(d_valid), .op_i(d_op), .a_i(d_a), .b_i(d_b),
    .valid_o(x_valid), .result_o(x_res)
  );

  writeback_stage #(.W(W)) u_writeback (
    .clk(clk), .rst_n(rst_n),
    .valid_i(x_valid), .result_i(x_res),
    .retire_valid_o(retire_valid_o), .retire_data_o(retire_data_o)
  );
endmodule
`
      }
    ]
  },

  v2005_defparam: {
    id: "v2005_defparam",
    language: "verilog2005",
    stopAfter: "elaboration",
    top: "",
    defines: "",
    activeFile: "legacy_filter.v",
    files: [
      {
        name: "legacy_filter.v",
        content: `\`timescale 1ns/1ps
// IEEE 1364-2005 (--verilog) non-ANSI headers, defparam overrides,
// hierarchical cross-instance probes, and built-in gate primitives.
// Note: 'priority' is a legal net identifier in Verilog-2005 (reserved in IEEE 1800)!

module tap_stage (clk, rst, din, dout);
  parameter WIDTH = 8;
  parameter GAIN  = 1;

  input                  clk;
  input                  rst;
  input      [WIDTH-1:0] din;
  output     [WIDTH-1:0] dout;

  reg  [WIDTH-1:0] acc;
  wire [WIDTH-1:0] priority;

  assign priority = din * GAIN;

  always @(posedge clk) begin
    if (rst)
      acc <= 0;
    else
      acc <= acc + priority;
  end

  assign dout = acc;
endmodule

module legacy_filter_top (clk, rst, sample_in, filtered_out, tap0_probe, parity_xor_o);
  input         clk;
  input         rst;
  input  [11:0] sample_in;
  output [11:0] filtered_out;
  output [11:0] tap0_probe;
  output        parity_xor_o;

  wire [11:0] mid_bus;

  // Hierarchical defparam overrides re-dimension child ports & registers to 12 bits
  defparam u_stage0.WIDTH = 12;
  defparam u_stage0.GAIN  = 3;
  defparam u_stage1.WIDTH = 12;
  defparam u_stage1.GAIN  = 5;

  tap_stage u_stage0 (
    .clk(clk),
    .rst(rst),
    .din(sample_in),
    .dout(mid_bus)
  );

  tap_stage u_stage1 (
    .clk(clk),
    .rst(rst),
    .din(mid_bus),
    .dout(filtered_out)
  );

  // Hierarchical object resolution + IEEE 1364 gate primitive
  assign tap0_probe = u_stage0.acc;
  xor u_parity_gate (parity_xor_o, u_stage0.acc[0], u_stage1.acc[0]);
endmodule
`
      }
    ]
  },

  diag_mismatch: {
    id: "diag_mismatch",
    language: "systemverilog",
    stopAfter: "elaboration",
    top: "",
    defines: "",
    activeFile: "diagnostic_showcase.sv",
    files: [
      {
        name: "diagnostic_showcase.sv",
        content: `\`define BIND_TAP(dst, src) assign dst = src

module byte_lane (
  input  logic       clk,
  input  logic [7:0] din,
  output logic [7:0] dout
);
  always_ff @(posedge clk) dout <= din;
endmodule

module diagnostic_showcase (
  input  logic        clk,
  input  logic [31:0] wide_in,
  output logic [19:0] bad_narrow_out
);
  logic [7:0] history_ring [0:3];
  logic [7:0] tap_mirror;

  // Error 1: 4-element instance array port 'dout' expects 8 (broadcast) or 32 (4*8) bits; got 20
  // Error 2: Unknown named port '.nonexistent_en' on byte_lane
  byte_lane u_lanes [3:0] (
    .clk(clk),
    .din(wide_in),
    .dout(bad_narrow_out),
    .nonexistent_en(1'b1)
  );

  // Error 3: Assignment incompatibility — 8-bit packed vector assigned to unpacked array [0:3]
  always_ff @(posedge clk) begin
    history_ring <= wide_in[7:0];
  end

  // Error 4: Undeclared RHS identifier inside macro expansion (with macro trace notes)
  \`BIND_TAP(tap_mirror, missing_bus_sig);
endmodule
`
      }
    ]
  }
};

const LINE_HEIGHT_PX = 20;
const EDITOR_PAD_TOP_PX = 10;

const state = {
  presetId: "gen_datapath",
  language: "systemverilog",
  stopAfter: "elaboration",
  top: "",
  definesText: "LANES=4 PIPE_OUTPUT=1",
  files: [],
  activeFileIndex: 0,
  outputView: "hierarchy",
  subtable: "params",
  selectedInstanceId: null, // null => All Instances
  collapsedInstances: new Set(),
  highlightedLoc: null, // { file, line, column, message, severity }
  lastResponse: null,
  lastWallMs: 0,
  wasmBytes: 0,
  reqCounter: 0,
  latestReqId: 0
};

const dom = {};
let worker = null;
let debounceTimer = null;

function cacheDom() {
  dom.engineStatus = document.getElementById("engine-status");
  dom.statusText = document.getElementById("status-text");
  dom.statusMeta = document.getElementById("status-meta");
  dom.wasmSizeReadout = document.getElementById("wasm-size-readout");
  dom.activePresetBadge = document.getElementById("active-preset-badge");
  dom.cliEquivReadout = document.getElementById("cli-equiv-readout");
  dom.presetGrid = document.getElementById("preset-grid");
  dom.langToggle = document.getElementById("lang-toggle");
  dom.stageToggle = document.getElementById("stage-toggle");
  dom.topInput = document.getElementById("top-input");
  dom.topCandidates = document.getElementById("top-candidates");
  dom.definesInput = document.getElementById("defines-input");
  dom.resetPresetBtn = document.getElementById("reset-preset-btn");
  dom.elaborateBtn = document.getElementById("elaborate-btn");
  dom.errorBanner = document.getElementById("error-banner");

  dom.kpiExitCard = document.getElementById("kpi-exit-card");
  dom.kpiStatus = document.getElementById("kpi-status");
  dom.kpiStatusSub = document.getElementById("kpi-status-sub");
  dom.kpiInstances = document.getElementById("kpi-instances");
  dom.kpiInstancesSub = document.getElementById("kpi-instances-sub");
  dom.kpiParams = document.getElementById("kpi-params");
  dom.kpiParamsSub = document.getElementById("kpi-params-sub");
  dom.kpiPortsSigs = document.getElementById("kpi-ports-sigs");
  dom.kpiPortsSigsSub = document.getElementById("kpi-ports-sigs-sub");
  dom.kpiProcesses = document.getElementById("kpi-processes");
  dom.kpiProcessesSub = document.getElementById("kpi-processes-sub");
  dom.kpiCst = document.getElementById("kpi-cst");
  dom.kpiCstSub = document.getElementById("kpi-cst-sub");

  dom.fileTabs = document.getElementById("file-tabs");
  dom.showAddFileBtn = document.getElementById("show-add-file-btn");
  dom.deleteFileBtn = document.getElementById("delete-file-btn");
  dom.addFileBar = document.getElementById("add-file-bar");
  dom.newFileName = document.getElementById("new-file-name");
  dom.confirmAddFileBtn = document.getElementById("confirm-add-file-btn");
  dom.cancelAddFileBtn = document.getElementById("cancel-add-file-btn");

  dom.editorJumpBanner = document.getElementById("editor-jump-banner");
  dom.editorJumpText = document.getElementById("editor-jump-text");
  dom.clearJumpBtn = document.getElementById("clear-jump-btn");
  dom.lineGutter = document.getElementById("line-gutter");
  dom.editorLineHighlight = document.getElementById("editor-line-highlight");
  dom.sourceEditor = document.getElementById("source-editor");
  dom.editorCursorInfo = document.getElementById("editor-cursor-info");

  dom.outputTabs = document.getElementById("output-tabs");
  dom.diagTabCount = document.getElementById("diag-tab-count");
  dom.copyJsonBtn = document.getElementById("copy-json-btn");

  dom.viewHierarchy = document.getElementById("view-hierarchy");
  dom.viewDiagnostics = document.getElementById("view-diagnostics");
  dom.viewPreproc = document.getElementById("view-preproc");

  dom.treeScopeSummary = document.getElementById("tree-scope-summary");
  dom.selectAllInstBtn = document.getElementById("select-all-inst-btn");
  dom.expandAllBtn = document.getElementById("expand-all-btn");
  dom.collapseAllBtn = document.getElementById("collapse-all-btn");
  dom.hierarchyTree = document.getElementById("hierarchy-tree");

  dom.activeInstanceFilter = document.getElementById("active-instance-filter");
  dom.subtableCaption = document.getElementById("subtable-caption");
  dom.countParams = document.getElementById("count-params");
  dom.countPorts = document.getElementById("count-ports");
  dom.countSignals = document.getElementById("count-signals");
  dom.countProcesses = document.getElementById("count-processes");
  dom.countNames = document.getElementById("count-names");

  dom.subtableParams = document.getElementById("subtable-params");
  dom.subtablePorts = document.getElementById("subtable-ports");
  dom.subtableSignals = document.getElementById("subtable-signals");
  dom.subtableProcesses = document.getElementById("subtable-processes");
  dom.subtableNames = document.getElementById("subtable-names");

  dom.paramsTbody = document.getElementById("params-tbody");
  dom.portsTbody = document.getElementById("ports-tbody");
  dom.signalsTbody = document.getElementById("signals-tbody");
  dom.processesTbody = document.getElementById("processes-tbody");
  dom.namesOverviewBar = document.getElementById("names-overview-bar");
  dom.namesTbody = document.getElementById("names-tbody");

  dom.diagExitBanner = document.getElementById("diag-exit-banner");
  dom.diagnosticsList = document.getElementById("diagnostics-list");

  dom.preprocStats = document.getElementById("preproc-stats");
  dom.copyPreprocBtn = document.getElementById("copy-preproc-btn");
  dom.activeMacrosBar = document.getElementById("active-macros-bar");
  dom.preprocCode = document.getElementById("preproc-code");
  dom.cstRoundtripBadge = document.getElementById("cst-roundtrip-badge");
  dom.cstStats = document.getElementById("cst-stats");
  dom.cstOutlineTbody = document.getElementById("cst-outline-tbody");
  dom.cstHistograms = document.getElementById("cst-histograms");
}

function escapeHtml(str) {
  return String(str == null ? "" : str)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  return `${(bytes / 1024).toFixed(1)} KiB`;
}

function loadPreset(presetId) {
  const preset = PRESETS[presetId] || PRESETS.gen_datapath;
  state.presetId = preset.id;
  state.language = preset.language;
  state.stopAfter = preset.stopAfter;
  state.top = preset.top;
  state.definesText = preset.defines;
  state.files = preset.files.map((f) => ({ name: f.name, content: f.content }));
  const activeIdx = state.files.findIndex((f) => f.name === preset.activeFile);
  state.activeFileIndex = activeIdx >= 0 ? activeIdx : 0;
  state.selectedInstanceId = null;
  state.collapsedInstances.clear();
  state.highlightedLoc = null;

  // Auto-switch to diagnostics view on the intentional error preset, otherwise hierarchy
  if (preset.id === "diag_mismatch") {
    setOutputView("diagnostics");
  } else {
    setOutputView("hierarchy");
  }

  syncControlsFromState();
  renderFileTabs();
  loadActiveFileIntoEditor();
  triggerAnalyze();
}

function syncControlsFromState() {
  dom.activePresetBadge.textContent = `preset: ${state.presetId}`;
  for (const btn of dom.presetGrid.querySelectorAll(".preset-btn")) {
    btn.classList.toggle("active", btn.dataset.preset === state.presetId);
  }
  for (const btn of dom.langToggle.querySelectorAll(".seg-btn")) {
    btn.classList.toggle("active", btn.dataset.lang === state.language);
  }
  for (const btn of dom.stageToggle.querySelectorAll(".seg-btn")) {
    btn.classList.toggle("active", btn.dataset.stage === state.stopAfter);
  }
  dom.topInput.value = state.top;
  dom.definesInput.value = state.definesText;
  updateCliReadout();
}

function parseDefinesList(raw) {
  return String(raw || "")
    .split(/\s+/)
    .map((s) => s.trim())
    .filter(Boolean)
    .map((tok) => (tok.startsWith("-D") ? tok.slice(2) : tok))
    .filter(Boolean);
}

function updateCliReadout() {
  const parts = ["iapyx"];
  if (state.language === "verilog2005") parts.push("--verilog");
  if (state.stopAfter !== "elaboration") parts.push(`--stop-after ${state.stopAfter}`);
  if (state.top.trim()) parts.push(`--top ${state.top.trim()}`);
  for (const d of parseDefinesList(state.definesText)) {
    parts.push(`-D${d}`);
  }
  const rootFiles = state.files
    .map((f) => f.name)
    .filter((n) => !/\.(svh|vh|inc)$/i.test(n));
  const shownFiles = rootFiles.length > 0 ? rootFiles : state.files.map((f) => f.name);
  parts.push(...shownFiles);
  dom.cliEquivReadout.textContent = parts.join(" ");
  dom.cliEquivReadout.title = parts.join(" ");
}

function currentFile() {
  return state.files[state.activeFileIndex] || state.files[0];
}

function saveEditorToActiveFile() {
  const f = currentFile();
  if (f) {
    f.content = dom.sourceEditor.value;
  }
}

function loadActiveFileIntoEditor() {
  const f = currentFile();
  dom.sourceEditor.value = f ? f.content : "";
  dom.deleteFileBtn.hidden = state.files.length <= 1;
  renderGutter();
  updateHighlightOverlay();
  updateCursorInfo();
}

function diagnosticsForFile(fileName) {
  if (!state.lastResponse || !Array.isArray(state.lastResponse.diagnostics)) {
    return [];
  }
  return state.lastResponse.diagnostics.filter((d) => d.file === fileName);
}

function renderFileTabs() {
  dom.fileTabs.innerHTML = "";
  state.files.forEach((file, idx) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `tab-btn${idx === state.activeFileIndex ? " active" : ""}`;
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", idx === state.activeFileIndex ? "true" : "false");

    const nameSpan = document.createElement("span");
    nameSpan.textContent = file.name;
    btn.appendChild(nameSpan);

    const fileDiags = diagnosticsForFile(file.name);
    const hasHardErr = fileDiags.some((d) => d.severity === "error" && d.code !== "unsupported");
    const hasUnsup = fileDiags.some((d) => d.code === "unsupported");
    if (hasHardErr || hasUnsup) {
      const dot = document.createElement("span");
      dot.className = hasHardErr ? "file-err-dot" : "file-unsup-dot";
      dot.title = `${fileDiags.length} diagnostic(s) in ${file.name}`;
      btn.appendChild(dot);
    }

    btn.addEventListener("click", () => {
      if (state.activeFileIndex === idx) return;
      saveEditorToActiveFile();
      state.activeFileIndex = idx;
      renderFileTabs();
      loadActiveFileIntoEditor();
    });
    dom.fileTabs.appendChild(btn);
  });
  dom.deleteFileBtn.hidden = state.files.length <= 1;
}

function renderGutter() {
  const f = currentFile();
  const text = dom.sourceEditor.value || "";
  const lineCount = Math.max(1, text.split("\n").length);
  const fileDiags = f ? diagnosticsForFile(f.name) : [];
  const lineMap = new Map();
  for (const d of fileDiags) {
    if (!d.line) continue;
    const prev = lineMap.get(d.line);
    const kind = d.code === "unsupported" ? "unsup" : d.severity === "error" ? "err" : "warn";
    if (!prev || kind === "err") {
      lineMap.set(d.line, { kind, message: d.message });
    }
  }

  const jumpLine =
    state.highlightedLoc && f && state.highlightedLoc.file === f.name
      ? state.highlightedLoc.line
      : null;

  const frag = document.createDocumentFragment();
  for (let ln = 1; ln <= lineCount; ln++) {
    const div = document.createElement("div");
    let cls = "gutter-line";
    const info = lineMap.get(ln);
    if (info) {
      cls += info.kind === "err" ? " diag-err" : " diag-unsup";
      div.title = info.message;
    }
    if (jumpLine === ln) {
      cls += " jump-active";
    }
    div.className = cls;
    div.textContent = String(ln);
    div.addEventListener("click", () => {
      if (f) {
        jumpToLocation(f.name, ln, 1, info ? info.message : `Pinned ${f.name}:${ln}`, info && info.kind === "err" ? "error" : "info");
      }
    });
    frag.appendChild(div);
  }
  dom.lineGutter.innerHTML = "";
  dom.lineGutter.appendChild(frag);
  dom.lineGutter.scrollTop = dom.sourceEditor.scrollTop;
}

function updateHighlightOverlay() {
  const f = currentFile();
  const loc = state.highlightedLoc;
  if (!loc || !f || loc.file !== f.name || !loc.line) {
    dom.editorLineHighlight.hidden = true;
    if (!loc) {
      dom.editorJumpBanner.hidden = true;
    }
    return;
  }
  const topPx = EDITOR_PAD_TOP_PX + (loc.line - 1) * LINE_HEIGHT_PX - dom.sourceEditor.scrollTop;
  dom.editorLineHighlight.style.top = `${topPx}px`;
  dom.editorLineHighlight.dataset.severity = loc.severity === "error" ? "error" : "info";
  dom.editorLineHighlight.hidden = false;

  dom.editorJumpBanner.dataset.severity = loc.severity === "error" ? "error" : "info";
  const colSuffix = loc.column ? `:${loc.column}` : "";
  dom.editorJumpText.textContent = `${loc.file}:${loc.line}${colSuffix}${loc.message ? " — " + loc.message : ""}`;
  dom.editorJumpBanner.hidden = false;
}

function jumpToLocation(fileName, line, column, message, severity) {
  if (!fileName) return;
  saveEditorToActiveFile();
  const targetIdx = state.files.findIndex((f) => f.name === fileName);
  if (targetIdx >= 0 && targetIdx !== state.activeFileIndex) {
    state.activeFileIndex = targetIdx;
    renderFileTabs();
    loadActiveFileIntoEditor();
  }

  const ln = Math.max(1, Number(line) || 1);
  const col = Math.max(1, Number(column) || 1);
  state.highlightedLoc = {
    file: fileName,
    line: ln,
    column: col,
    message: message || "",
    severity: severity || "info"
  };

  // Compute exact character offset in textarea for (ln, col)
  const lines = dom.sourceEditor.value.split("\n");
  let offset = 0;
  for (let i = 0; i < Math.min(ln - 1, lines.length); i++) {
    offset += lines[i].length + 1;
  }
  const lineLen = lines[ln - 1] ? lines[ln - 1].length : 0;
  const caretPos = offset + Math.min(col - 1, lineLen);

  const targetScroll = Math.max(0, (ln - 5) * LINE_HEIGHT_PX);
  dom.sourceEditor.scrollTop = targetScroll;
  dom.lineGutter.scrollTop = targetScroll;
  dom.sourceEditor.focus();
  dom.sourceEditor.setSelectionRange(caretPos, offset + lineLen);

  renderGutter();
  updateHighlightOverlay();
  updateCursorInfo();
}

function updateCursorInfo() {
  const pos = dom.sourceEditor.selectionStart || 0;
  const prefix = dom.sourceEditor.value.slice(0, pos);
  const parts = prefix.split("\n");
  const ln = parts.length;
  const col = parts[parts.length - 1].length + 1;
  const f = currentFile();
  dom.editorCursorInfo.textContent = `${f ? f.name : "buffer"} · Ln ${ln}, Col ${col}`;
}

function makeLocButtonHtml(file, line, column, message, severity) {
  if (!file || !line) {
    return `<span class="muted-note">&lt;design&gt;</span>`;
  }
  const colPart = column ? `:${column}` : "";
  const label = `${file}:${line}${colPart}`;
  return `<button type="button" class="loc-link" data-jump-file="${escapeHtml(file)}" data-jump-line="${line}" data-jump-col="${column || 1}" data-jump-msg="${escapeHtml(message || "")}" data-jump-sev="${escapeHtml(severity || "info")}">${escapeHtml(label)}</button>`;
}

function setOutputView(viewName) {
  state.outputView = viewName;
  for (const btn of dom.outputTabs.querySelectorAll(".tab-btn")) {
    const active = btn.dataset.view === viewName;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  }
  dom.viewHierarchy.hidden = viewName !== "hierarchy";
  dom.viewDiagnostics.hidden = viewName !== "diagnostics";
  dom.viewPreproc.hidden = viewName !== "preproc";
}

function setSubtable(subName) {
  state.subtable = subName;
  for (const btn of document.querySelectorAll(".subtab-btn")) {
    btn.classList.toggle("active", btn.dataset.subtable === subName);
  }
  dom.subtableParams.hidden = subName !== "params";
  dom.subtablePorts.hidden = subName !== "ports";
  dom.subtableSignals.hidden = subName !== "signals";
  dom.subtableProcesses.hidden = subName !== "processes";
  dom.subtableNames.hidden = subName !== "names";

  const captions = {
    params: "4-state iapyx-value Vec4 bit/hex evaluation & parameter origins",
    ports: "Lowered formal ports, signedness, dimensions & parent actuals",
    signals: "Lowered nets, variables, implicit wires & unpacked arrays",
    processes: "Scheduled procedural blocks, continuous assignments & gates",
    names: "iapyx::names lexical packages, typedef structs, enums & symbol bindings"
  };
  dom.subtableCaption.textContent = captions[subName] || "";
}

// ---- WASM Worker Communication --------------------------------------------

function initWorker() {
  const workerUrl = new URL("./assets/workbench-worker.js", window.location.href).href;
  const wasmUrl = new URL("./assets/wasm/iapyx_wasm.wasm", window.location.href).href;
  worker = new Worker(workerUrl);

  worker.onmessage = (ev) => {
    const msg = ev.data || {};
    if (msg.type === "ready") {
      state.wasmBytes = msg.wasmBytes || 0;
      dom.engineStatus.dataset.state = "ready";
      dom.statusText.textContent = "WASM READY";
      dom.statusMeta.textContent = formatBytes(state.wasmBytes);
      dom.wasmSizeReadout.textContent = `iapyx_wasm.wasm (${formatBytes(state.wasmBytes)})`;
      return;
    }
    if (msg.type === "result") {
      if (msg.id < state.latestReqId) return;
      state.wasmBytes = msg.wasmBytes || state.wasmBytes;
      state.lastWallMs = msg.wallMs || 0;
      state.lastResponse = msg.response;

      dom.errorBanner.hidden = true;
      dom.engineStatus.dataset.state = "ready";
      dom.statusText.textContent = "WASM READY";
      dom.statusMeta.textContent = `${state.lastWallMs.toFixed(1)} ms · ${formatBytes(state.wasmBytes)}`;
      dom.wasmSizeReadout.textContent = `iapyx_wasm.wasm (${formatBytes(state.wasmBytes)})`;

      renderResponse(msg.response);
      return;
    }
    if (msg.type === "error") {
      if (msg.id && msg.id < state.latestReqId) return;
      dom.engineStatus.dataset.state = "error";
      dom.statusText.textContent = "ENGINE ERROR";
      dom.errorBanner.textContent = msg.error || "Unknown WASM execution failure";
      dom.errorBanner.hidden = false;
    }
  };

  worker.onerror = (err) => {
    dom.engineStatus.dataset.state = "error";
    dom.statusText.textContent = "WORKER ERROR";
    dom.errorBanner.textContent = err && err.message ? err.message : "Failed to start Web Worker";
    dom.errorBanner.hidden = false;
  };

  worker.postMessage({ id: 0, type: "init", wasmUrl });
}

function triggerAnalyze() {
  if (!worker) return;
  saveEditorToActiveFile();
  updateCliReadout();

  const reqId = ++state.reqCounter;
  state.latestReqId = reqId;
  const request = {
    language: state.language,
    top: state.top.trim() || null,
    stop_after: state.stopAfter,
    defines: parseDefinesList(state.definesText),
    files: state.files.map((f) => ({
      name: f.name,
      content: f.content
    }))
  };

  worker.postMessage({ id: reqId, type: "analyze", request });
}

function scheduleAnalyze(delayMs = 160) {
  if (debounceTimer) clearTimeout(debounceTimer);
  debounceTimer = setTimeout(() => {
    triggerAnalyze();
  }, delayMs);
}

// ---- Rendering WASM Response ----------------------------------------------

function formatVec4BitsHtml(bitsStr) {
  if (!bitsStr) return `<span class="muted-note">--</span>`;
  let out = "";
  for (const ch of bitsStr) {
    if (ch === "x" || ch === "X") {
      out += `<span class="bit-x">${ch}</span>`;
    } else if (ch === "z" || ch === "Z") {
      out += `<span class="bit-z">${ch}</span>`;
    } else {
      out += escapeHtml(ch);
    }
  }
  return out;
}

function renderTopCandidates(candidates) {
  dom.topCandidates.innerHTML = "";
  const autoBtn = document.createElement("button");
  autoBtn.type = "button";
  autoBtn.className = `top-chip${!state.top.trim() ? " active" : ""}`;
  autoBtn.textContent = "auto";
  autoBtn.addEventListener("click", () => {
    state.top = "";
    dom.topInput.value = "";
    triggerAnalyze();
  });
  dom.topCandidates.appendChild(autoBtn);

  for (const modName of candidates || []) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = `top-chip${state.top.trim() === modName ? " active" : ""}`;
    chip.textContent = modName;
    chip.addEventListener("click", () => {
      state.top = modName;
      dom.topInput.value = modName;
      triggerAnalyze();
    });
    dom.topCandidates.appendChild(chip);
  }
}

function renderKpis(resp) {
  const code = resp.exit_code;
  const status = resp.status;
  dom.kpiStatus.textContent = `${code} ${status}`;
  dom.kpiStatus.className = "kpi-value";
  if (status === "ACCEPTED") {
    dom.kpiExitCard.dataset.alert = "accepted";
    dom.kpiStatus.classList.add("val-cyan");
  } else if (status === "REJECTED") {
    dom.kpiExitCard.dataset.alert = "rejected";
    dom.kpiStatus.classList.add("val-red");
  } else {
    dom.kpiExitCard.dataset.alert = "unsupported";
    dom.kpiStatus.classList.add("val-orange");
  }
  const langLabel = resp.language === "verilog2005" ? "IEEE 1364-2005" : "IEEE 1800 SV";
  dom.kpiStatusSub.textContent = `${langLabel} · ${resp.stage}`;

  const elab = resp.elaboration;
  if (elab && elab.counts) {
    const c = elab.counts;
    dom.kpiInstances.textContent = `${c.instances} inst`;
    dom.kpiInstancesSub.textContent = `${c.roots} root(s) · ${c.generate_scopes} gen scope(s)`;
    dom.kpiParams.textContent = `${c.parameters}`;
    dom.kpiParamsSub.textContent = `${c.exprs} lowered exprs`;
    dom.kpiPortsSigs.textContent = `${c.ports} / ${c.signals}`;
    dom.kpiPortsSigsSub.textContent = `${c.ports} ports · ${c.signals} nets & vars`;
    dom.kpiProcesses.textContent = `${c.processes}`;
    dom.kpiProcessesSub.textContent = `${c.gate_instances} gate(s) · ${c.subroutines} fn/task`;
  } else {
    dom.kpiInstances.textContent = "--";
    dom.kpiInstancesSub.textContent = "stopped after parsing";
    dom.kpiParams.textContent = "--";
    dom.kpiParamsSub.textContent = "elaboration skipped";
    dom.kpiPortsSigs.textContent = "--";
    dom.kpiPortsSigsSub.textContent = "elaboration skipped";
    dom.kpiProcesses.textContent = "--";
    dom.kpiProcessesSub.textContent = "elaboration skipped";
  }

  const syn = resp.syntax || {};
  const nm = resp.names || {};
  dom.kpiCst.textContent = `${syn.total_nodes || 0} nodes`;
  dom.kpiCstSub.textContent = `${syn.code_tokens || 0} tokens · ${nm.references_resolved || 0}/${nm.references_total || 0} refs`;
}

function renderHierarchyAndTables(resp) {
  const elab = resp.elaboration;
  const nm = resp.names || { packages: [], items: [] };

  // Validate selectedInstanceId still exists
  if (
    state.selectedInstanceId !== null &&
    (!elab || !elab.instances || !elab.instances[state.selectedInstanceId])
  ) {
    state.selectedInstanceId = null;
  }

  dom.selectAllInstBtn.classList.toggle("active-filter", state.selectedInstanceId === null);

  if (!elab || !Array.isArray(elab.instances) || elab.instances.length === 0) {
    dom.treeScopeSummary.textContent =
      resp.stage === "parsing" ? "(stopped after parsing)" : "(no elaborated instances)";
    dom.hierarchyTree.innerHTML = `<div class="tree-empty">${
      resp.stage === "parsing"
        ? "Run stopped after parsing (--stop-after parsing). Switch to Elaboration above to build the instance hierarchy and design tables."
        : "No module instances elaborated."
    }</div>`;
  } else {
    dom.treeScopeSummary.textContent = `${elab.counts.module_instances} module(s), ${elab.counts.gate_instances} gate(s), ${elab.counts.generate_scopes} generate scope(s)`;
    const instById = new Map();
    for (const inst of elab.instances) {
      instById.set(inst.id, inst);
    }

    const frag = document.createDocumentFragment();
    const renderNode = (instId, depth) => {
      const inst = instById.get(instId);
      if (!inst) return;
      const children = inst.children || [];
      const hasChildren = children.length > 0;
      const collapsed = state.collapsedInstances.has(inst.id);

      const row = document.createElement("div");
      row.className = `tree-row${state.selectedInstanceId === inst.id ? " selected" : ""}`;
      row.style.paddingLeft = `${6 + depth * 18}px`;
      row.setAttribute("role", "treeitem");

      const left = document.createElement("div");
      left.className = "tree-left";

      const toggle = document.createElement("button");
      toggle.type = "button";
      toggle.className = `tree-toggle${hasChildren ? "" : " leaf"}`;
      toggle.textContent = hasChildren ? (collapsed ? "+" : "-") : "·";
      if (hasChildren) {
        toggle.addEventListener("click", (e) => {
          e.stopPropagation();
          if (state.collapsedInstances.has(inst.id)) {
            state.collapsedInstances.delete(inst.id);
          } else {
            state.collapsedInstances.add(inst.id);
          }
          renderHierarchyAndTables(resp);
        });
      }
      left.appendChild(toggle);

      const nameEl = document.createElement("span");
      nameEl.className = "tree-inst-name";
      nameEl.textContent = inst.path || inst.name || `(${inst.def_name})`;
      left.appendChild(nameEl);

      const defBadge = document.createElement("span");
      defBadge.className = `tree-def-badge${inst.def_kind === "gate" ? " kind-gate" : ""}`;
      defBadge.textContent = `${inst.def_kind === "gate" ? "gate " : ""}${inst.def_name}`;
      left.appendChild(defBadge);

      if (inst.generate_scope) {
        const genBadge = document.createElement("span");
        genBadge.className = "tree-gen-badge";
        genBadge.textContent = `gen: ${inst.generate_scope}`;
        left.appendChild(genBadge);
      }

      if (inst.time_scale) {
        const tsBadge = document.createElement("span");
        tsBadge.className = "tree-gen-badge";
        tsBadge.textContent = inst.time_scale;
        left.appendChild(tsBadge);
      }

      const right = document.createElement("div");
      right.className = "tree-right";
      const countsSpan = document.createElement("span");
      countsSpan.textContent = `${inst.parameters.length}P · ${inst.ports.length}IO · ${inst.processes.length}proc`;
      right.appendChild(countsSpan);

      if (inst.file && inst.line) {
        const locWrap = document.createElement("span");
        locWrap.innerHTML = makeLocButtonHtml(
          inst.file,
          inst.line,
          inst.column,
          `Instance ${inst.path} (${inst.def_name})`,
          "info"
        );
        right.appendChild(locWrap);
      }

      row.appendChild(left);
      row.appendChild(right);

      row.addEventListener("click", (e) => {
        if (e.target.closest(".loc-link")) return;
        state.selectedInstanceId =
          state.selectedInstanceId === inst.id ? null : inst.id;
        renderHierarchyAndTables(resp);
      });

      frag.appendChild(row);

      if (hasChildren && !collapsed) {
        for (const cid of children) {
          renderNode(cid, depth + 1);
        }
      }
    };

    for (const rootId of elab.roots || []) {
      renderNode(rootId, 0);
    }
    dom.hierarchyTree.innerHTML = "";
    dom.hierarchyTree.appendChild(frag);
  }

  // Filter instances for design tables
  const selectedInstances = !elab
    ? []
    : state.selectedInstanceId !== null
    ? elab.instances.filter((i) => i.id === state.selectedInstanceId)
    : elab.instances;

  if (state.selectedInstanceId !== null && selectedInstances[0]) {
    dom.activeInstanceFilter.innerHTML = `Scope filter: <strong>${escapeHtml(
      selectedInstances[0].path
    )}</strong> (${escapeHtml(selectedInstances[0].def_name)})`;
  } else {
    dom.activeInstanceFilter.innerHTML = `Scope filter: <strong>Whole Design</strong>`;
  }

  // 1. Parameters table
  const allParams = [];
  for (const inst of selectedInstances) {
    for (const p of inst.parameters || []) {
      allParams.push({ inst, p });
    }
  }
  dom.countParams.textContent = String(allParams.length);
  if (allParams.length === 0) {
    dom.paramsTbody.innerHTML = `<tr><td colspan="9" class="muted-note">No parameters or localparams in selected scope.</td></tr>`;
  } else {
    dom.paramsTbody.innerHTML = allParams
      .map(({ p }) => {
        const originCls =
          p.origin === "defparam"
            ? "badge-sm badge-origin-defparam"
            : p.origin !== "default"
            ? "badge-sm badge-origin-override"
            : "badge-sm";
        let compactHex = p.hex;
        if (compactHex && p.two_state && compactHex.length > 4) {
          compactHex = compactHex.replace(/^0+(?=[0-9a-f])/i, "");
        }
        const signPrefix = p.width_bits ? `${p.width_bits}'${p.signed ? "s" : ""}h` : "";
        const hexHtml = compactHex
          ? `<span class="muted-note">${signPrefix}</span>${formatVec4BitsHtml(compactHex)}`
          : escapeHtml(p.display || "--");
        let compactBits = p.bits;
        if (compactBits && p.two_state && p.width_bits >= 32) {
          // Collapse leading all-zero nibbles on 32-bit 2-state ints so 4-state Vec4 values stand out cleanly
          const trimmed = compactBits.replace(/^(0000_)+/, "");
          compactBits = trimmed !== compactBits ? `0.._${trimmed}` : compactBits;
        }
        const bitsHtml = compactBits
          ? formatVec4BitsHtml(compactBits)
          : `<span class="muted-note">${escapeHtml(p.value_kind)}</span>`;
        return `<tr>
          <td>${escapeHtml(p.path)}</td>
          <td><span class="badge-sm">${escapeHtml(p.kind)}</span></td>
          <td><span class="${originCls}">${escapeHtml(p.origin)}</span></td>
          <td>${escapeHtml(p.declared_type)}</td>
          <td class="num">${p.width_bits != null ? p.width_bits : "--"}</td>
          <td class="num">${p.decimal != null ? escapeHtml(p.decimal) : "--"}</td>
          <td class="val-orange">${hexHtml}</td>
          <td>${bitsHtml}</td>
          <td>${makeLocButtonHtml(p.file, p.line, p.column, `${p.kind} ${p.path} = ${p.display}`, "info")}</td>
        </tr>`;
      })
      .join("");
  }

  // 2. Ports table
  const allPorts = [];
  for (const inst of selectedInstances) {
    for (const port of inst.ports || []) {
      allPorts.push({ inst, port });
    }
  }
  dom.countPorts.textContent = String(allPorts.length);
  if (allPorts.length === 0) {
    dom.portsTbody.innerHTML = `<tr><td colspan="9" class="muted-note">No module ports in selected scope.</td></tr>`;
  } else {
    dom.portsTbody.innerHTML = allPorts
      .map(({ inst, port }) => {
        const dir = port.direction || "--";
        const dirCls =
          dir === "input"
            ? "badge-sm badge-dir-in"
            : dir === "output"
            ? "badge-sm badge-dir-out"
            : "badge-sm";
        const dims =
          [port.packed_dims, port.unpacked_dims ? `unpacked ${port.unpacked_dims}` : ""]
            .filter(Boolean)
            .join(" ") || "scalar";
        return `<tr>
          <td>${escapeHtml(inst.path)}</td>
          <td><strong>${escapeHtml(port.name || port.binding || `#${port.index}`)}</strong></td>
          <td><span class="${dirCls}">${escapeHtml(dir)}</span></td>
          <td>${escapeHtml(port.storage_kind)}</td>
          <td>${port.signed ? "signed" : "unsigned"}</td>
          <td>${escapeHtml(dims)}</td>
          <td class="num">${port.width_bits != null ? port.width_bits : "--"}</td>
          <td class="wrap-cell">${
            port.connected_expr
              ? escapeHtml(port.connected_expr)
              : `<span class="muted-note">${port.has_default ? "(default)" : "(root / open)"}</span>`
          }</td>
          <td>${makeLocButtonHtml(port.file, port.line, port.column, `port ${inst.path}.${port.name}`, "info")}</td>
        </tr>`;
      })
      .join("");
  }

  // 3. Signals (Nets & Variables)
  const allSignals = [];
  for (const inst of selectedInstances) {
    for (const sig of inst.signals || []) {
      allSignals.push({ inst, sig });
    }
  }
  dom.countSignals.textContent = String(allSignals.length);
  if (allSignals.length === 0) {
    dom.signalsTbody.innerHTML = `<tr><td colspan="9" class="muted-note">No nets or variables in selected scope.</td></tr>`;
  } else {
    dom.signalsTbody.innerHTML = allSignals
      .map(({ sig }) => {
        const kindLabel = sig.implicit ? `${sig.kind} (implicit)` : sig.kind;
        return `<tr>
          <td>${escapeHtml(sig.path)}</td>
          <td><span class="badge-sm">${escapeHtml(kindLabel)}</span></td>
          <td>${escapeHtml(sig.data_type)}</td>
          <td>${sig.four_state ? "4-state" : "2-state"}</td>
          <td>${sig.signed ? "signed" : "unsigned"}</td>
          <td>${escapeHtml(sig.packed_dims || "scalar")}</td>
          <td>${escapeHtml(sig.unpacked_dims || "--")}</td>
          <td class="num">${sig.width_bits != null ? sig.width_bits : "--"}</td>
          <td>${makeLocButtonHtml(sig.file, sig.line, sig.column, `${kindLabel} ${sig.path}`, "info")}</td>
        </tr>`;
      })
      .join("");
  }

  // 4. Processes & Subroutines
  const allProcs = [];
  for (const inst of selectedInstances) {
    for (const proc of inst.processes || []) {
      allProcs.push({
        badge: proc.kind,
        scope: proc.scope_path,
        summary: proc.summary,
        file: proc.file,
        line: proc.line,
        column: proc.column
      });
    }
    for (const sub of inst.subroutines || []) {
      allProcs.push({
        badge: `${sub.automatic ? "automatic " : ""}${sub.kind}`,
        scope: inst.path,
        summary: `${sub.name}(${sub.signature}) [${
          sub.body_lowered ? "runtime body lowered" : "const-eval / uncalled at runtime"
        }]`,
        file: sub.file,
        line: sub.line,
        column: sub.column
      });
    }
  }
  dom.countProcesses.textContent = String(allProcs.length);
  if (allProcs.length === 0) {
    dom.processesTbody.innerHTML = `<tr><td colspan="4" class="muted-note">No lowered processes or subroutines in selected scope.</td></tr>`;
  } else {
    dom.processesTbody.innerHTML = allProcs
      .map(
        (p) => `<tr>
          <td><span class="badge-sm badge-dir-out">${escapeHtml(p.badge)}</span></td>
          <td>${escapeHtml(p.scope)}</td>
          <td class="wrap-cell">${escapeHtml(p.summary)}</td>
          <td>${makeLocButtonHtml(p.file, p.line, p.column, `${p.badge} in ${p.scope}`, "info")}</td>
        </tr>`
      )
      .join("");
  }

  // 5. Lexical Packages & Aggregate Types (`iapyx::names`)
  const nameItems = nm.items || [];
  dom.countNames.textContent = String(nameItems.length);
  const pkgList =
    nm.packages && nm.packages.length > 0
      ? `Packages: ${nm.packages.join(", ")}`
      : "Packages: none";
  dom.namesOverviewBar.textContent = `iapyx::names lexical pass — ${nm.elements_count || 0} design element(s), ${nm.scopes_count || 0} scope(s), ${nm.symbols_count || 0} symbol(s), ${nm.references_resolved || 0}/${nm.references_total || 0} references resolved · ${pkgList}`;

  if (nameItems.length === 0) {
    dom.namesTbody.innerHTML = `<tr><td colspan="5" class="muted-note">No package symbols, typedef structs, enums, or type parameters declared in this unit.</td></tr>`;
  } else {
    dom.namesTbody.innerHTML = nameItems
      .map((item) => {
        const membersText =
          item.members && item.members.length > 0
            ? item.members.map((m) => `${m.name} (${m.kind})`).join(", ")
            : "--";
        return `<tr>
          <td><strong>${escapeHtml(item.name)}</strong></td>
          <td><span class="badge-sm badge-dir-in">${escapeHtml(item.kind)}</span></td>
          <td>${escapeHtml(item.scope)}</td>
          <td class="wrap-cell">${escapeHtml(membersText)}</td>
          <td>${makeLocButtonHtml(item.file, item.line, item.column, `${item.kind} ${item.name}`, "info")}</td>
        </tr>`;
      })
      .join("");
  }
}

function renderDiagnostics(resp) {
  const diags = resp.diagnostics || [];
  dom.diagTabCount.textContent = String(diags.length);
  dom.diagTabCount.className = "tab-count";
  if (resp.status === "REJECTED") {
    dom.diagTabCount.classList.add("has-errors");
  } else if (resp.status === "UNSUPPORTED" || diags.length > 0) {
    dom.diagTabCount.classList.add("has-unsupported");
  }

  dom.diagExitBanner.dataset.status = resp.status;
  if (resp.status === "ACCEPTED") {
    dom.diagExitBanner.innerHTML = `<strong class="val-cyan">EXIT 0 · ACCEPTED</strong> — Zero errors across <code class="mono">iapyx-preproc</code>, <code class="mono">iapyx-syntax</code>${
      resp.stage === "elaboration" ? ', and <code class="mono">iapyx::elab</code>' : ""
    }. Design tables are complete (simulation kernel is not built yet).`;
  } else if (resp.status === "REJECTED") {
    dom.diagExitBanner.innerHTML = `<strong class="val-red">EXIT 1 · REJECTED</strong> — ${resp.error_count} front-end error(s) found. Click any <code class="mono">file:line:col</code> link below to highlight and edit the exact line in the source editor.`;
  } else {
    dom.diagExitBanner.innerHTML = `<strong class="val-orange">EXIT 3 · UNSUPPORTED</strong> — ${resp.unsupported_count} construct(s) hit an honest front-end elaboration boundary (cited by IEEE clause below); surrounding modules still elaborated into the hierarchy tree.`;
  }

  if (diags.length === 0) {
    dom.diagnosticsList.innerHTML = `<div class="tree-empty">No diagnostics emitted. Try Preset 4 (diagnostic showcase) or introduce a port/width mismatch in the editor to test live file:line:col pinpointing.</div>`;
    return;
  }

  dom.diagnosticsList.innerHTML = diags
    .map((d) => {
      const isUnsup = d.code === "unsupported";
      const cardCls = `diag-card ${
        isUnsup ? "code-unsupported" : d.severity === "error" ? "sev-error" : "sev-warning"
      }`;
      const sevBadgeCls = isUnsup
        ? "tag-pill accent-orange"
        : d.severity === "error"
        ? "tag-pill accent-red"
        : "tag-pill accent-orange";
      const jumpSev = isUnsup ? "info" : d.severity;

      let snippetHtml = "";
      if (d.source_line != null) {
        const col = Math.max(1, Number(d.column) || 1);
        const pad = " ".repeat(Math.min(col - 1, 160));
        snippetHtml = `<pre class="diag-snippet mono">${escapeHtml(d.source_line)}\n${pad}<span class="diag-caret">^</span></pre>`;
      }

      const noteRows = [];
      for (const exp of d.expansions || []) {
        noteRows.push(
          `<div class="diag-note-row"><span>note: in expansion of macro <code class="mono">\`${escapeHtml(
            exp.macro_name
          )}</code> at</span> ${makeLocButtonHtml(
            exp.use_file,
            exp.use_line,
            exp.use_column,
            `macro use \`${exp.macro_name}`,
            jumpSev
          )} <span>(defined at</span> ${makeLocButtonHtml(
            exp.def_file,
            exp.def_line,
            exp.def_column,
            `macro definition \`${exp.macro_name}`,
            "info"
          )}<span>)</span></div>`
        );
      }
      for (const n of d.notes || []) {
        noteRows.push(
          `<div class="diag-note-row"><span>note:</span> ${
            n.file && n.line
              ? makeLocButtonHtml(n.file, n.line, n.column, n.message, "info")
              : ""
          } <span>${escapeHtml(n.message)}</span></div>`
        );
      }

      const sectionTag = d.section
        ? `<span class="tag-pill accent-orange">[${escapeHtml(d.section)}]</span>`
        : "";

      return `<div class="${cardCls}">
        <div class="diag-head">
          <div class="diag-badges">
            <span class="${sevBadgeCls}">${escapeHtml(d.severity)}</span>
            <span class="tag-pill">${escapeHtml(d.stage)} :: ${escapeHtml(d.code)}</span>
            ${sectionTag}
          </div>
          <div>${makeLocButtonHtml(d.file, d.line, d.column, d.message, jumpSev)}</div>
        </div>
        <div class="diag-msg">${escapeHtml(d.message)}</div>
        ${snippetHtml}
        ${noteRows.length > 0 ? `<div class="diag-notes">${noteRows.join("")}</div>` : ""}
      </div>`;
    })
    .join("");
}

function renderPreprocAndCst(resp) {
  const pp = resp.preprocessor || {};
  const syn = resp.syntax || {};

  dom.preprocStats.textContent = `${pp.input_files || 0} file(s) -> ${pp.expanded_lines || 0} lines (${pp.expanded_bytes || 0} bytes)`;

  const macros = pp.active_macros || [];
  if (macros.length === 0) {
    dom.activeMacrosBar.innerHTML = `<span>Active text macros: <em>none</em></span>`;
  } else {
    dom.activeMacrosBar.innerHTML =
      `<span>Active text macros (${macros.length}):</span>` +
      macros.map((m) => `<span class="tag-pill accent-orange">\`${escapeHtml(m)}</span>`).join("");
  }

  const numbered = String(pp.text || "")
    .split("\n")
    .map((line, i) => `${String(i + 1).padStart(3, " ")} | ${line}`)
    .join("\n");
  dom.preprocCode.textContent = numbered;

  dom.cstRoundtripBadge.textContent = syn.lossless_roundtrip
    ? `LOSSLESS VERIFIED (${syn.parsed_bytes || 0} B)`
    : "ROUNDTRIP MISMATCH";
  dom.cstStats.textContent = `${syn.total_nodes || 0} nodes · ${syn.code_tokens || 0} code tokens · ${syn.trivia_tokens || 0} trivia · depth ${syn.max_depth || 0}`;

  const outline = syn.outline || [];
  if (outline.length === 0) {
    dom.cstOutlineTbody.innerHTML = `<tr><td colspan="5" class="muted-note">Empty compilation unit.</td></tr>`;
  } else {
    dom.cstOutlineTbody.innerHTML = outline
      .map(
        (item) => `<tr>
          <td><span class="badge-sm badge-dir-in">${escapeHtml(item.kind)}</span></td>
          <td>${escapeHtml(item.name || "--")}</td>
          <td class="num">${item.child_nodes}</td>
          <td class="num">${item.byte_len}</td>
          <td>${makeLocButtonHtml(item.file, item.line, item.column, `${item.kind} ${item.name || ""}`, "info")}</td>
        </tr>`
      )
      .join("");
  }

  const topNodes = (syn.top_node_kinds || []).slice(0, 8);
  const topToks = (syn.top_token_kinds || []).slice(0, 8);
  const maxNode = topNodes.reduce((m, x) => Math.max(m, x.count), 1);
  const maxTok = topToks.reduce((m, x) => Math.max(m, x.count), 1);

  let histHtml = "";
  for (const item of topNodes) {
    const pct = Math.max(3, Math.round((item.count / maxNode) * 100));
    histHtml += `<div class="hist-row">
      <span class="hist-label" title="${escapeHtml(item.kind)}">${escapeHtml(item.kind)}</span>
      <div class="hist-track"><div class="hist-fill" style="width:${pct}%"></div></div>
      <span class="hist-count">${item.count}</span>
    </div>`;
  }
  for (const item of topToks) {
    const pct = Math.max(3, Math.round((item.count / maxTok) * 100));
    histHtml += `<div class="hist-row">
      <span class="hist-label" title="token ${escapeHtml(item.kind)}">tok:${escapeHtml(item.kind)}</span>
      <div class="hist-track"><div class="hist-fill tok" style="width:${pct}%"></div></div>
      <span class="hist-count">${item.count}</span>
    </div>`;
  }
  dom.cstHistograms.innerHTML = histHtml;
}

function renderResponse(resp) {
  renderTopCandidates(resp.module_candidates || []);
  renderKpis(resp);
  renderFileTabs();
  renderGutter();
  updateHighlightOverlay();
  renderHierarchyAndTables(resp);
  renderDiagnostics(resp);
  renderPreprocAndCst(resp);
}

// ---- Event Wiring ---------------------------------------------------------

function bindEvents() {
  // Preset selector
  dom.presetGrid.addEventListener("click", (e) => {
    const btn = e.target.closest(".preset-btn");
    if (!btn) return;
    loadPreset(btn.dataset.preset);
  });

  // Language toggle
  dom.langToggle.addEventListener("click", (e) => {
    const btn = e.target.closest(".seg-btn");
    if (!btn || btn.dataset.lang === state.language) return;
    state.language = btn.dataset.lang;
    syncControlsFromState();
    triggerAnalyze();
  });

  // Stage toggle
  dom.stageToggle.addEventListener("click", (e) => {
    const btn = e.target.closest(".seg-btn");
    if (!btn || btn.dataset.stage === state.stopAfter) return;
    state.stopAfter = btn.dataset.stage;
    syncControlsFromState();
    triggerAnalyze();
  });

  // --top and -D inputs
  dom.topInput.addEventListener("input", () => {
    state.top = dom.topInput.value;
    updateCliReadout();
    scheduleAnalyze(220);
  });

  dom.definesInput.addEventListener("input", () => {
    state.definesText = dom.definesInput.value;
    updateCliReadout();
    scheduleAnalyze(220);
  });

  dom.definesInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      triggerAnalyze();
    }
  });

  dom.resetPresetBtn.addEventListener("click", () => {
    loadPreset(state.presetId);
  });

  dom.elaborateBtn.addEventListener("click", () => {
    triggerAnalyze();
  });

  // Source editor events
  dom.sourceEditor.addEventListener("input", () => {
    saveEditorToActiveFile();
    renderGutter();
    updateCursorInfo();
    scheduleAnalyze(240);
  });

  dom.sourceEditor.addEventListener("scroll", () => {
    dom.lineGutter.scrollTop = dom.sourceEditor.scrollTop;
    updateHighlightOverlay();
  });

  dom.sourceEditor.addEventListener("click", updateCursorInfo);
  dom.sourceEditor.addEventListener("keyup", updateCursorInfo);

  dom.sourceEditor.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      e.preventDefault();
      triggerAnalyze();
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      const start = dom.sourceEditor.selectionStart;
      const end = dom.sourceEditor.selectionEnd;
      const val = dom.sourceEditor.value;
      dom.sourceEditor.value = val.slice(0, start) + "  " + val.slice(end);
      dom.sourceEditor.selectionStart = dom.sourceEditor.selectionEnd = start + 2;
      saveEditorToActiveFile();
      renderGutter();
      scheduleAnalyze(260);
    }
  });

  // Inline + File management (no modal prompts!)
  dom.showAddFileBtn.addEventListener("click", () => {
    dom.addFileBar.hidden = !dom.addFileBar.hidden;
    if (!dom.addFileBar.hidden) {
      dom.newFileName.value = `module_${state.files.length + 1}.sv`;
      dom.newFileName.focus();
      dom.newFileName.select();
    }
  });

  const createNewVirtualFile = () => {
    const raw = dom.newFileName.value.trim();
    if (!raw) return;
    saveEditorToActiveFile();
    const existingIdx = state.files.findIndex((f) => f.name === raw);
    if (existingIdx >= 0) {
      state.activeFileIndex = existingIdx;
    } else {
      const isHeader = /\.(svh|vh|inc)$/i.test(raw);
      const stem = raw.replace(/[^a-zA-Z0-9_]/g, "_");
      const template = isHeader
        ? `\`ifndef ${stem.toUpperCase()}\n\`define ${stem.toUpperCase()}\n\n// Add text macros here\n\n\`endif\n`
        : `module ${stem.replace(/_(sv|v)$/i, "")} (\n  input  logic clk,\n  output logic y_o\n);\n  assign y_o = clk;\nendmodule\n`;
      state.files.push({ name: raw, content: template });
      state.activeFileIndex = state.files.length - 1;
    }
    dom.addFileBar.hidden = true;
    renderFileTabs();
    loadActiveFileIntoEditor();
    triggerAnalyze();
  };

  dom.confirmAddFileBtn.addEventListener("click", createNewVirtualFile);
  dom.newFileName.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      createNewVirtualFile();
    } else if (e.key === "Escape") {
      dom.addFileBar.hidden = true;
    }
  });
  dom.cancelAddFileBtn.addEventListener("click", () => {
    dom.addFileBar.hidden = true;
  });

  dom.deleteFileBtn.addEventListener("click", () => {
    if (state.files.length <= 1) return;
    state.files.splice(state.activeFileIndex, 1);
    state.activeFileIndex = Math.max(0, state.activeFileIndex - 1);
    state.highlightedLoc = null;
    renderFileTabs();
    loadActiveFileIntoEditor();
    triggerAnalyze();
  });

  dom.clearJumpBtn.addEventListener("click", () => {
    state.highlightedLoc = null;
    dom.editorJumpBanner.hidden = true;
    renderGutter();
    updateHighlightOverlay();
  });

  // Output view tabs
  dom.outputTabs.addEventListener("click", (e) => {
    const btn = e.target.closest(".tab-btn");
    if (!btn) return;
    setOutputView(btn.dataset.view);
  });

  // Design table sub-tabs
  document.querySelector(".design-subtabs").addEventListener("click", (e) => {
    const btn = e.target.closest(".subtab-btn");
    if (!btn) return;
    setSubtable(btn.dataset.subtable);
  });

  // Hierarchy tree controls
  dom.selectAllInstBtn.addEventListener("click", () => {
    state.selectedInstanceId = null;
    if (state.lastResponse) renderHierarchyAndTables(state.lastResponse);
  });

  dom.expandAllBtn.addEventListener("click", () => {
    state.collapsedInstances.clear();
    if (state.lastResponse) renderHierarchyAndTables(state.lastResponse);
  });

  dom.collapseAllBtn.addEventListener("click", () => {
    if (!state.lastResponse || !state.lastResponse.elaboration) return;
    for (const inst of state.lastResponse.elaboration.instances || []) {
      if (inst.children && inst.children.length > 0) {
        state.collapsedInstances.add(inst.id);
      }
    }
    renderHierarchyAndTables(state.lastResponse);
  });

  // Delegated click handler for all clickable `file:line:col` jump links
  document.body.addEventListener("click", (e) => {
    const locBtn = e.target.closest(".loc-link");
    if (!locBtn) return;
    const file = locBtn.dataset.jumpFile;
    const line = Number(locBtn.dataset.jumpLine) || 1;
    const col = Number(locBtn.dataset.jumpCol) || 1;
    const msg = locBtn.dataset.jumpMsg || "";
    const sev = locBtn.dataset.jumpSev || "info";
    jumpToLocation(file, line, col, msg, sev);
  });

  // Copy buttons
  dom.copyJsonBtn.addEventListener("click", async () => {
    if (!state.lastResponse) return;
    try {
      await navigator.clipboard.writeText(JSON.stringify(state.lastResponse, null, 2));
      const orig = dom.copyJsonBtn.textContent;
      dom.copyJsonBtn.textContent = "Copied JSON";
      setTimeout(() => {
        dom.copyJsonBtn.textContent = orig;
      }, 1200);
    } catch (_err) {
      // Clipboard API unavailable in non-secure contexts
    }
  });

  dom.copyPreprocBtn.addEventListener("click", async () => {
    if (!state.lastResponse || !state.lastResponse.preprocessor) return;
    try {
      await navigator.clipboard.writeText(state.lastResponse.preprocessor.text || "");
      const orig = dom.copyPreprocBtn.textContent;
      dom.copyPreprocBtn.textContent = "Copied SV";
      setTimeout(() => {
        dom.copyPreprocBtn.textContent = orig;
      }, 1200);
    } catch (_err) {
      // Ignore
    }
  });
}

document.addEventListener("DOMContentLoaded", () => {
  cacheDom();
  bindEvents();
  initWorker();
  loadPreset("gen_datapath");
});
