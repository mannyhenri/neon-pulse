"""AC-3: `neon-lab manifest --out <tmpdir>` on Mannys-Mac-Pro.local writes a schema-valid local manifest."""
import json
import tempfile
import unittest
from datetime import datetime
from pathlib import Path

from _harness import BIN, HEX40, REPO, RFC3339, build, run


class AC3ManifestLocal(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_local_manifest(self):
        out = Path(tempfile.mkdtemp(prefix="neonlab-ac3-"))
        r = run([BIN, "manifest", "--out", out], REPO, timeout=120)
        self.assertEqual(r.returncode, 0, r.out)

        f = out / "Mannys-Mac-Pro.local.json"
        self.assertTrue(f.is_file(), "missing %s; dir has %r" % (f, list(out.iterdir())))
        v = run([BIN, "validate", f], REPO, timeout=60)
        self.assertEqual(v.returncode, 0, v.out)

        m = json.loads(f.read_text())
        self.assertEqual(m["hostname"], "Mannys-Mac-Pro.local")
        self.assertEqual(m["os"]["name"], "macos")
        self.assertEqual(m["os"]["arch"], "x86_64")
        self.assertIsInstance(m["ram_bytes"], int)
        self.assertGreater(m["ram_bytes"], 0)
        self.assertIsInstance(m["cpu"]["model"], str)
        self.assertTrue(m["cpu"]["model"].strip())
        self.assertIsNotNone(HEX40.fullmatch(m["git_rev"]), m["git_rev"])
        self.assertIsNotNone(RFC3339.fullmatch(m["collected_at"]), m["collected_at"])
        ts = datetime.fromisoformat(m["collected_at"].replace("Z", "+00:00"))
        self.assertIsNotNone(ts.tzinfo)

        loop = m["network"]["loopback"]
        self.assertIsInstance(loop["iperf3_throughput_mbps"], (int, float))
        self.assertGreater(loop["iperf3_throughput_mbps"], 0)
        self.assertIsInstance(loop["ping_rtt_ms"], (int, float))
        self.assertGreaterEqual(loop["ping_rtt_ms"], 0)
        self.assertIsInstance(m["tool_versions"]["iperf3"], str)
        self.assertTrue(m["tool_versions"]["iperf3"].strip())
        self.assertEqual(m["network"]["peers"], [])


if __name__ == "__main__":
    unittest.main()
