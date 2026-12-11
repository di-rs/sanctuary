# cli-mode

Parse an octal or symbolic Unix permission specification and apply it to an existing mode. A symbolic specification can copy permissions between classes, apply multiple operations in a clause, and conditionally grant execute permission with `X`.

The `file_access` module copies ownership and Linux access ACLs between open files before applying the caller’s final permissions. Use it when publishing a staged replacement.
