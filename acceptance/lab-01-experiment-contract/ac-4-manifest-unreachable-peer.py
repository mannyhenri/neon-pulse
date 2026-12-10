"""AC-4: an unreachable peer is recorded as "unreachable" and the manifest still succeeds within 30 s."""
import json
import tempfile
import unittest
from pathlib import Path

from _harness import BIN, REPO, build, run


class AC4UnreachablePeer(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_unreachable_peer(self):
        out = Path(tempfile.mkdtemp(prefix="neonlab-ac4-"))
        # 203.0.113.0/24 is TEST-NET-3: never routable, so the peer is always unreachable.
        r = run([BIN, "manifest", "--out", out, "--peers", "203.0.113.1"], REPO, timeout=30)
        self.assertEqual(r.returncode, 0, r.out)

        files = sorted(out.glob("*.json"))
        self.assertEqual(len(files), 1, "expected one manifest, got %r" % files)
        v = run([BIN, "validate", files[0]], REPO, timeout=60)
        self.assertEqual(v.returncode, 0, v.out)

        m = json.loads(files[0].read_text())
        self.assertEqual(
            m["network"]["peers"],
            [{"host": "203.0.113.1", "status": "unreachable",
              "iperf3_throughput_mbps": None, "ping_rtt_ms": None}],
        )


if __name__ == "__main__":
    unittest.main()
