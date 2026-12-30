"""Regression for compile-time NSIS Windows path splitting and UTF-8 detection."""
import codecs
import ntpath
from pathlib import Path, PureWindowsPath
import re
import tempfile
import unittest
from package_release import release_version

TEMPLATE = Path(__file__).with_name("LunavoInstaller.nsi")
EXPECTED = {
    "payload/lunavo.exe", "payload/libmpv-2.dll", "payload/README.md",
    "payload/BUILD-AND-NOTICES.txt", "payload/INSTALLER-NOTICES.txt",
    "payload/licenses/LICENSE-LunavoSymbols.txt",
    "payload/licenses/mpv-Copyright.txt", "payload/licenses/mpv-LICENSE.LGPL.txt",
    "payload/licenses/mpv-LICENSE.GPL.txt", "payload/licenses/nsis-Copyright.txt",
    "payload/source/Lunavo-Windows-${VERSION}.patch", "LunavoInstaller.nsi", "lunavo.ico",
}


class InstallerPaths(unittest.TestCase):
    def test_windows_compiler_paths_and_encoding(self):
        raw = TEMPLATE.read_bytes()
        self.assertTrue(raw.startswith(codecs.BOM_UTF8))
        template = raw.decode("utf-8-sig").replace("\r\n", "\n")
        self.assertIn("Установка Lunavo", template)
        self.assertIn("${VERSION}", template)
        for version in (release_version(), "12.34.56"):
            with self.subTest(version=version):
                self.check_paths(template.replace("${VERSION}", version), version)

    def test_interactive_finish_launch_and_desktop_option(self):
        script = TEMPLATE.read_text(encoding="utf-8-sig")
        page = script.split("!insertmacro MUI_PAGE_INSTFILES", 1)[1].split(
            "!insertmacro MUI_PAGE_FINISH", 1)[0]
        self.assertIn(r'!define MUI_FINISHPAGE_RUN "$INSTDIR\lunavo.exe"', page)
        self.assertIn('!define MUI_FINISHPAGE_RUN_TEXT "Запустить Lunavo"', page)
        self.assertIn("!define MUI_FINISHPAGE_RUN_FUNCTION LaunchLunavo", page)
        self.assertNotIn("MUI_FINISHPAGE_RUN_NOTCHECKED", page)
        launch = script.split("Function LaunchLunavo", 1)[1].split("FunctionEnd", 1)[0]
        self.assertLess(launch.index("IfSilent done"), launch.index("Exec "))
        self.assertIn(r"""Exec '"$INSTDIR\lunavo.exe"'""", launch)

        # A normal section is selected and editable by default, unlike Section /o.
        section = script.split('Section "Ярлык на рабочем столе" DesktopLink', 1)[1].split(
            "SectionEnd", 1)[0]
        self.assertNotIn("SectionIn RO", section)
        self.assertIn(r'${IfNot} ${FileExists} "$DESKTOP\Lunavo.lnk"', section)
        self.assertLess(section.index("FileExists"), section.index("CreateShortcut"))
        self.assertNotIn("Delete ", section)
        restore = script.split("Function RestoreDesktopShortcutChoice", 1)[1].split(
            "FunctionEnd", 1)[0]
        self.assertIn('ReadRegDWORD $0 HKCU "${ARP}" "DesktopShortcutSelected"', restore)
        self.assertIn("${AndIf} $0 = 0", restore)
        self.assertIn("!insertmacro UnselectSection ${DesktopLink}", restore)
        success = script.split("Function .onInstSuccess", 1)[1].split("FunctionEnd", 1)[0]
        self.assertIn("${SectionIsSelected} ${DesktopLink}", success)
        for value in (0, 1):
            self.assertIn(f'WriteRegDWORD HKCU "${{ARP}}" "DesktopShortcutSelected" {value}', success)
        self.assertNotIn("Exec ", success)

    def check_paths(self, script, version):
        expected = {p.replace("${VERSION}", version) for p in EXPECTED}
        operands = re.findall(r'^\s*File "([^"]+)"\s*$', script, re.M)
        self.assertEqual(len(operands), len(expected))
        with tempfile.TemporaryDirectory() as name:
            staged = Path(name)
            for path in expected:
                fixture = staged.joinpath(*path.split("/"))
                fixture.parent.mkdir(parents=True, exist_ok=True)
                fixture.write_bytes(b"synthetic fixture")
            actual = set()
            for operand in operands:
                self.assertNotIn("/", operand, "Windows NSIS File uses backslash separators")
                win = PureWindowsPath(operand)
                self.assertFalse(win.is_absolute())
                self.assertTrue(staged.joinpath(*win.parts).is_file(), operand)
                actual.add(win.as_posix())
            self.assertEqual(actual, expected)
        outfile = re.search(r'^OutFile "([^"]+)"$', script, re.M).group(1)
        self.assertNotIn("/", outfile)
        self.assertEqual(ntpath.normpath(ntpath.join(r"C:\release\stage", outfile)),
                         rf"C:\release\Lunavo-{version}-x64-setup.exe")


if __name__ == "__main__":
    unittest.main()
