# SPDX-License-Identifier: AGPL-3.0-or-later

import json
import os
import re
import sys
import tomllib
from pathlib import Path


def version(path):
    if path.suffix == ".toml":
        return tomllib.loads(path.read_text())["workspace"]["package"]["version"]
    return json.loads(path.read_text())["version"]


manifests = (
    "Cargo.toml",
    "desktop/Cargo.toml",
    "mobile/Cargo.toml",
    "mobile/package.json",
    "packages/shared/package.json",
    "web/package.json",
)
errors = []
versions = {}
for name in manifests:
    try:
        versions[name] = version(Path(name))
    except (OSError, ValueError, KeyError, TypeError) as error:
        errors.append(f"{name}: cannot read version ({error})")

expected = versions.get("Cargo.toml")
if os.environ["GITHUB_REF_TYPE"] == "tag":
    tag = os.environ["GITHUB_REF_NAME"]
    number = r"(?:0|[1-9][0-9]*)"
    if re.fullmatch(rf"v{number}\.{number}\.{number}", tag):
        expected = tag[1:]
    else:
        errors.append(f"Expected a stable vMAJOR.MINOR.PATCH tag, got {tag}")

for name, actual in versions.items():
    if expected is not None and actual != expected:
        errors.append(f"{name}: expected {expected}, got {actual}")

if errors:
    sys.exit("\n".join(errors))
if os.environ["GITHUB_REF_TYPE"] != "tag":
    expected = f"{expected}-{os.environ['GITHUB_SHA'][:7]}"
print(f"version={expected}")
