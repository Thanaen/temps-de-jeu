"""Écrit `pkg/notices/wgpu-native.txt` : les licences des crates Rust de wgpu-native,
que l'exécutable Linux contient (scripts/setup-release-linux.sh).

Usage : python scripts/make-wgpu-notices.py

À relancer quand `WGPU_VERSION` change dans scripts/setup-blood-linux.sh. Demande git et
Cargo ; rien d'autre dans le dépôt n'en a besoin. Échoue si une crate n'a pas une licence
de `ADMITTED`, ou est livrée sans texte de licence et n'est sous aucune des licences de `standard`.
"""

import json
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "pkg" / "notices" / "wgpu-native.txt"
REPOSITORY = "https://github.com/gfx-rs/wgpu-native"
TARGETS = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"]
# Celles dont une notice jointe à l'app remplit les conditions.
ADMITTED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "CC0-1.0", "Unicode-3.0"}
LICENSE_FILE = re.compile(r"(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)", re.IGNORECASE)
RULE = "=" * 80


def run(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def admitted(expression):
    """Une expression SPDX : un terme suffit pour OR, tous comptent pour AND."""
    expression = expression.replace("/", " OR ")
    terms = [term.strip(" ()") for term in expression.split(" AND ")]
    return all(ADMITTED & set(term.split(" OR ")) for term in terms)


def texts(package, standard):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(path for path in folder.iterdir() if path.is_file() and LICENSE_FILE.match(path.name))
    if files:
        return [path.read_text(encoding="utf-8-sig").strip() for path in files]
    named = [text for name, text in standard.items() if name in re.split(r"[ /()]+", package["license"])]
    if not named:
        sys.exit(f"{package['name']} est livrée sans texte de licence ({package['license']})")
    authors = ", ".join(package["authors"]) or f"the {package['name']} authors"
    return [f"Copyright: {authors}\n\n{text}" for text in named]


def main():
    setup = (ROOT / "scripts" / "setup-blood-linux.sh").read_text(encoding="utf-8")
    version = re.search(r"^WGPU_VERSION=(\S+)$", setup, re.MULTILINE).group(1)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        run("git", "clone", "--quiet", "--depth", "1", "--branch", version, REPOSITORY, tmp)
        # Le compilateur demandé par wgpu-native ne sert à rien pour lire des manifestes.
        pathlib.Path(tmp, "rust-toolchain.toml").unlink()
        linked = set()
        for target in TARGETS:
            tree = run("cargo", "tree", "--locked", "--target", target, "--edges", "normal,no-proc-macro",
                       "--prefix", "none", "--format", "{p}", cwd=tmp)
            linked |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
        packages = {(p["name"], "v" + p["version"]): p
                    for p in json.loads(run("cargo", "metadata", "--locked", "--format-version", "1", cwd=tmp))["packages"]}
        mit = pathlib.Path(tmp, "LICENSE.MIT").read_text(encoding="utf-8")
        standard = {"MIT": mit[mit.index("Permission is hereby"):].strip(),
                    "Apache-2.0": pathlib.Path(tmp, "LICENSE.APACHE").read_text(encoding="utf-8").strip(),
                    # Une renonciation aux droits : elle ne demande pas de joindre son texte.
                    "CC0-1.0": "Dedicated to the public domain under CC0 1.0:\nhttps://creativecommons.org/publicdomain/zero/1.0/"}

        chosen = [packages[key] for key in sorted(linked)]
        refused = [f"{p['name']} ({p['license']})" for p in chosen if not admitted(p["license"] or "")]
        if refused:
            sys.exit("licences non admises : " + ", ".join(refused))
        lines, users, shown = [], {}, {}
        for package in chosen:
            own = package["name"] == "wgpu-native"
            label = f"{package['name']} {version if own else package['version']}"
            lines.append(f"{label} - {package['license']} - {package['repository'] or 'no repository listed'}")
            for text in texts(package, standard):
                words = " ".join(text.split())
                shown.setdefault(words, text)
                users.setdefault(words, []).append(label)

    out = [f"wgpu-native {version} is linked into the Linux executable. It contains these Rust crates",
           "and the Rust standard library (MIT OR Apache-2.0, https://github.com/rust-lang/rust).", "", *lines]
    for words, labels in users.items():
        out += ["", RULE, "Used by " + ", ".join(dict.fromkeys(labels)), RULE, "", shown[words]]
    OUTPUT.write_text("\n".join(line.rstrip() for line in "\n".join(out).splitlines()) + "\n",
                      encoding="utf-8", newline="\n")
    print(f"{OUTPUT.relative_to(ROOT)} : {len(chosen)} crates, {len(users)} textes")


if __name__ == "__main__":
    main()
