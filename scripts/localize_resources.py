#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Localize a VMware resource-only language DLL.

VMware ships resource satellites such as messages/ja/vmui-ja.dll.  Older
dialogs and the XUI page list read strings and dialog templates from these
modules.  This script extracts the resources with windres, translates only
resource text (dialog/menu/string-table literals), and compiles a new
resource-only DLL for the requested locale.

The Japanese satellite is used as the structural template; its icons, PNGs
and XUI layout are preserved verbatim.  Requires MinGW windres/gcc and network
access for machine translation.
"""
from __future__ import annotations

import argparse
import html
import json
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

JAPANESE = re.compile(r"[\u3040-\u30ff\u3400-\u9fff]")
SPEC_RE = re.compile(
    r"%(?:\d+\$)?[-+#0' ]*(?:\d+|\*)?(?:\.(?:\d+|\*))?"
    r"(?:I64|I32|hh|h|ll|l|L|q|j|z|t|w)?[diouxXeEfFgGaAcCsSpn]"
)
LITERAL_RE = re.compile(r'L"((?:[^"\\]|\\.)*)"')
ACCEL_RE = re.compile(r"\(&[A-Za-z0-9]\)")

EXACT_JA = {
    "キャンセル": ("取消", "取消"),
    "ヘルプ": ("帮助", "說明"),
    "ワークスペース": ("工作区", "工作區"),
    "ホットキー": ("热键", "熱鍵"),
    "入力": ("输入", "輸入"),
    "ディスプレイ": ("显示", "顯示"),
    "アップデート": ("更新", "更新"),
    "フィードバック": ("反馈", "意見反應"),
    "共有仮想マシン": ("共享虚拟机", "共用虛擬機器"),
    "メモリ": ("内存", "記憶體"),
    "優先順位": ("优先级", "優先順序"),
    "デバイス": ("设备", "裝置"),
    "エラー": ("错误", "錯誤"),
    "高": ("高", "高"),
    "低": ("低", "低"),
    "標準": ("标准", "標準"),
    "ダイアログ": ("对话框", "對話方塊"),
    "OK": ("确定", "確定"),
    "USB": ("USB", "USB"),
}


def decode_rc(value: str) -> str:
    out = []
    i = 0
    while i < len(value):
        if value[i] == "\\":
            if i + 1 >= len(value):
                out.append("\\")
                break
            marker = value[i + 1]
            if marker == "x" and i + 5 < len(value):
                try:
                    out.append(chr(int(value[i + 2:i + 6], 16)))
                    i += 6
                    continue
                except ValueError:
                    pass
            if marker in "01234567" and i + 3 < len(value):
                try:
                    out.append(chr(int(value[i + 1:i + 4], 8)))
                    i += 4
                    continue
                except ValueError:
                    pass
            mapping = {"n": "\n", "r": "\r", "t": "\t", '"': '"', "\\": "\\"}
            out.append(mapping.get(marker, marker))
            i += 2
            continue
        out.append(value[i])
        i += 1
    return "".join(out)


def encode_rc(value: str) -> str:
    units = []
    for char in value:
        code = ord(char)
        if code > 0xFFFF:
            code -= 0x10000
            units.append(0xD800 + (code >> 10))
            units.append(0xDC00 + (code & 0x3FF))
        else:
            units.append(code)
    return 'L"' + "".join(f"\\x{unit:04x}" for unit in units) + '"'


GOOGLE_BLOCKED = False


def gtx(text: str, target: str, retries: int = 4) -> str:
    """Translate with Google, falling back to MyMemory when rate limited."""
    global GOOGLE_BLOCKED
    if not GOOGLE_BLOCKED:
        url = (
            "https://translate.googleapis.com/translate_a/single"
            f"?client=gtx&sl=ja&tl={target}&dt=t&q={urllib.parse.quote(text)}"
        )
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
            with urllib.request.urlopen(request, timeout=45) as response:
                payload = json.loads(response.read().decode("utf-8"))
            return "".join(segment[0] for segment in payload[0] if segment and segment[0])
        except urllib.error.HTTPError as error:
            if error.code == 429:
                GOOGLE_BLOCKED = True
        except Exception:
            pass
    pair = "ja|zh-CN" if target == "zh-CN" else "ja|zh-TW"
    delay = 1.2
    for attempt in range(retries):
        try:
            url = (
                "https://api.mymemory.translated.net/get?q="
                + urllib.parse.quote(text)
                + "&langpair="
                + urllib.parse.quote(pair)
            )
            request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
            with urllib.request.urlopen(request, timeout=45) as response:
                payload = json.loads(response.read().decode("utf-8"))
            translated = payload.get("responseData", {}).get("translatedText", "")
            if translated and "MYMEMORY WARNING" not in translated.upper():
                return html.unescape(translated)
        except Exception:
            pass
        time.sleep(delay)
        delay *= 2
    raise RuntimeError(f"translation failed for {text[:40]!r}")


def translate_text(text: str, locale: str, cache: dict, cache_path: Path, sleep: float) -> str:
    if text in cache:
        return cache[text]
    if text in EXACT_JA:
        result = EXACT_JA[text][0 if locale == "zh_CN" else 1]
        cache[text] = result
        return result
    tokens = []
    protected = text

    def token(value: str) -> str:
        tokens.append(value)
        return f"__V{len(tokens) - 1}__"

    protected = SPEC_RE.sub(lambda match: token(match.group(0)), protected)
    for control in ("\n", "\r", "\t"):
        if control in protected:
            protected = protected.replace(control, token(control))
    accelerator = None
    match = re.search(r"&([A-Za-z0-9])", protected)
    if match:
        accelerator = match.group(1).upper()
        protected = protected.replace("&", "")
    for index, value in enumerate(tokens):
        protected = protected.replace(value, f"__V{index}__")
    translated = gtx(protected, "zh-CN" if locale == "zh_CN" else "zh-TW")
    for index, value in enumerate(tokens):
        translated = translated.replace(f"__V{index}__", value)
    translated = re.sub(r"[ \t]{2,}", " ", translated).strip()
    if accelerator and f"(&{accelerator})" not in translated:
        translated = translated + f"(&{accelerator})"
    from translate import polish

    translated = polish(translated, locale)
    cache[text] = translated
    if len(cache) % 40 == 0:
        cache_path.write_text(json.dumps(cache, ensure_ascii=False), encoding="utf-8")
    time.sleep(sleep)
    return translated


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", required=True, type=Path, help="ja resource DLL")
    parser.add_argument("--name", required=True, choices=["vmappsdk", "vmui"])
    parser.add_argument("--locale", required=True, choices=["zh_CN", "zh_TW"])
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--cache", required=True, type=Path)
    parser.add_argument("--sleep", type=float, default=0.25)
    parser.add_argument("--only", choices=["all", "strings", "dialogs", "menus"], default="strings")
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    raw_rc = args.work / f"{args.name}-ja.rc"
    if not raw_rc.is_file():
        subprocess.run(
            ["windres", "-i", str(args.source), "-o", str(raw_rc)],
            check=True,
        )
    raw = raw_rc.read_text(encoding="utf-8", errors="replace")
    cache = json.loads(args.cache.read_text(encoding="utf-8")) if args.cache.is_file() else {}
    lines = raw.splitlines()
    output = []
    translated_count = 0
    section = ""
    for line in lines:
        stripped = line.strip().upper()
        if stripped == "STRINGTABLE":
            section = "strings"
        elif stripped == "END" and section:
            section = ""
        elif re.match(r"^(\d+)\s+(DIALOG|DIALOGEX)\b", line):
            section = "dialogs"
        elif re.match(r"^(\d+)\s+(MENU|MENUEX)\b", line):
            section = "menus"
        translate_here = args.only == "all" or args.only == section
        # Translate L"..." literals only; XUI resources use unadorned ASCII.
        def replace(match: re.Match) -> str:
            nonlocal translated_count
            if not translate_here:
                return match.group(0)
            original = decode_rc(match.group(1))
            if not JAPANESE.search(original):
                return match.group(0)
            translated = translate_text(original, args.locale, cache, args.cache, args.sleep)
            translated_count += 1
            return encode_rc(translated)

        new_line = LITERAL_RE.sub(replace, line)
        # Standard dialog buttons occasionally use plain ASCII captions.
        if re.search(r'(PUSHBUTTON|DEFPUSHBUTTON|PUSHBOX)s+"(OK|Cancel|Help)"', new_line):
            new_line = re.sub(
                r'"(OK|Cancel|Help)"',
                lambda m: encode_rc(EXACT_JA[m.group(1)][0 if args.locale == "zh_CN" else 1]),
                new_line,
                count=1,
            )
        output.append(new_line)
    args.cache.write_text(json.dumps(cache, ensure_ascii=False), encoding="utf-8")
    translated_rc = args.work / f"{args.name}-{args.locale}.rc"
    # Fix windres' quoted custom resource names and set the target language.
    language = "4, 2" if args.locale == "zh_CN" else "4, 1"
    fixed = []
    for line in output:
        match = re.match(r'^"([A-Za-z0-9_]+)"\s+"([A-Za-z0-9_]+)"\s*$', line)
        if match:
            fixed.append(f"{match.group(1)} {match.group(2)}")
            continue
        match = re.match(r'^(\d+)\s+"([A-Za-z0-9_]+)"\s*$', line)
        if match:
            fixed.append(f"{match.group(1)} {match.group(2)}")
            continue
        if line.strip().startswith("LANGUAGE"):
            fixed.append(f"LANGUAGE {language}")
            continue
        fixed.append(line)
    # Dialog 1146 is the Preferences window in vmappsdk; give it a real title.
    if args.name == "vmappsdk":
        for index, line in enumerate(fixed):
            if re.match(r"^1146\s+DIALOG", line):
                for follow in range(index, min(index + 8, len(fixed))):
                    if fixed[follow].startswith("CAPTION"):
                        fixed[follow] = 'CAPTION ' + encode_rc("首选项" if args.locale == "zh_CN" else "偏好設定")
                        break
                break
    translated_rc.write_text("\n".join(fixed) + "\n", encoding="utf-8")
    object_file = args.work / f"{args.name}-{args.locale}.res.o"
    subprocess.run(
        ["windres", "--codepage", "65001", "-i", str(translated_rc), "-o", str(object_file)],
        check=True,
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["gcc", "-shared", "-nostdlib", "-o", str(args.output), str(object_file), "-Wl,--no-insert-timestamp"],
        check=True,
    )
    print(f"{args.name} {args.locale}: translated {translated_count} strings -> {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
