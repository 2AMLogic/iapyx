import re
import unittest

from support import load_conformance, phase

PASS = "pass"
FAIL = "fail"
UNSUPPORTED = "unsupported"
TIMEOUT = "timeout"


def evaluate(text):
    return load_conformance().evaluate_assert(text)


class AssertExpressionTest(unittest.TestCase):
    def test_a_true_comparison_passes(self):
        for text in ("(1 == 1)", "1 == 1", "(1 != 2)", "(10 == 10)", "True", "(True)"):
            with self.subTest(text=text):
                self.assertTrue(evaluate(text))

    def test_a_false_comparison_fails(self):
        for text in ("(1 == 2)", "(1 == 1.5)", "False", "(False)", "(2 != 2)"):
            with self.subTest(text=text):
                self.assertFalse(evaluate(text))

    def test_strings_compare_as_printed(self):
        self.assertTrue(evaluate("('ff' == 'ff')"))
        self.assertTrue(evaluate('("a" == "a")'))
        self.assertFalse(evaluate("('ff' == '00')"))
        self.assertFalse(evaluate("('       ff' == 'ff')"))
        self.assertTrue(evaluate("('0000_0000' == '0000_0000')"))

    def test_boolean_operators(self):
        self.assertTrue(evaluate("((1 == 1) and (2 == 2))"))
        self.assertFalse(evaluate("((1 == 1) and (2 == 3))"))
        self.assertTrue(evaluate("((1 == 2) or (2 == 2))"))
        self.assertFalse(evaluate("((1 == 2) or (2 == 3))"))
        self.assertTrue(evaluate("(not (1 == 2))"))
        self.assertFalse(evaluate("(not (1 == 1))"))
        self.assertTrue(evaluate("(((1 == 1) and (2 == 2)) and ('a' == 'a'))"))

    def test_numbers_in_the_forms_the_display_formats_produce(self):
        self.assertTrue(evaluate("(          3 == 3)"))
        self.assertTrue(evaluate("(1_000 == 1000)"))
        self.assertTrue(evaluate("(0x10 == 16)"))
        self.assertTrue(evaluate("(0x4 == 0x4)"))
        self.assertFalse(evaluate("(0x4 == 0xf)"))
        self.assertTrue(evaluate("(0b1001100110011111 == 39327)"))
        self.assertTrue(evaluate("( -15 ==  -15)"))
        self.assertTrue(evaluate("(-8 ==   -8)"))
        self.assertTrue(evaluate("(1 == 1.0)"))
        self.assertTrue(evaluate("(1.000000e+00 == 1)"))

    def test_comparisons_in_and_arithmetic(self):
        self.assertTrue(evaluate("(2.718282 > 2.7) and (2.718282 < 2.8)"))
        self.assertTrue(evaluate("(1 <= 1) and (2 >= 2)"))
        self.assertTrue(evaluate("('TEST' in '          Test          TEST')"))
        self.assertFalse(evaluate("('TEST' in 'no')"))
        self.assertTrue(evaluate("(((1 << 2) + (3 << 4) + 5) == 57)"))
        self.assertTrue(evaluate("((10 - 2 - 3) == 5)"))
        self.assertTrue(evaluate("(7 / 2 == 3.5)"))
        self.assertTrue(evaluate("(5 % 3 == 2)"))
        self.assertTrue(evaluate("((6 & 3) == 2)"))
        self.assertTrue(evaluate("(1 < 2 < 3)"))
        self.assertFalse(evaluate("(1 < 2 > 3)"))
        self.assertFalse(evaluate("(1 < 'a')"))

    def test_and_or_keep_a_left_side_that_settles_the_result(self):
        self.assertTrue(evaluate("(1 == 1) or (x == 2)"))
        self.assertFalse(evaluate("(1 == 2) and (x == 2)"))
        self.assertTrue(evaluate("(x == 1) or (1 == 1)"))
        self.assertFalse(evaluate("(1 == 1) and (x == 2)"))
        self.assertTrue(evaluate("(1 == 1) or (x == 2) and (3 == 3)"))

    def test_an_expression_it_cannot_read_fails(self):
        for text in (
            "(x == 1)",
            "(1b1 == 1)",
            "(0x4 == 0xx)",
            "",
            "(1 == 1",
            "(1 == 1) extra",
            "assert(1)",
        ):
            with self.subTest(text=text):
                self.assertFalse(evaluate(text))


class AssertLinesTest(unittest.TestCase):
    def setUp(self):
        self.tool = load_conformance()
        self.check = self.tool.check_asserts

    def test_only_lines_carrying_the_marker_are_assertions(self):
        checked, failures = self.check("hello\n:assert: (1 == 1)\n  :assert:(2 == 2)\n")
        self.assertEqual((checked, failures), (2, []))

    def test_everything_after_the_marker_is_the_expression(self):
        checked, failures = self.check(
            "- UVM_ERROR top.sv(5) @ 0: t [ID] broke :assert: (False)\n"
        )
        self.assertEqual(checked, 1)
        self.assertEqual(failures, [":assert: (False)"])

    def test_an_expression_that_cannot_be_read_is_a_failure(self):
        _, failures = self.check(":assert: (x == 1)\n:assert: (1 == 1)\n")
        self.assertEqual(failures, [":assert: (x == 1)"])


