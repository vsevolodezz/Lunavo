"""Run the shipping NSIS update preflight against isolated Windows processes."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

TEMPLATE = Path(__file__).with_name("LunavoInstaller.nsi")

# Same title and executable name in both directories. Neither window is visible.
# Record ENDSESSION_CLOSEAPP so a forced kill cannot accidentally pass the test.
FIXTURE = r"""
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;
class Hidden : Form {
    string dir = AppDomain.CurrentDomain.BaseDirectory;
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    static extern IntPtr RemoveProp(IntPtr hwnd, string key);
    protected override void WndProc(ref Message m) {
        if (m.Msg == 0x10) {
            if (RemoveProp(Handle,"Lunavo.QuitForUpdate") != IntPtr.Zero) {
                File.WriteAllText(Path.Combine(dir,"orderly-exit"), "cooperative");
                Application.ExitThread();
            } else Hide(); // ordinary close must go to the tray
            return;
        }
        if (m.Msg == 0x11) { m.Result = new IntPtr(1); return; }
        if (m.Msg == 0x16 && m.WParam != IntPtr.Zero && (m.LParam.ToInt64() & 1) != 0) {
            File.WriteAllText(Path.Combine(dir,"orderly-exit"), "restart-manager");
            Application.ExitThread(); return;
        }
        base.WndProc(ref m);
    }
    [STAThread] static void Main() {
        using (var form = new Hidden()) {
            form.Text = "Lunavo";
            var hwnd = form.Handle;
            File.WriteAllText(Path.Combine(form.dir,"ready"), "");
            Application.Run();
        }
    }
}
"""


def preflight():
    script = TEMPLATE.read_text(encoding="utf-8-sig")
    body = script[script.index("Function CloseInstalledLunavo"):script.index("Function .onInit")]
    entry = script.split("  SectionIn RO\n", 1)[1].split("  ClearErrors", 1)[0]
    return body, entry


class InstallerShutdown(unittest.TestCase):
    def test_preflight_guards_both_binaries_before_any_writes(self):
        _, entry = preflight()
        self.assertEqual([line.strip() for line in entry.splitlines() if line.strip()], [
            "Call CloseInstalledLunavo",
            r'!insertmacro CheckUnlocked "$INSTDIR\lunavo.exe"',
            r'!insertmacro CheckUnlocked "$INSTDIR\libmpv-2.dll"',
        ])

    @unittest.skipUnless(os.name == "nt" and os.environ.get("LUNAVO_NSIS"),
                         "requires Windows and LUNAVO_NSIS=path to makensis.exe")
    def test_hidden_installed_process_exits_other_copy_and_data_survive(self):
        import ctypes
        from ctypes import wintypes
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            installed, portable = root / "installed", root / "portable"
            installed.mkdir(); portable.mkdir()
            (root / "hidden.cs").write_text(FIXTURE)
            csc = Path(os.environ["WINDIR"]) / r"Microsoft.NET\Framework64\v4.0.30319\csc.exe"
            subprocess.run([csc, "/nologo", "/target:winexe", "/r:System.Windows.Forms.dll",
                            "/out:" + str(installed / "lunavo.exe"), root / "hidden.cs"], check=True)
            shutil.copyfile(installed / "lunavo.exe", portable / "lunavo.exe")
            # Exercise the real shipping calls; no user installation, shortcuts, registry
            # or profile. Write a sentinel only after both lock checks succeed.
            body, entry = preflight()
            (root / "probe.nsi").write_text(
                'Unicode true\nRequestExecutionLevel user\nName "Probe"\nOutFile "probe.exe"\n'
                '!include "LogicLib.nsh"\n' + body + 'Section\n'
                '  StrCpy $INSTDIR "$EXEDIR\\installed"\n' + entry +
                '  FileOpen $0 "$INSTDIR\\ready-to-write" w\n  FileClose $0\nSectionEnd\n',
                encoding="utf-8-sig")
            subprocess.run([os.environ["LUNAVO_NSIS"], "/V2", "probe.nsi"], cwd=root, check=True)
            procs = []
            try:
                for path in (portable, installed):
                    procs.append(subprocess.Popen([path / "lunavo.exe"], cwd=path))
                    deadline = time.monotonic() + 10
                    while not (path / "ready").exists() and time.monotonic() < deadline:
                        time.sleep(.05)
                    self.assertTrue((path / "ready").is_file(), path)
                subprocess.run([root / "probe.exe", "/S"], check=True, timeout=55)
                self.assertEqual(procs[1].wait(timeout=3), 0)
                self.assertEqual((installed / "orderly-exit").read_text(), "cooperative")
                self.assertTrue((installed / "ready-to-write").is_file())
                self.assertIsNone(procs[0].poll(), "unrelated portable copy was closed")

                (installed / "ready-to-write").unlink()
                dll = installed / "libmpv-2.dll"
                dll.write_bytes(b"fixture DLL")
                k32 = ctypes.WinDLL("kernel32", use_last_error=True)
                k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                                           wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
                k32.CreateFileW.restype = wintypes.HANDLE
                k32.CloseHandle.argtypes = [wintypes.HANDLE]
                handle = k32.CreateFileW(str(dll), 0x80000000, 0, None, 3, 0x80, None)
                self.assertNotEqual(handle, ctypes.c_void_p(-1).value)
                try:
                    failed = subprocess.run([root / "probe.exe", "/S"], timeout=55)
                    self.assertEqual(failed.returncode, 2)
                    self.assertFalse((installed / "ready-to-write").exists())
                    self.assertIsNone(procs[0].poll())
                finally:
                    k32.CloseHandle(handle)
                subprocess.run([root / "probe.exe", "/S"], check=True, timeout=55)
                self.assertTrue((installed / "ready-to-write").is_file())
                self.assertEqual(dll.read_bytes(), b"fixture DLL")
            finally:
                for proc in procs:
                    if proc.poll() is None:
                        proc.terminate(); proc.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
