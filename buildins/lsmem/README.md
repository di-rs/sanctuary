# lsmem

Summarize online and offline Linux memory blocks.

## Inspect memory blocks

<!-- cli-example -->

```sh
mkdir -p snapshot/sys/devices/system/memory/memory0
printf '100000\n' > snapshot/sys/devices/system/memory/block_size_bytes
printf 'online\n' > snapshot/sys/devices/system/memory/memory0/state
cargo run -q -p lsmem -- --sysroot snapshot -b -r -n -o BLOCK,SIZE,STATE
```

Run `lsmem` on Linux or point `--sysroot` at a captured filesystem. Adjacent
blocks with matching selected attributes are grouped. `-a` lists each block.
Select RANGE, SIZE, STATE, REMOVABLE, BLOCK, NODE or ZONES with `-o`. Use `-b` for
exact bytes, `-r` for raw columns and `--summary=only` for totals. Memory hotplug
operations are outside this read-only command.

[Command index](../../README.md)