class ClassifyTest(unittest.TestCase):
    def setUp(self):
        self.tool = load_conformance()
        self.classify = self.tool.classify
        self.patterns = self.tool.UNSUPPORTED

    def outcome_of(self, expected, build, run):
        return self.classify(expected, build, run, self.patterns)

    def test_a_test_that_builds_and_runs_cleanly_passes(self):
        self.assertEqual(self.outcome_of("pass", phase(), phase()), (PASS, "accepted"))
        self.assertEqual(self.outcome_of("pass", None, phase()), (PASS, "accepted"))
        self.assertEqual(
            self.outcome_of("pass", phase(), phase(0, ":assert: (1 == 1)\n")),
            (PASS, "accepted"),
        )

    def test_a_build_failure_is_unsupported(self):
        self.assertEqual(
            self.outcome_of("pass", phase(2, "syntax error"), None),
            (UNSUPPORTED, "unsupported"),
        )
        self.assertEqual(
            self.outcome_of("pass", phase(1, "sorry: nope"), None),
            (UNSUPPORTED, "unsupported"),
        )
        self.assertEqual(
            self.outcome_of("pass", phase(1, "sorry: nope"), phase()),
            (UNSUPPORTED, "unsupported"),
        )

    def test_a_run_failure_is_a_fail(self):
        self.assertEqual(
            self.outcome_of("pass", phase(), phase(1, "FATAL: boom")),
            (FAIL, "rejected"),
        )
        self.assertEqual(
            self.outcome_of("pass", None, phase(1, "")), (FAIL, "rejected")
        )

    def test_a_run_failure_that_says_unsupported_is_unsupported(self):
        for output in (
            "sorry: nope",
            "%Error-unsupported: thing",
            "Unsupported: thing",
            "foo is not supported here",
        ):
            with self.subTest(output=output):
                self.assertEqual(
                    self.outcome_of("pass", phase(), phase(1, output)),
                    (UNSUPPORTED, "unsupported"),
                )

    def test_a_stop_marker_fails_even_when_the_simulator_exits_zero(self):
        self.assertEqual(
            self.outcome_of(
                "pass", phase(), phase(0, "top.sv:3: $stop called at 0 (1s)\nafter\n")
            ),
            (FAIL, "stopped"),
        )

    def test_a_false_assertion_fails_a_run_that_exited_zero(self):
        self.assertEqual(
            self.outcome_of("pass", phase(), phase(0, ":assert: (1 == 2)\n")),
            (FAIL, "asserted-false"),
        )
        self.assertEqual(
            self.outcome_of(
                "pass", phase(), phase(0, ":assert: (1 == 1)\n:assert: (x == 1)\n")
            ),
            (FAIL, "asserted-false"),
        )

    def test_a_timeout_is_reported_whichever_phase_ran_out(self):
        self.assertEqual(
            self.outcome_of("pass", phase(timed_out=True), None), (TIMEOUT, "timeout")
        )
        self.assertEqual(
            self.outcome_of("fail", phase(), phase(timed_out=True)),
            (TIMEOUT, "timeout"),
        )

    def test_a_crash_is_never_a_pass(self):
        self.assertEqual(
            self.outcome_of("pass", phase(-11, ""), None), (FAIL, "crashed")
        )
        self.assertEqual(
            self.outcome_of("fail", phase(-11, ""), None), (FAIL, "crashed")
        )
        self.assertEqual(
            self.outcome_of("fail", phase(), phase(-6, "")), (FAIL, "crashed")
        )

    def test_a_test_that_should_fail_passes_when_the_simulator_rejects_it(self):
        self.assertEqual(
            self.outcome_of("fail", phase(2, "syntax error"), None),
            (PASS, "unsupported"),
        )
        self.assertEqual(
            self.outcome_of("fail", phase(1, "sorry: nope"), None),
            (PASS, "unsupported"),
        )
        self.assertEqual(
            self.outcome_of("fail", phase(), phase(1, "FATAL: boom")),
            (PASS, "rejected"),
        )

    def test_a_test_that_should_fail_fails_when_the_simulator_accepts_it(self):
        self.assertEqual(self.outcome_of("fail", phase(), phase()), (FAIL, "accepted"))
        self.assertEqual(self.outcome_of("fail", None, phase()), (FAIL, "accepted"))
        self.assertEqual(
            self.outcome_of("fail", phase(), phase(0, ":assert: (False)\n")),
            (FAIL, "asserted-false"),
        )
        self.assertEqual(
            self.outcome_of(
                "fail", phase(), phase(0, "top.sv:3: $stop called at 0 (1s)\n")
            ),
            (FAIL, "stopped"),
        )

    def test_build_output_is_not_searched_when_the_build_succeeded(self):
        self.assertEqual(
            self.outcome_of("pass", phase(0, "warning: sorry about that"), phase()),
            (PASS, "accepted"),
        )

    def test_an_extra_pattern_widens_what_counts_as_unsupported(self):
        patterns = self.patterns + (re.compile(r"iapyx: cannot build"),)
        build = phase()
        run = phase(1, "iapyx: cannot build `let` yet")
        self.assertEqual(
            self.tool.classify("pass", build, run, patterns),
            (UNSUPPORTED, "unsupported"),
        )
        self.assertEqual(
            self.tool.classify("pass", build, run, self.patterns), (FAIL, "rejected")
        )

    def test_a_named_exit_status_is_unsupported_whatever_the_step_printed(self):
        named = phase(3, "top.sv:2:3: error: classes are not elaborated yet")
        other = phase(1, "top.sv:2:3: error: nothing declares `a`")
        for build in (None, phase()):
            with self.subTest(build=build):
                self.assertEqual(
                    self.classify("pass", build, named, self.patterns, 3),
                    (UNSUPPORTED, "unsupported"),
                )
                self.assertEqual(
                    self.classify("fail", build, named, self.patterns, 3),
                    (PASS, "unsupported"),
                )
                self.assertEqual(
                    self.classify("pass", build, phase(3, ""), self.patterns, 3),
                    (UNSUPPORTED, "unsupported"),
                )
                self.assertEqual(
                    self.classify("pass", build, other, self.patterns, 3),
                    (FAIL, "rejected"),
                )
                self.assertEqual(
                    self.classify("fail", build, other, self.patterns, 3),
                    (PASS, "rejected"),
                )

    def test_without_a_named_exit_status_every_nonzero_exit_is_a_rejection(self):
        for returncode in (1, 3):
            with self.subTest(returncode=returncode):
                run = phase(returncode, "top.sv:2:3: error: not elaborated yet")
                self.assertEqual(self.outcome_of("pass", None, run), (FAIL, "rejected"))
                self.assertEqual(
                    self.classify("pass", None, run, self.patterns, None),
                    (FAIL, "rejected"),
                )

    def test_a_named_exit_status_leaves_the_other_states_as_they_are(self):
        self.assertEqual(
            self.classify("pass", None, phase(), self.patterns, 3), (PASS, "accepted")
        )
        self.assertEqual(
            self.classify("pass", None, phase(1, "sorry: nope"), self.patterns, 3),
            (UNSUPPORTED, "unsupported"),
        )
        self.assertEqual(
            self.classify("pass", phase(2, "syntax error"), None, self.patterns, 3),
            (UNSUPPORTED, "unsupported"),
        )
        self.assertEqual(
            self.classify("pass", None, phase(-11, ""), self.patterns, 3),
            (FAIL, "crashed"),
        )
        self.assertEqual(
            self.classify("pass", None, phase(3, "", timed_out=True), self.patterns, 3),
            (TIMEOUT, "timeout"),
        )


