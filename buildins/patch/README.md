# patch

Apply unified diffs to text files.

## Preview the result of an edit

<!-- cli-example -->

```sh
printf 'old\n' > job
printf '%s\n' '--- a/job' '+++ b/job' '@@ -1 +1 @@' '-old' '+new' | cargo run -q -p patch -- -s -p1 -o -
```

Supply a unified diff on stdin or with `-i PATCH`. `-p1` removes the leading component from Git paths. With no strip count, header filenames use their final component. Use `-d DIR` to select the checkout, `--dry-run` to check changes, or `-R` to reverse them. An explicit target or `-o FILE` applies to a single-file patch. `-o -` writes the patched bytes to stdout and progress to stderr. Add `-s` to suppress progress.

The matcher preserves byte content and missing final newlines. It allows offsets for hunks whose complete context matches. Every hunk is checked before file writes begin. Updates are published one file at a time. Replacing an existing file preserves its owner, group, ordinary permissions and Linux access ACL. If these cannot be preserved, that file stays in place. An I/O error during publication can leave earlier files updated.

Patch headers may name regular files below the checkout or `/dev/null` for creation and deletion. Traversal, symbolic links, binary deltas, Git rename metadata, quoted Git paths, context-diff format, fuzzy matching and reject files are outside the supported modes.

[GNU patch manual](https://www.gnu.org/software/diffutils/manual/html_node/Invoking-patch.html) · [All commands](../../README.md#commands)
