# cli-ownership

Shared account resolution and physical directory traversal for [chown](../../buildins/chown/README.md) and [chgrp](../../buildins/chgrp/README.md). Descendant lookups use open directory descriptors. Ownership changes during recursive traversal leave symbolic-link targets untouched.
