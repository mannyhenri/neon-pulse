"""AC-5: `neon-lab contract verify` accepts the committed contract and rejects a changed seed."""
import unittest

from _harness import BIN, HEX40, REPO, build, lab_copy, load_toml, run


class AC5ContractVerify(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        build()

    def test_committed_contract_is_intact(self):
        tracked = run(["git", "ls-files", "--error-unmatch", "contract/experiment.toml"], REPO, timeout=60)
        self.assertEqual(tracked.returncode, 0, "contract file is not committed:\n" + tracked.out)

        c = load_toml(REPO / "contract" / "experiment.toml")
        self.assertIsNotNone(HEX40.fullmatch(c["git_rev"]), c["git_rev"])
        self.assertEqual(c["seed"], 1234)

        r = run([BIN, "contract", "verify"], REPO, timeout=60)
        self.assertEqual(r.returncode, 0, r.out)

    def test_changed_seed_rejected(self):
        copy = lab_copy(self)
        contract = copy / "contract" / "experiment.toml"
        text = contract.read_text()
        self.assertIn("seed = 1234", text)
        contract.write_text(text.replace("seed = 1234", "seed = 1235"))

        r = run([BIN, "contract", "verify"], copy, timeout=60)
        self.assertNotEqual(r.returncode, 0, r.out)
        self.assertIn("seed", r.out)


if __name__ == "__main__":
    unittest.main()
