#!/usr/bin/env python3
"""Fail when Rain (Swift) and Rio (Rust) disagree on a shared color.

Compares chrome colors, terminal colors, the ANSI 16 palette, syntax colors and
file icon tints, and rejects literal radii/spacing in Rio UI code (use theme::radius/space). Run through `./test.sh docs`; see docs/Testing.md.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHROME = ROOT / "Sources/Rain/UI/Chrome.swift"
APPCORE_COLORS = ROOT / "Sources/AppCore/UI/Colors.swift"
PALETTE = ROOT / "Sources/AppCore/Terminal/TerminalPalette.swift"
HIGHLIGHT = ROOT / "Sources/RainSyntax/HighlightQuery.swift"
THEME = ROOT / "windows/src/core/theme.rs"

# Rain-only colors with no Rio counterpart (Rio has no inactive-window styling yet).
RAIN_ONLY = {"selectedInactive", "hover"}
# Shell scripts that only exist on Windows.
RIO_ONLY_EXTENSIONS = {"ps1", "bat", "cmd"}

errors: list[str] = []


def hexes(text: str) -> list[int]:
    return [int(h.replace("_", ""), 16) for h in re.findall(r"0x([0-9a-fA-F_]+)", text)]


def screaming(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).upper()


def swift_colors() -> dict[str, int]:
    values: dict[str, int] = {}
    aliases: dict[str, str] = {}
    for path in (APPCORE_COLORS, CHROME):
        for name, value in re.findall(r"static let (\w+) = ([^\n]+)", path.read_text()):
            literal = re.fullmatch(r"NSColor\(0x([0-9a-fA-F]{6})\)", value.strip())
            if literal:
                values[name] = int(literal.group(1), 16)
            elif re.fullmatch(r"(NSColor\.)?\w+", value.strip()):
                aliases[name] = value.strip().removeprefix("NSColor.")
    for name, target in aliases.items():
        if target in values:
            values[name] = values[target]
    return values


def rust_colors() -> dict[str, int]:
    body = re.search(r"pub mod colors \{(.*?)\n\}", THEME.read_text(), re.S).group(1)
    values: dict[str, int] = {}
    for name, value in re.findall(r"pub const (\w+): u32 = ([\w_]+);", body):
        values[name] = int(value.replace("_", ""), 16) if value.startswith("0x") else values[value]
    return values


def expect(label: str, rain: int | None, rio: int | None) -> None:
    if rain is None or rio is None:
        errors.append(f"{label}: 缺少定义（Rain={rain}, Rio={rio}）")
    elif rain != rio:
        errors.append(f"{label}: Rain #{rain:06x} ≠ Rio #{rio:06x}")


def check_chrome(swift: dict[str, int], rust: dict[str, int]) -> None:
    chrome_names = re.findall(r"static let (\w+) =", re.search(r"extension NSColor \{(.*?)\n\}", CHROME.read_text(), re.S).group(1))
    for name in chrome_names:
        if name in RAIN_ONLY:
            continue
        expect(f"界面色 {name}", swift.get(name), rust.get(screaming(name)))
    # NSColor.hover is white at 6% opacity; Rio stores it as 0xRRGGBBAA.
    if rust.get("HOVER") != 0xFFFFFF0F:
        errors.append("界面色 hover: Rio HOVER 应为 0xffff_ff0f（白色 6% 透明度）")


def check_terminal(swift: dict[str, int], rust: dict[str, int]) -> None:
    for rain, rio in (("terminalBackground", "CONSOLE"), ("terminalForeground", "TERMINAL_FG"),
                      ("terminalAccent", "TERMINAL_CURSOR"), ("terminalSelection", "TERMINAL_SELECTION")):
        expect(f"终端色 {rain}", swift.get(rain), rust.get(rio))
    rain_ansi = hexes(re.search(r"ansi: \[Int\] = \[(.*?)\]", PALETTE.read_text(), re.S).group(1))
    rio_ansi = hexes(re.search(r"ANSI16: \[u32; 16\] = \[(.*?)\]", THEME.read_text(), re.S).group(1))
    if len(rain_ansi) != 16 or rain_ansi != rio_ansi:
        errors.append(f"终端 16 色不一致：Rain {[f'{c:06x}' for c in rain_ansi]} ≠ Rio {[f'{c:06x}' for c in rio_ansi]}")


def check_syntax(rust: dict[str, int]) -> None:
    body = re.search(r"func color\(_ name: String\) -> Int\? \{(.*?)\n    \}", HIGHLIGHT.read_text(), re.S).group(1)
    rain = set(hexes(body))
    rio = {value for name, value in rust.items() if name.startswith("SYN_")}
    for color in sorted(rain ^ rio):
        side = "Rain" if color in rain else "Rio"
        errors.append(f"语法色 #{color:06x} 只在 {side} 中出现")


def check_file_styles(swift: dict[str, int], rust: dict[str, int]) -> None:
    def resolve(token: str, table: dict[str, int]) -> int:
        token = token.strip().removeprefix("colors::").removeprefix(".")
        if token.startswith("NSColor("):
            return hexes(token)[0]
        if token.startswith("0x"):
            return int(token.replace("_", ""), 16)
        return table.get(token, table.get(screaming(token), -1))

    chrome = CHROME.read_text()
    rain: dict[str, int] = {}
    for exts, color in re.findall(r'case ((?:"[^"]+",?\s*)+): return \("[^"]+", ([^)]+\)?)\)', chrome):
        for ext in re.findall(r'"([^"]+)"', exts):
            rain[ext] = resolve(color, swift)
    rain["<image>"] = hexes(re.search(r"isImage\(url\) \{ return \(\"photo\", NSColor\((0x\w+)\)", chrome).group(1))[0]
    rain["<video>"] = hexes(re.search(r"\.video \{ return \(\"film\", NSColor\((0x\w+)\)", chrome).group(1))[0]

    theme = THEME.read_text()
    rio: dict[str, int] = {}
    for exts, color in re.findall(r'((?:"[^"]+"\s*\|\s*)*"[^"]+")\s*=>\s*FileStyle \{\s*glyph: "[^"]*",\s*icon: [\w:]+,\s*rgb: ([^,]+),', theme, re.S):
        for ext in re.findall(r'"([^"]+)"', exts):
            rio[ext] = resolve(color, rust)
    rio["<image>"] = resolve(re.search(r"is_image\(path, false\) \{.*?rgb: ([^,]+),", theme, re.S).group(1), rust)
    rio["<video>"] = resolve(re.search(r"PreviewKind::Video\) \{.*?rgb: ([^,]+),", theme, re.S).group(1), rust)

    for ext in sorted(set(rain) | set(rio)):
        if ext in RIO_ONLY_EXTENSIONS and ext not in rain:
            continue
        expect(f"文件图标 {ext}", rain.get(ext), rio.get(ext))


LITERAL_METRIC = re.compile(r"\.(rounded|p|px|py|pl|pr|pt|pb|gap|m|mx|my|ml|mr|mt|mb)\(px\([0-9.]+\)\)")


def check_literal_metrics() -> None:
    for path in sorted((ROOT / "windows/src").rglob("*.rs")):
        for number, line in enumerate(path.read_text().splitlines(), 1):
            for match in LITERAL_METRIC.finditer(line):
                rel = path.relative_to(ROOT)
                errors.append(f"{rel}:{number}: {match.group(0)} 应改用 theme::radius / theme::space 或具名常量")


def main() -> int:
    swift, rust = swift_colors(), rust_colors()
    check_chrome(swift, rust)
    check_terminal(swift, rust)
    check_syntax(rust)
    check_file_styles(swift, rust)
    check_literal_metrics()
    if errors:
        print("Rain 与 Rio 配色或尺寸常量检查未通过：", file=sys.stderr)
        for line in errors:
            print("  - " + line, file=sys.stderr)
        return 1
    print("Rain 与 Rio 配色一致，Rio 界面没有写死的圆角和间距。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
