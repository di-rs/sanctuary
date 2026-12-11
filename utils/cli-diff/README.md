# cli-diff

[diff](../../buildins/diff/README.md) and [diff3](../../buildins/diff3/README.md) share this line-edit engine. It trims identical prefixes and suffixes, searches for a short edit script using the Myers algorithm, and emits replacements for large, divergent regions when the search reaches its memory budget.
