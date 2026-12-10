"""AC-7: `./run.sh pul-01` measures plain TCP loopback throughput and writes a schema-valid record."""
import unittest

from _harness import BIN, build, lab_copy, metric, records, run, single_new_record


class AC7BaselinePul01(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_pul_01(self):
        repo = lab_copy(self)
        before = records(repo, "PUL-01")
        r = run(["./run.sh", "pul-01"], repo, timeout=1800)
        self.assertEqual(r.returncode, 0, r.out)

        path, rec = single_new_record(self, repo, "PUL-01", before)
        v = run([BIN, "validate", path], repo, timeout=60)
        self.assertEqual(v.returncode, 0, v.out)
        self.assertEqual(rec["run_id"], path.stem)
        self.assertEqual(rec["epic"], "PUL-01")
        self.assertEqual(rec["status"], "pass")

        tput = metric(self, rec, "tcp_loopback_throughput_mbps")
        self.assertGreater(tput["value"], 0)
        self.assertEqual(tput["unit"], "Mbit/s")
        rtt = metric(self, rec, "tcp_loopback_rtt_ms")
        self.assertGreater(rtt["value"], 0)
        self.assertEqual(rtt["unit"], "ms")


if __name__ == "__main__":
    unittest.main()
