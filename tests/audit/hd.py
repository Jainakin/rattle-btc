"""Write public BIP32 or BIP39 cases for the upstream vector runners."""
import hashlib
import json
import re
import sys
from pathlib import Path
from urllib.request import urlopen

BIPS = "bitcoin/bips/3410119719cea7e2f5703393719aa7e907b9da4c/"


def source(path, digest):
    with urlopen("https://raw.githubusercontent.com/" + path, timeout=30) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Digest mismatch for {path}")
    return data.decode()


def write(name, rows):
    Path(name + ".cases").write_text("\n".join(rows) + "\n", encoding="ascii")


def bip32():
    text = source(BIPS + "bip-0032.mediawiki",
                  "e5e00a8289db2f681052cf24a745320afc225e66b25d1e489a7c884d2fc7f11f")
    first = text.split("===Test vector 1===")[1].split("===Test vector 2===")[0]
    seed = re.search(r"Seed \(hex\): ([0-9a-f]+)", first)[1]
    rows = []
    parent = None
    for chain, pub, prv in re.findall(r"\* Chain (m.*)\n\*\* ext pub: (\w+)\n\*\* ext prv: (\w+)", first):
        path = [int(n) + (2**31 if marker else 0) for n, marker in re.findall(r"/(\d+)(<sub>H</sub>)?", chain)]
        encoded = ",".join(format(i, "x") for i in path) or "-"
        rows.append(f"M {seed} {encoded} ={prv},{pub}")
        if path and path[-1] < 2**31:
            rows.append(f"P {parent.encode().hex()} {path[-1]:x} ={pub}")
        parent = pub
    invalid = text.split("===Test vector 5===")[1]
    checksum = re.search(r"\* (\w+) \(invalid checksum\)", invalid)[1]
    rows += [f"X {checksum.encode().hex()} !Base58", f"M {seed[:-2]} - !SeedLength"]
    write("bip32", rows)
    roots = re.findall(r"\* (\w+) \(zero depth with non-zero", invalid)
    write("bip32-scope", [f"{'X' if k.startswith('xprv') else 'Y'} {k.encode().hex()} !Decode" for k in roots])


def bip39():
    data = source("trezor/python-mnemonic/b57a5ad77a981e743f4167ab2f7927a55c1e82a8/vectors.json",
                  "fa3b937b7cff9c9b8ecd3aa011faeb8d6dd67993174b72326e83f4de8fdb30f8")
    words = source(BIPS + "bip-0039/english.txt",
                   "2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda").splitlines()
    entropy, phrase, seed, _ = json.loads(data)["english"][0]
    indices = [words.index(word) for word in phrase.split()]
    shown = f"12 {indices[-1] % 16} {entropy} " + "".join(f"{i}," for i in indices) + " " + phrase
    material = bytes([len(entropy) // 2]) + bytes.fromhex(entropy) + b"TREZOR"
    wrong = " ".join([words[0]] * 12)
    short = " ".join([words[0]] * 11)
    write("bip39", [
        f"a x{entropy} {shown}",
        f"f x{phrase.encode().hex()} {shown}",
        f"h x{material.hex()} {seed}",
        f"b x{wrong.encode().hex()} error the mnemonic has an invalid checksum",
        f"b x{short.encode().hex()} error mnemonic has an invalid word count: 11. Word count must be 12, 15, 18, 21, or 24",
        f"a x{(b'x' * 17).hex()} error entropy was not between 128-256 bits or not a multiple of 32 bits: 136 bits",
    ])


if __name__ == "__main__":
    {"bip32": bip32, "bip39": bip39}[sys.argv[1]]()
