"""Writes THIRD-PARTY.md: everything that ends up inside the program, with its licence. Run it after changing dependencies."""
import collections, json, pathlib, re, subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", *(x for t in TARGETS for x in ("--filter-platform", t))], cwd=ROOT, capture_output=True, check=True, encoding="utf-8").stdout)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
start = next(p["id"] for p in meta["packages"] if p["name"] == "why-is-this-so-loud")
# only what is linked in: normal dependencies, not tools for building or testing
seen, todo = set(), [start]
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
mine = {p["id"] for p in meta["packages"] if p["source"] is None}
used = sorted((packages[i] for i in seen - mine), key=lambda p: (p["name"].lower(), p["version"]))

texts = collections.defaultdict(list)
for p in used:
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and re.match(r"(licen[cs]e|copying|notice|unlicense)", f.name, re.I))
    # where a licence can be chosen, MIT is the one we use
    mit = [f for f in files if "mit" in f.name.lower()]
    for f in mit or files:
        texts[re.sub(r"[ \t]+\n", "\n", f.read_text("utf-8", "replace")).strip()].append(f"{p['name']} {p['version']}")
fonts = ROOT / "assets/fonts"
extra = [
    ("Geologica, the typeface", "SIL Open Font License 1.1", (fonts / "OFL-Geologica.txt").read_text("utf-8")),
    ("Pixelify Sans by Stefie Justprince, the big letters, turned into dots", "SIL Open Font License 1.1", (fonts / "OFL-PixelifySans.txt").read_text("utf-8")),
]
# Pieces of code from other projects, with their notice: tools/licences/<name>.txt, first line `name | licence | link | what`
for f in sorted((ROOT / "tools/licences").glob("*.txt")):
    head, _, body = f.read_text("utf-8").partition("\n")
    n, l, link, what = (x.strip() for x in head.split("|"))
    extra.append((f"[{n}]({link}), {what}", l, body))

out = ["# Third-party software", "", "Why Is This So Loud? is under the [MIT licence](LICENSE). It contains work of these people. Thank you.", "", "| What | Licence |", "|---|---|"]
out += [f"| {n} | {l} |" for n, l, _ in extra]
out += [f"| [{p['name']}]({p.get('repository') or 'https://crates.io/crates/' + p['name']}) {p['version']} | {p['license']} |" for p in used]
out += ["", "AirPods and Beats are trademarks of Apple Inc. This app works with them, and is neither made nor approved by Apple.", "", "## Licence texts", ""]
for n, _, t in extra:
    out += [f"### {n}", "", "```text", t.strip(), "```", ""]
for t, names in sorted(texts.items(), key=lambda x: -len(x[1])):
    out += [f"### {', '.join(names)}", "", "```text", t.replace("```", "'''"), "```", ""]
(ROOT / "THIRD-PARTY.md").write_text("\n".join(out), "utf-8", newline="\n")
missing = [p["name"] for p in used if not any(f"{p['name']} {p['version']}" in n for n in texts.values())]
print(f"{len(used)} crates, {len(texts)} different licence texts. Without a text of their own: {missing}")