class ExpandTest(unittest.TestCase):
    def setUp(self):
        self.tool = load_conformance()
        self.values = {
            "sources": ["/t/a.sv", "/t/b.sv"],
            "file": "/t/a.sv",
            "include": ["/t/inc", "/t"],
            "defines": ["W=8", "DEBUG"],
            "tool_flags": ["-Werror-WIDTH"],
            "top": "top",
            "name": "arrays",
            "work": "/w/arrays",
        }

    def test_a_list_placeholder_becomes_one_argument_per_item(self):
        self.assertEqual(
            self.tool.expand("{sources}", self.values), ["/t/a.sv", "/t/b.sv"]
        )
        self.assertEqual(
            self.tool.expand("-I{include}", self.values), ["-I/t/inc", "-I/t"]
        )
        self.assertEqual(
            self.tool.expand("-D{defines}", self.values), ["-DW=8", "-DDEBUG"]
        )

    def test_a_scalar_placeholder_is_substituted_in_place(self):
        self.assertEqual(
            self.tool.expand("--top {top} -o {work}/out.vvp", self.values),
            ["--top", "top", "-o", "/w/arrays/out.vvp"],
        )
        self.assertEqual(self.tool.expand("{file}", self.values), ["/t/a.sv"])

    def test_an_empty_list_drops_the_argument(self):
        values = {**self.values, "defines": [], "tool_flags": [], "include": []}
        self.assertEqual(
            self.tool.expand("-D{defines} -I{include} {tool_flags} {file}", values),
            ["/t/a.sv"],
        )

    def test_shell_quoting_rules_split_the_template(self):
        self.assertEqual(
            self.tool.expand('"two words" x', self.values), ["two words", "x"]
        )

    def test_an_unknown_or_mixed_placeholder_is_a_usage_error(self):
        error = self.tool.ConformanceError
        with self.assertRaisesRegex(error, "unknown placeholder \\{tests\\}"):
            self.tool.expand("{tests}", self.values)
        with self.assertRaisesRegex(error, "mixes placeholders"):
            self.tool.expand("{file}{top}", self.values)


if __name__ == "__main__":
    unittest.main()
