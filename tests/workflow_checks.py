import runpy

allowed = runpy.run_path(".github/scripts/opencode_invocation.py")["allowed"]
for owner, body, expected in [
    ("OWNER", "/oc", True),
    ("OWNER", " /opencode inspect this ", True),
    ("OWNER", "mention /oc", False),
    ("OWNER", "/occlusion", False),
    ("COLLABORATOR", "/oc", False),
    ("NONE", "/opencode", False),
    ("OWNER", None, False),
]:
    assert allowed({"comment": {"author_association": owner, "body": body}}) is expected
assert not allowed({})

notes = runpy.run_path(".github/scripts/release_notes.py")["notes"]
assert notes("v0.4.3", "0.4.3", "## [Unreleased]\nLater\n## [0.4.3]\nLast line\n") == "Last line\n"
for tag, changelog in [
    ("v0.4.2", "## [0.4.3]\nNotes\n"),
    ("v0.4.3", "## [0.4.2]\nOld\n"),
    ("v0.4.3", "## [0.4.3]\n\n"),
]:
    try:
        notes(tag, "0.4.3", changelog)
    except ValueError:
        pass
    else:
        raise AssertionError((tag, changelog))

print("Workflow fixtures passed")
