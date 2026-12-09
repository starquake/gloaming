#!/usr/bin/env python3
"""Release notes for a version, as Markdown, from the app's metainfo.

    tools/release-notes.py 0.3.0          the notes for 0.3.0
    tools/release-notes.py --tag v0.3.0   the same, after checking that the
                                          tag is v + the version in Cargo.toml
    tools/release-notes.py --self-test    check the conversion itself

The notes are the <release version="…"> entry's description (<p>, <ul>,
<ol>, <li>, <em>, <code>, as AppStream allows them) followed by a line about
the attached bundle. Exits with 1 and a message when the version has no
release entry, or the tag does not match Cargo.toml.

The release workflow (.github/workflows/release.yml) uses --tag.
"""

import argparse
import os
import re
import sys
import tomllib
import xml.etree.ElementTree as ET

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
METAINFO = os.path.join(ROOT, "app", "data", "io.github.starquake.Gloaming.metainfo.xml")
CARGO_TOML = os.path.join(ROOT, "Cargo.toml")
INSTALL_PAGE = "https://starquake.github.io/gloaming/"

FOOTER = (
    "The attached Flatpak bundle is unsigned and does not update itself. "
    f"For automatic updates, install Gloaming as described on {INSTALL_PAGE}"
)


class Error(Exception):
    pass


def inline(element):
    """The text of a <p> or <li>, with <em> and <code> in Markdown and the
    whitespace of the XML folded."""
    parts = [element.text or ""]
    for child in element:
        inner = inline(child)
        if child.tag == "em":
            inner = f"*{inner}*"
        elif child.tag == "code":
            inner = f"`{inner}`"
        parts.append(inner)
        parts.append(child.tail or "")
    return re.sub(r"\s+", " ", "".join(parts)).strip()


def description_markdown(description):
    """Markdown blocks for a <description>, one per paragraph or list."""
    blocks = []
    for block in description:
        if block.tag == "p":
            blocks.append(inline(block))
        elif block.tag in ("ul", "ol"):
            items = [li for li in block if li.tag == "li"]
            if block.tag == "ul":
                lines = [f"- {inline(li)}" for li in items]
            else:
                lines = [f"{n}. {inline(li)}" for n, li in enumerate(items, 1)]
            blocks.append("\n".join(lines))
        else:
            raise Error(f"<{block.tag}> in a release description is not handled")
    return blocks


def notes(metainfo_xml, version):
    """The Markdown notes for `version` from the metainfo's text."""
    root = ET.fromstring(metainfo_xml)
    for release in root.iter("release"):
        if release.get("version") == version:
            description = release.find("description")
            blocks = description_markdown(description) if description is not None else []
            return "\n\n".join(blocks + [FOOTER]) + "\n"
    raise Error(f'no <release version="{version}"> in the metainfo')


def cargo_version(cargo_toml_text):
    """The workspace version in Cargo.toml."""
    return tomllib.loads(cargo_toml_text)["workspace"]["package"]["version"]


def version_from_tag(tag, cargo_toml_text):
    """The version a tag stands for, if it is v + Cargo.toml's version."""
    version = cargo_version(cargo_toml_text)
    if tag != f"v{version}":
        raise Error(f"tag {tag} does not match the version in Cargo.toml (v{version})")
    return version


SAMPLE = """<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <releases>
    <release version="1.1.0" date="2027-01-02">
      <description>
        <p>A paragraph with <em>emphasis</em> and
           <code>code</code>, over two lines.</p>
        <ul>
          <li>One</li>
          <li>Two,
              folded</li>
        </ul>
        <ol>
          <li>First</li>
          <li>Second</li>
        </ol>
      </description>
    </release>
    <release version="1.0.0" date="2027-01-01"/>
  </releases>
</component>
"""


def self_test():
    got = notes(SAMPLE, "1.1.0")
    want = (
        "A paragraph with *emphasis* and `code`, over two lines.\n\n"
        "- One\n- Two, folded\n\n"
        "1. First\n2. Second\n\n" + FOOTER + "\n"
    )
    assert got == want, f"notes:\n{got!r}\nwanted:\n{want!r}"
    assert notes(SAMPLE, "1.0.0") == FOOTER + "\n"
    for missing in ("1.2.0", "1.1"):
        try:
            notes(SAMPLE, missing)
        except Error:
            pass
        else:
            raise AssertionError(f"{missing} has no entry but gave notes")
    cargo = '[workspace.package]\nversion = "1.1.0"\n'
    assert version_from_tag("v1.1.0", cargo) == "1.1.0"
    for tag in ("1.1.0", "v1.1.1", "v1.1.0-rc1"):
        try:
            version_from_tag(tag, cargo)
        except Error:
            pass
        else:
            raise AssertionError(f"tag {tag} was accepted for 1.1.0")
    # The real files parse, and the current version has an entry.
    with open(CARGO_TOML, "rb") as f:
        current = cargo_version(f.read().decode())
    with open(METAINFO) as f:
        notes(f.read(), current)
    print("release-notes self-test: ok")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    which = parser.add_mutually_exclusive_group(required=True)
    which.add_argument("version", nargs="?", help="a version, e.g. 0.3.0")
    which.add_argument("--tag", help="a tag, e.g. v0.3.0, checked against Cargo.toml")
    which.add_argument("--self-test", action="store_true")
    parser.add_argument("--metainfo", default=METAINFO)
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return
    try:
        version = args.version
        if args.tag:
            with open(CARGO_TOML) as f:
                version = version_from_tag(args.tag, f.read())
        with open(args.metainfo) as f:
            sys.stdout.write(notes(f.read(), version))
    except Error as e:
        print(f"release-notes: {e}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
