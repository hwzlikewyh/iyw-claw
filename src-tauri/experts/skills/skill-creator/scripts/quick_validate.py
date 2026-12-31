#!/usr/bin/env python3
"""
Quick validation script for skills - minimal version
"""

import re
import sys
from pathlib import Path

import yaml

MAX_SKILL_NAME_LENGTH = 64
MAX_DESCRIPTION_LENGTH = 1024


def validate_routing(card):
    """按原助理 SkillRoutingCard 校验可选的技能路由声明。"""
    if not isinstance(card, dict):
        return False, "routing must be a mapping"
    for key in ("capability", "invocation"):
        value = card.get(key)
        if not isinstance(value, str) or not value.strip():
            return False, f"routing.{key} must be a non-empty string"
    if "coreTriggers" in card and "core_triggers" in card:
        return False, "Specify routing.coreTriggers only once"
    triggers = card.get("coreTriggers", card.get("core_triggers"))
    lists = {
        "coreTriggers": triggers,
        "exclusions": card.get("exclusions"),
        "aliases": card.get("aliases"),
    }
    for key, items in lists.items():
        if not isinstance(items, list) or not all(isinstance(v, str) for v in items):
            return False, f"routing.{key} must be a list of strings"
    if not any(value.strip() for value in triggers):
        return False, "routing.coreTriggers must contain at least one trigger"
    return True, "Skill is valid!"


def validate_skill(skill_path):
    """Basic validation of a skill"""
    skill_path = Path(skill_path)

    skill_md = skill_path / "SKILL.md"
    if not skill_md.exists():
        return False, "SKILL.md not found"

    content = skill_md.read_text(encoding="utf-8-sig")
    if not content.startswith("---"):
        return False, "No YAML frontmatter found"

    match = re.match(r"^---\n(.*?)\n---", content, re.DOTALL)
    if not match:
        return False, "Invalid frontmatter format"

    frontmatter_text = match.group(1)

    try:
        frontmatter = yaml.safe_load(frontmatter_text)
        if not isinstance(frontmatter, dict):
            return False, "Frontmatter must be a YAML dictionary"
    except yaml.YAMLError as e:
        return False, f"Invalid YAML in frontmatter: {e}"

    return validate_fields(frontmatter)


def validate_fields(frontmatter):
    allowed_properties = {
        "name", "description", "license", "allowed-tools", "metadata",
        "short-description", "routing",
    }

    unexpected_keys = set(frontmatter.keys()) - allowed_properties
    if unexpected_keys:
        allowed = ", ".join(sorted(allowed_properties))
        unexpected = ", ".join(sorted(unexpected_keys))
        return (
            False,
            f"Unexpected key(s) in SKILL.md frontmatter: {unexpected}. Allowed properties are: {allowed}",
        )

    for key in ("name", "description"):
        value = frontmatter.get(key)
        if not isinstance(value, str) or not value.strip():
            return False, f"{key} must be a non-empty string"
    if not isinstance(frontmatter.get("short-description", ""), str):
        return False, "short-description must be a string"

    name = frontmatter["name"].strip()
    if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", name):
        return False, "Name must use lowercase letters, digits and single hyphens"
    if len(name) > MAX_SKILL_NAME_LENGTH:
        return False, f"Name exceeds {MAX_SKILL_NAME_LENGTH} characters"

    description = frontmatter["description"].strip()
    if "<" in description or ">" in description:
        return False, "Description cannot contain angle brackets (< or >)"
    if len(description) > MAX_DESCRIPTION_LENGTH:
        return False, f"Description exceeds {MAX_DESCRIPTION_LENGTH} characters"
    if "routing" in frontmatter:
        return validate_routing(frontmatter["routing"])
    return True, "Skill is valid!"


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("Usage: python quick_validate.py <skill_directory>")
        sys.exit(1)

    valid, message = validate_skill(sys.argv[1])
    print(message)
    sys.exit(0 if valid else 1)
