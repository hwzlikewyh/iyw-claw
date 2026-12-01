"""从已签名应用归档读取最低系统要求，避免发布旧包时误用当前源码配置。"""
import plistlib
import re
import sys
import tarfile

MAX_PLIST_BYTES = 1024 * 1024


def minimum_system(path, expected_version):
    minimum = None
    with tarfile.open(path, "r|gz") as archive:
        for member in archive:
            parts = member.name.removeprefix("./").split("/")
            if len(parts) != 3 or not parts[0].endswith(".app") or parts[1:] != ["Contents", "Info.plist"]:
                continue
            if minimum is not None or not member.isfile() or member.size > MAX_PLIST_BYTES:
                raise ValueError("Application archive has an invalid or duplicate Info.plist")
            with archive.extractfile(member) as source:
                metadata = plistlib.loads(source.read(MAX_PLIST_BYTES + 1))
            if metadata.get("CFBundleShortVersionString") != expected_version:
                raise ValueError("Application archive version does not match the release")
            minimum = metadata.get("LSMinimumSystemVersion", "")
            if not re.fullmatch(r"\d+\.\d+(?:\.\d+)?", minimum):
                raise ValueError("Application archive has no valid minimum system version")
    if minimum is None:
        raise ValueError("Application archive is missing its Info.plist")
    return minimum


if __name__ == "__main__":
    print(minimum_system(sys.argv[1], sys.argv[2]))
