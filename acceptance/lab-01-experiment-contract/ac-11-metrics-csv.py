"""AC-11: each baseline appends one CSV row per metric to results/metrics/metrics.csv under a fixed header."""
import csv
import io
import unittest

from _harness import CSV_HEADER, build, lab_copy, records, run, single_new_record


class AC11MetricsCsv(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_csv_append(self):
        repo = lab_copy(self)
        csv_path = repo / "results" / "metrics" / "metrics.csv"
        before_lines = csv_path.read_text().splitlines() if csv_path.is_file() else []
        before = records(repo, "PUL-02")

        r = run(["./run.sh", "pul-02"], repo, timeout=1800)
        self.assertEqual(r.returncode, 0, r.out)
        _, rec = single_new_record(self, repo, "PUL-02", before)

        after_lines = csv_path.read_text().splitlines()
        self.assertEqual(after_lines[0], CSV_HEADER)
        self.assertEqual(after_lines.count(CSV_HEADER), 1)
        if before_lines:
            self.assertEqual(after_lines[: len(before_lines)], before_lines, "existing rows were rewritten")
            new_lines = after_lines[len(before_lines):]
        else:
            new_lines = after_lines[1:]
        self.assertEqual(len(new_lines), 4, new_lines)

        rows = list(csv.DictReader(io.StringIO("\n".join([CSV_HEADER] + new_lines))))
        self.assertEqual({row["metric"] for row in rows},
                         {"raw_bytes", "encode_ms", "decode_ms", "roundtrip_equal"})
        for row in rows:
            self.assertEqual(row["epic"], "PUL-02")
            self.assertEqual(row["run_id"], rec["run_id"])
            self.assertIsNone(row.get(None), "row has extra columns: %r" % row)


if __name__ == "__main__":
    unittest.main()
