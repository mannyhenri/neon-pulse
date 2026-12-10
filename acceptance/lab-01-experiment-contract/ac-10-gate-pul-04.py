"""AC-10: the PUL-04 gate passes only when valid, passing PUL-01 and PUL-02 records exist for the current contract."""
import json
import shutil
import unittest

from _harness import BIN, build, lab_copy, records, run, single_new_record


class AC10GatePul04(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def gate(self, repo, expect_ok):
        before = records(repo, "PUL-04")
        r = run(["./run.sh", "pul-04"], repo, timeout=1800)
        if expect_ok:
            self.assertEqual(r.returncode, 0, r.out)
        else:
            self.assertNotEqual(r.returncode, 0, r.out)
        path, rec = single_new_record(self, repo, "PUL-04", before)
        v = run([BIN, "validate", path], repo, timeout=60)
        self.assertEqual(v.returncode, 0, v.out)
        self.assertEqual(rec["epic"], "PUL-04")
        return r, rec

    def test_gate(self):
        base = lab_copy(self)
        before = records(base, "PUL-04")
        r = run(["./run.sh", "all"], base, timeout=5400)
        self.assertEqual(r.returncode, 0, r.out)
        _, rec = single_new_record(self, base, "PUL-04", before)
        self.assertEqual(rec["status"], "pass")

        # PUL-02 records missing -> gate fails and names PUL-02.
        missing = lab_copy(self, base)
        shutil.rmtree(str(missing / "results" / "metrics" / "PUL-02"))
        r, rec = self.gate(missing, expect_ok=False)
        self.assertEqual(rec["status"], "fail")
        self.assertIn("PUL-02", r.out)

        # PUL-01 records carry a different contract_sha256 -> gate fails and names PUL-01.
        stale = lab_copy(self, base)
        pul01 = sorted(records(stale, "PUL-01"))
        self.assertTrue(pul01)
        for p in pul01:
            rec01 = json.loads(p.read_text())
            self.assertNotEqual(rec01["contract_sha256"], "0" * 64)
            rec01["contract_sha256"] = "0" * 64
            p.write_text(json.dumps(rec01))
        r, rec = self.gate(stale, expect_ok=False)
        self.assertEqual(rec["status"], "fail")
        self.assertIn("PUL-01", r.out)


if __name__ == "__main__":
    unittest.main()
