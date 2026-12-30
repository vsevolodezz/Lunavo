# Lunavo Windows packaging

The installer uses the NSIS 3.11-compatible template, with a per-user Russian-language wizard, Windows AMD64 guard, optional desktop shortcut and explicit-file uninstallation. The interactive finish page offers a checked-by-default «Запустить Lunavo» checkbox; silent setup never launches the app. A new desktop shortcut is selected by default unless the user previously unchecked it. Unchecking the component prevents creation of a new shortcut; existing shortcuts are left unchanged, including those created manually. Existing configuration, cache and saved/offline data are not removed. The installer and application are unsigned.

Use the release build script on Windows with Python 3 and 7-Zip, optionally NSIS:
```powershell
.\build_windows.ps1 -Setup -Compiler "C:\Program Files (x86)\NSIS\makensis.exe"
```

To package already built x64 executable and the exact pinned DLL without rebuilding either:
```sh
python3 packaging/windows/package_release.py --exe /path/lunavo.exe --dll /path/libmpv-2.dll --output target --source-patch /path/Lunavo-Windows-X.Y.Z.patch --setup --makensis makensis
```

The Python recipe verifies that both binaries are AMD64 and that the DLL hash matches the official pinned binary, includes all original notices and license texts, writes the portable ZIP, tests its CRC, and optionally compiles the normal NSIS setup. Omit `--setup` to create only the ZIP. If `--source-patch` is omitted, a source patch adding the committed PC source (shared Rust crates and desktop assets) to an empty directory is included; no historical repository or deleted lines are required; pass the exact patch when packaging an uncommitted build or recreating the shipped setup. The stable desktop version is read from crates/native/Cargo.toml; both package names, source patch name, setup metadata and notices are generated from that same version. The NSIS template accepts /DVERSION=X.Y.Z on Windows or -DVERSION=X.Y.Z on POSIX.

For an in-place update, Setup asks only the client at the fixed per-user install path to save and quit normally, including when hidden in the tray. Older clients also receive a Windows Restart Manager shutdown request. If one refuses, only interactive Setup can offer an explicitly confirmed forced exit of that exact process; silent Setup never forces it. A portable copy in a different folder is not stopped. If a binary is still locked, Setup offers Retry/Cancel before writing any payload files (silent mode fails closed).

The pinned unmodified `libmpv-2.dll` has SHA-256 `0cdea144d82472c0fa7b74e6184d30cbea123d2bcad9f4f8dec9bded4fccb62a`, 123,267,584 bytes. The exact executable/installer hashes for a new build are emitted by the packaging command and release workflow, not carried forward from an older app version. Compiler and packaging timestamps or toolchain differences can change output hashes on rebuild.

## Third-party source availability

The DLL is unmodified, dynamically linked and independently replaceable. Original upstream copyright notices and GPL/LGPL license texts are included in both package formats.

- mpv exact source: https://github.com/mpv-player/mpv/tree/afd386480c27e8556e9fdef503a9ca82ab754d4f
- Windows binary-build release: https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210
- Exact Windows build-script source (verified tag revision): https://github.com/shinchiro/mpv-winbuild-cmake/tree/75033c1e5b207aee88d0c44a5839331ba64dfb5d
- Original binary archive: https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z
- Archive SHA-256: `9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5`
- NSIS 3.11-1 source and notices: https://tracker.debian.org/pkg/nsis and https://nsis.sourceforge.io/

For public redistribution, keep the exact corresponding source available alongside the released binaries in accordance with the applicable GPL/LGPL terms. The upstream references identify the pinned mpv revision and original Windows build; the complete transitive dependency source set was not independently reconstructed here.
