"""Tests for the zh_TW converter's review-preservation guard."""
from __future__ import annotations

import json
import sys
import tempfile
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import convert_zh_tw


class IdentityConverter:
    def convert(self, text: str) -> str:
        return text


class ConvertZhTwTests(unittest.TestCase):
    def test_source_mismatch_aborts_before_deleting_reviewed_files(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source_dir = root / "packs" / "zh_CN" / "strings"
            target_dir = root / "packs" / "zh_TW" / "strings"
            source_dir.mkdir(parents=True)
            target_dir.mkdir(parents=True)
            target_file = target_dir / "catalog.jsonl"
            original = json.dumps(
                {
                    "key": "sample",
                    "source": "Old English",
                    "target": "已審查譯文",
                    "status": "reviewed",
                },
                ensure_ascii=False,
            ) + "\n"
            target_file.write_text(original, encoding="utf-8")
            source_file = source_dir / "catalog.jsonl"
            source_file.write_text(
                json.dumps(
                    {
                        "key": "sample",
                        "source": "New English",
                        "target": "新译文",
                        "status": "reviewed",
                    },
                    ensure_ascii=False,
                )
                + "\n",
                encoding="utf-8",
            )
            old_root = convert_zh_tw.ROOT
            old_opencc = sys.modules.get("opencc")
            fake_opencc = types.SimpleNamespace(OpenCC=lambda _name: IdentityConverter())
            sys.modules["opencc"] = fake_opencc
            convert_zh_tw.ROOT = root
            try:
                with self.assertRaises(SystemExit):
                    convert_zh_tw.main()
            finally:
                convert_zh_tw.ROOT = old_root
                if old_opencc is None:
                    del sys.modules["opencc"]
                else:
                    sys.modules["opencc"] = old_opencc
            self.assertEqual(target_file.read_text(encoding="utf-8"), original)
            self.assertEqual(list(target_dir.glob("*.jsonl")), [target_file])

    def test_matching_reviewed_entry_is_preserved(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source_dir = root / "zh_CN"
            target_dir = root / "zh_TW"
            source_dir.mkdir()
            target_dir.mkdir()
            entry = {
                "key": "sample",
                "source": "Same English",
                "target": "已審查譯文",
                "status": "reviewed",
            }
            line = json.dumps(entry, ensure_ascii=False) + "\n"
            (source_dir / "catalog.jsonl").write_text(line, encoding="utf-8")
            (target_dir / "catalog.jsonl").write_text(line, encoding="utf-8")
            preserved = convert_zh_tw.load_preserved(target_dir)
            rendered, count, preserved_count = convert_zh_tw.render_pack(
                source_dir, preserved, IdentityConverter(), []
            )
            self.assertEqual(count, 1)
            self.assertEqual(preserved_count, 1)
            self.assertEqual(rendered["catalog.jsonl"], line)

    def test_missing_reviewed_key_aborts_before_deleting_target_files(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source_dir = root / "packs" / "zh_CN" / "strings"
            target_dir = root / "packs" / "zh_TW" / "strings"
            source_dir.mkdir(parents=True)
            target_dir.mkdir(parents=True)
            target_file = target_dir / "catalog.jsonl"
            original = json.dumps(
                {
                    "key": "old-key",
                    "source": "Old English",
                    "target": "已審查譯文",
                    "status": "reviewed",
                },
                ensure_ascii=False,
            ) + "\n"
            target_file.write_text(original, encoding="utf-8")
            (source_dir / "catalog.jsonl").write_text(
                json.dumps(
                    {
                        "key": "renamed-key",
                        "source": "Old English",
                        "target": "新译名",
                        "status": "reviewed",
                    },
                    ensure_ascii=False,
                )
                + "\n",
                encoding="utf-8",
            )
            old_root = convert_zh_tw.ROOT
            old_opencc = sys.modules.get("opencc")
            fake_opencc = types.SimpleNamespace(OpenCC=lambda _name: IdentityConverter())
            sys.modules["opencc"] = fake_opencc
            convert_zh_tw.ROOT = root
            try:
                with self.assertRaises(SystemExit):
                    convert_zh_tw.main()
            finally:
                convert_zh_tw.ROOT = old_root
                if old_opencc is None:
                    del sys.modules["opencc"]
                else:
                    sys.modules["opencc"] = old_opencc
            self.assertEqual(target_file.read_text(encoding="utf-8"), original)
            self.assertEqual(list(target_dir.glob("*.jsonl")), [target_file])


if __name__ == "__main__":
    unittest.main()
