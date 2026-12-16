"""Validate an OpenCode comment using GitHub's event file."""
import json
import os


def allowed(event):
    comment = event.get("comment") or {}
    body = comment.get("body")
    if comment.get("author_association") != "OWNER" or not isinstance(body, str):
        return False
    fields = body.strip().split(maxsplit=1)
    return bool(fields and fields[0] in {"/oc", "/opencode"})


if __name__ == "__main__":
    with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as event_file:
        approved = allowed(json.load(event_file))
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"allowed={str(approved).lower()}", file=output)
