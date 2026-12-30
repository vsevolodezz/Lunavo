"""Supply the iOS compiler with private client configuration, never a tracked header."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

NAMES = ("CLIENT_ID", "CLIENT_SECRET", "CLIENT", "SIGN_CLIENT", "SIGN_KEY", "LYRICS_SIGN_KEY")


def compile_private(command):
    values = {}
    for name in NAMES:
        key = "LUNAVO_YM_" + name
        value = os.environ.get(key, "")
        if not value.strip() or not value.isascii() or not value.isprintable():
            raise SystemExit(f"Missing or invalid build environment variable: {key}")
        # Fixed-length C escapes preserve the bytes, including any quotes/backslashes.
        values[name] = "".join(f"\\{ord(c):03o}" for c in value)
    with tempfile.TemporaryDirectory(prefix="lunavo-build-") as directory:
        path = Path(directory) / "LunavoPrivateConfig.h"
        with open(path, "x", encoding="ascii", opener=lambda p, flags: os.open(p, flags, 0o600)) as header:
            for name, literal in values.items():
                header.write(f'#define YM_{name} @"{literal}"\n')
        # Don't echo lines from the generated header if compilation fails.
        subprocess.run([*command, "-I" + directory, "-fno-caret-diagnostics"], check=True)


if __name__ == "__main__":
    compile_private(sys.argv[1:])
