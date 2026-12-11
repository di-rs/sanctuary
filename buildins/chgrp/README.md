# chgrp

Change the group of files and directory trees.

## Match the group of another file

<!-- cli-example -->

```sh
touch reference artifact
cargo run -q -p chgrp -- --reference=reference artifact
```

The artifact receives the reference file’s group. You can also supply GROUP followed by one or more paths. Both account names and numerical IDs are accepted. Unix permissions govern which changes the caller may make.

By default a command-line symbolic link refers to its target. Pass `-h` to change the link itself. With `-R`, the command processes whole directory trees and changes symbolic links without traversing them. `-f` suppresses file diagnostics. A failed operand gives status 1 and the remaining operands are still processed. Traversal that follows directory links, verbose output and ownership filters are outside the current scope.

[GNU chgrp](https://www.gnu.org/software/coreutils/manual/html_node/chgrp-invocation.html) · [All commands](../../README.md#commands)
