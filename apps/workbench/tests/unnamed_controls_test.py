"""tools/unnamed_controls.py, on small pieces of source."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))
import unnamed_controls


def named(text):
    return [name for _, name in unnamed_controls.controls(text)]


class Controls(unittest.TestCase):
    def test_a_name_counts_before_or_after_the_click(self):
        self.assertEqual(named('fn a() { div().children(self.point_of("a", cx)).on_click(f) }'), [True])
        self.assertEqual(named('fn a() { div().on_click(f).children(self.point_of("a", cx)) }'), [True])
        self.assertEqual(named('fn a() { div().id("point_of(").on_click(f) }'), [False])

    def test_the_name_of_a_child_is_not_its_own(self):
        self.assertEqual(named('fn a() { div().child(div().children(self.point_of("a", cx)).on_click(f)).on_click(g) }'), [False, True])
        self.assertEqual(named('fn a() { div().children(on.then(|| div().children(self.point_of("a", cx)))).on_click(g) }'), [False])

    def test_the_name_can_be_around_a_condition(self):
        self.assertEqual(named('fn a() { div().children(self.point_of("a", cx)).when(on, |button| { button.on_click(f) }) }'), [True])
        self.assertEqual(named("fn a() { div().when(on, |button| button.on_click(f)) }"), [False])

    def test_a_function_of_the_file_can_give_the_name(self):
        self.assertEqual(named('fn line() -> Div { div().children(self.point_of("a", cx)) }\nfn a() { line().on_click(f) }'), [True])

    def test_two_clicks_on_one_control_count_once(self):
        self.assertEqual(named("fn a() { div().on_mouse_down(Left, f).on_mouse_down(Right, g) }"), [False])

    def test_generic_methods_keep_the_click_on_the_named_control(self):
        self.assertEqual(named('fn a() { div().children(self.point_of("a", cx)).drag_over::<Drag>(f).on_click(g) }'), [True])

    def test_guard_reports_a_planted_control_even_beside_a_named_child(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder)
            (source / "planted.rs").write_text(
                'fn panel() { div()\n'
                '    .child(div().children(self.point_of("child", cx)).on_click(f))\n'
                '    .on_click(g)\n'
                '}\n'
            )
            unnamed, total = unnamed_controls.unnamed_controls(source)
        self.assertEqual(total, 2)
        location = "host/src/planted.rs:3"
        self.assertEqual(unnamed_controls.check(unnamed, {}), [f"{location}: clickable control has no test name"])
        self.assertEqual(unnamed_controls.check(unnamed, {location: "Outside the menu"}), [])
        self.assertEqual(unnamed_controls.check([], {location: "Outside the menu"}), [f"{location}: remove the unused exception"])


if __name__ == "__main__":
    unittest.main()
