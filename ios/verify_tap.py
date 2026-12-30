"""Check packed MediaToolbox callbacks in the Windows-linked arm64 IPA."""
from pathlib import Path
import os
import struct
import subprocess
import zipfile

root = Path(__file__).resolve().parents[1]
llvm = Path(os.environ.get("LLVM_BIN", root.parent / ".tools/mingw/bin"))
exe = root / "target/iphone/Lunavo"
with zipfile.ZipFile(root / "target/Lunavo-unsigned.ipa") as archive:
    data = archive.read("Payload/Lunavo.app/Lunavo")
assert data == exe.read_bytes()
symbols = {}
for line in subprocess.check_output([llvm / "llvm-nm.exe", exe], text=True).splitlines():
    parts = line.split()
    if len(parts) == 3:
        symbols[parts[2]] = int(parts[0], 16)
# Windows ld64.lld emits DYLD_CHAINED_PTR_64 with a low 36-bit target.
offset = symbols["_attachEQ.callbacks"] - 0x100000000
fields = struct.unpack_from("<I6Q", data, offset)
assert fields[:2] == (0, 0) and fields[5] == 0
for index, name in [(2, "_initEQ"), (3, "_freeEQ"), (4, "_prepareEQ"), (6, "_processEQ")]:
    assert fields[index] & ((1 << 36) - 1) == symbols[name], name
print("IPA callback offsets OK")
