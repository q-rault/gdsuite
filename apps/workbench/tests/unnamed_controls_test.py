"""tools/unnamed_controls.py, on small pieces of source."""
from pathlib import Path
import sys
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

    def test_the_name_can_be_around_a_condition(self):
        self.assertEqual(named('fn a() { div().children(self.point_of("a", cx)).when(on, |button| { button.on_click(f) }) }'), [True])
        self.assertEqual(named("fn a() { div().when(on, |button| button.on_click(f)) }"), [False])

    def test_a_function_of_the_file_can_give_the_name(self):
        self.assertEqual(named('fn line() -> Div { div().children(self.point_of("a", cx)) }\nfn a() { line().on_click(f) }'), [True])

    def test_two_clicks_on_one_control_count_once(self):
        self.assertEqual(named("fn a() { div().on_mouse_down(Left, f).on_mouse_down(Right, g) }"), [False])


if __name__ == "__main__":
    unittest.main()
