#!/usr/bin/env python

import subprocess
from pathlib import Path
from typing import List

# Define file extensions to check
FILE_EXTENSIONS = (
    "py",
    "js",
    "ts",
    "java",
    "c",
    "cpp",
    "h",
    "hpp",
    "html",
    "css",
    "md",
    "txt",
    "sh",
    "rs",
    "toml",
)


def get_staged_files() -> List[Path]:
    result = subprocess.run(
        ["git", "diff", "--cached", "--name-only", "-z", "--diff-filter=ACM"],
        stdout=subprocess.PIPE,
        text=True,
    )
    files = result.stdout.split("\0")
    return [
        Path(f)
        for f in files
        if f and Path(f).suffix.lstrip(".").lower() in FILE_EXTENSIONS
    ]


def remove_trailing_whitespace(file_path: Path) -> bool:
    with file_path.open("r+", encoding="utf-8", errors="surrogateescape") as f:
        original = f.readlines()
        cleaned = [f"{line.rstrip()}\n" for line in original]
        if original == cleaned:
            return False
        f.seek(0)
        f.truncate(0)
        f.writelines(cleaned)
        return True


def main():
    files = get_staged_files()
    if not files:
        return
    for file_path in files:
        if file_path.is_file() and remove_trailing_whitespace(file_path):
            subprocess.run(["git", "add", str(file_path)])


if __name__ == "__main__":
    main()
    print("✅ Trailing whitespace removed from staged files.")
