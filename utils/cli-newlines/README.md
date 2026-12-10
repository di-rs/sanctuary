# cli-newlines

The shared byte converter for [dos2unix](../../buildins/dos2unix/README.md) and [unix2dos](../../buildins/unix2dos/README.md) handles line-ending rules, BOM detection and file publication. Each command selects its conversion direction at startup. Named inputs are opened without following a final symbolic link. A conversion error leaves an existing destination in place.
