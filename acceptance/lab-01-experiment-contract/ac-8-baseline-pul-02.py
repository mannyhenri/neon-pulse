"""AC-8: `./run.sh pul-02` round-trips a seeded raw byte payload byte-identically and writes a schema-valid record."""
import unittest

from _harness import BIN, build, lab_copy, metric, records, run, single_new_record


class AC8BaselinePul02(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_pul_02(self):
        repo = lab_copy(self)
        before = records(repo, "PUL-02")
        r = run(["./run.sh", "pul-02"], repo, timeout=1800)
        self.assertEqual(r.returncode, 0, r.out)

        path, rec = single_new_record(self, repo, "PUL-02", before)
        v = run([BIN, "validate", path], repo, timeout=60)
        self.assertEqual(v.returncode, 0, v.out)
        self.assertEqual(rec["run_id"], path.stem)
        self.assertEqual(rec["epic"], "PUL-02")
        self.assertEqual(rec["status"], "pass")

        self.assertEqual(metric(self, rec, "raw_bytes")["value"], 4194304)
        self.assertEqual(metric(self, rec, "roundtrip_equal")["value"], 1)
        self.assertGreaterEqual(metric(self, rec, "encode_ms")["value"], 0)
        self.assertGreaterEqual(metric(self, rec, "decode_ms")["value"], 0)


if __name__ == "__main__":
    unittest.main()
