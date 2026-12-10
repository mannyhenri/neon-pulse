"""AC-6: `neon-lab validate` accepts a valid metrics record and rejects invalid ones with the failing JSON path."""
import copy as copymod
import json
import re
import unittest

from _harness import BIN, build, lab_copy, records, run, single_new_record


class AC6ValidateMetrics(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_validate(self):
        repo = lab_copy(self)
        before = records(repo, "PUL-02")
        r = run(["./run.sh", "pul-02"], repo, timeout=1800)
        self.assertEqual(r.returncode, 0, r.out)
        _, good = single_new_record(self, repo, "PUL-02", before)
        self.assertEqual(good["epic"], "PUL-02")

        tmp = repo.parent

        def check(name, record):
            p = tmp / name
            p.write_text(json.dumps(record))
            return run([BIN, "validate", p], repo, timeout=60)

        ok = check("a.json", good)
        self.assertEqual(ok.returncode, 0, ok.out)

        bad_enum = copymod.deepcopy(good)
        bad_enum["epic"] = "PUL-09"
        r = check("b.json", bad_enum)
        self.assertNotEqual(r.returncode, 0, r.out)
        self.assertIn("epic", r.out)

        missing = copymod.deepcopy(good)
        del missing["epic"]
        r = check("c.json", missing)
        self.assertNotEqual(r.returncode, 0, r.out)
        self.assertIn("epic", r.out)

        bad_value = copymod.deepcopy(good)
        bad_value["metrics"][0]["value"] = "fast"
        r = check("d.json", bad_value)
        self.assertNotEqual(r.returncode, 0, r.out)
        self.assertIsNotNone(re.search(r"metrics\W{0,3}0\W{0,3}value", r.out), r.out)


if __name__ == "__main__":
    unittest.main()
