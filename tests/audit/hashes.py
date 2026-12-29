import hashlib
import sys
from pathlib import Path

name = sys.argv[1]
with Path(name + ".cases").open("w") as cases:
    for size in [0, 1, 55, 56, 63, 64, 65, 111, 112, 127, 128, 129]:
        data = bytes(size)
        if name == "sha2":
            print("s 1 0 0", size, hashlib.sha256(data).hexdigest(), file=cases)
            print("s 3 0 0", size, hashlib.sha512(data).hexdigest(), file=cases)
        else:
            print("s 0 0", size, hashlib.new("ripemd160", data).hexdigest(), file=cases)
