"""PR evidence for direct CLI changes."""

import pytest
from cli_check.recordings import check_pr_recordings


def test_local_video_evidence_is_per_affected_cli() -> None:
    url = "https://github.com/user-attachments/assets/18d04903-90f8-4b10-83aa-99c9755a6735"
    body = f"#### `cat`\r\n\r\n{url}\r\n"
    check_pr_recordings(["cat"], body)
    check_pr_recordings([], "")
    check_pr_recordings(["echo"], "#### `echo`\n\nInternal change — Simplify an iterator.")
    with pytest.raises(ValueError, match="echo"):
        check_pr_recordings(["echo"], "#### `echo`\n\nInternal change — ")
    with pytest.raises(ValueError, match="echo"):
        check_pr_recordings(["cat", "echo"], body)
    with pytest.raises(ValueError, match="cat"):
        check_pr_recordings(["cat"], body.replace("github.com", "example.org"))
    with pytest.raises(ValueError, match="different"):
        check_pr_recordings(["cat", "echo"], body + f"#### `echo`\n\n{url}\n")
