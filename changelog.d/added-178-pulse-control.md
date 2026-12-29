- The pulse control of a specify block is read into the design (IEEE
  1364-2005 §14.6; IEEE 1800 §30.7), where each item was reported as not
  elaborated yet. A `PATHPULSE$` specparam gives its reject and error limit
  to the module paths it names, `PATHPULSE$a$y = (2, 9)`, or to every path
  no other names, `PATHPULSE$ = 3`, wherever it stands in the module:
  `ModulePath::pulse_limits` holds them and `Design::pulse_limits_text`
  writes them back. `pulsestyle_onevent`, `pulsestyle_ondetect`,
  `showcancelled` and `noshowcancelled` are declarations of the instance,
  `Design::pulse_styles_of`, which `Design::pulse_style_text` writes back,
  and the `elaborate` example lists both. The rules of §30.7 are errors,
  under the diagnostic code `path`: a `PATHPULSE$` name that gives no input
  and output port of the module, a limit that is no constant, an error limit
  below the reject limit at any corner of a `min:typ:max`, an output that is
  no output or inout port, and a pulse style or a showcancelled declaration
  after a path to its output. A `PATHPULSE$` name the module declares twice,
  as a pulse limit or as anything else, is an error under `duplicate` at the
  later declaration, and a terminal or an output nothing declares is one
  under `undeclared`. A parameter or a localparam given a `min:typ:max` is
  read at each corner by these limits, by the delays of a path and by the
  limits of a timing check, as a specparam is. A `PATHPULSE$` specparam that
  names other than the first input and the first output terminal of a path
  declaration is ignored, as §30.7.1 has it, with a warning. The design
  holds the limits and the styles, and nothing filters a pulse by them yet.
  A range before a `PATHPULSE$` specparam, `specparam [3:0] PATHPULSE$a$y =
  (2, 9);`, is read as the range of any specparam is, once per instance,
  and gives no limit its width; a bound that is no constant integer is an
  error at the bound, where Icarus Verilog 13.0 reads the range in silence.
