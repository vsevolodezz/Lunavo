"""Offline fixtures for release visual QA; never fetch or load a real driver."""
import os
import pathlib
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zlib

import dialog_screens as qa


def png(scene):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag+data))
    width,height=320,240
    color=sum(scene.encode())%256
    raw=(b"\0"+bytes([color,75,120,255])*width)*height
    return (b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",width,height,8,6,0,0,0))
            +chunk(b"IDAT",zlib.compress(raw,0))+chunk(b"IEND",b""))


class DialogScreensTest(unittest.TestCase):
    def run_capture(self, output, duplicate=False, missing=False):
        root=pathlib.Path(output)
        exe=root/"fixture.exe"
        dll=root/"fixture.dll"
        dest=root/"shots"
        def run(args,cwd,env,**kwargs):
            self.assertEqual(env["YAMUSIC_NO_REPORT"],"1")
            self.assertEqual(env["YAMUSIC_AO"],"null")
            self.assertNotIn("LUNAVO_YM_CLIENT_ID",env)
            self.assertNotIn("GH_TOKEN",env)
            if not missing:
                (cwd/".tools"/"preview.png").write_bytes(png("same" if duplicate else args[-1]))
            return subprocess.CompletedProcess(args,0,b"",b"")
        with patch.dict(os.environ,{"LUNAVO_YM_CLIENT_ID":"fixture","GH_TOKEN":"fixture"}):
            qa.capture(exe,dll,dest,runner=run)
        return dest

    def test_six_distinct_screens(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest=self.run_capture(tmp)
            self.assertEqual(len(list(dest.glob("*.png"))),6)

    def test_duplicate_and_missing_are_not_success(self):
        for duplicate,missing,error in [(True,False,ValueError),(False,True,RuntimeError)]:
            with tempfile.TemporaryDirectory() as tmp:
                with self.assertRaises(error):
                    self.run_capture(tmp,duplicate,missing)
                self.assertFalse((pathlib.Path(tmp)/"shots").exists())

    def test_only_graphics_failure_can_fallback(self):
        self.assertEqual(qa.failure_tag(b"glutin error: no context"),"gl-context")
        self.assertEqual(qa.failure_tag(b"panicked at fixture"),"panic")
        with tempfile.TemporaryDirectory() as tmp:
            exe=pathlib.Path(tmp)/"fixture.exe"
            exe.write_bytes(b"fixture")
            dest=pathlib.Path(tmp)/"shots"
            process=subprocess.CompletedProcess([],1,b"",b"panicked at fixture")
            with patch.object(qa,"capture",side_effect=qa.ChildFailure("api-rooms",process)),patch.object(qa,"prepare_software") as software:
                with self.assertRaises(qa.ChildFailure):
                    qa.capture_with_fallback(exe,exe,dest)
                software.assert_not_called()


if __name__=="__main__":
    unittest.main()
