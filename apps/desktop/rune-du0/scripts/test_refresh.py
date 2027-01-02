import unittest
from verify_refresh import verify


class RefreshTests(unittest.TestCase):
    def test_recalculate_before_accepting(self):
        lines = []
        for r in range(1, 4):
            lines.extend([f"DU2_SAMPLE round={r} i={i} us={101-i}" for i in range(1, 101)])
            lines.append(f"DU2_HEADLESS round={r} n=100 p50_us=50 p95_us=95 p99_us=99 close_us=0")
        self.assertEqual(len(verify(lines)), 300)
        for bad in [lines[:-1], lines[1:], lines + lines[:1],
                    [lines[1], *lines[1:]], [lines[0] + " leak", *lines[1:]],
                    [*lines[:-1], lines[-1].replace("95_us=95", "95_us=96")]]:
            with self.assertRaises(ValueError):
                verify(bad)


if __name__ == "__main__":
    unittest.main()
