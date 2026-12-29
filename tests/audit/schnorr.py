import csv
import hashlib
from pathlib import Path
from urllib.request import urlopen

url = "https://raw.githubusercontent.com/bitcoin/bips/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340/test-vectors.csv"
with urlopen(url, timeout=30) as source:
    data = source.read()
assert hashlib.sha256(data).hexdigest() == "34c9d1d9c3a88d524bc80778540dc43f8306ec249a7485293063c376db851c2d"
vectors = list(csv.DictReader(data.decode().splitlines()))
assert len(vectors) == 19
audit = Path("audit")
(audit / "src").mkdir(parents=True)
(audit / "proofs").mkdir()
(audit / "proofs/Lib.antt").write_text("""from RattleGenerated.Prelude use ThisTarget
mod proofs ⦃this_target : ThisTarget⦄ where
from Rattle.core.specs.Lemmas.Auto use auto
pub ruleset default_tactic = (auto)
""")
(audit / "BUILD.bazel").write_text('''load("@rattle//bazel:rules.bzl", "rattle_library", "rattle_test")
rattle_library(name = "public_cases", deps = ["//:rattle_secp256k1", "@rattle//library/std"])
rattle_test(name = "bip340", crate = ":public_cases")
''')
with (audit / "src/lib.rt").open("w") as out:
    print('#![dialect(Rust)]', file=out)
    for row in vectors:
        args = ["&" + str(list(bytes.fromhex(row[key]))) for key in ("public key", "message", "signature")]
        expected = row["verification result"].lower()
        print(f'#[test]\nfn vector_{int(row["index"])}() {{', file=out)
        print(f'    assert!(rattle_secp256k1::schnorr_verify_bip340({", ".join(args)}) == {expected});', file=out)
        print('}', file=out)
