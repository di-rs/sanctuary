# lscpu

Report Linux CPU topology from sysfs and procfs.

## Inspect CPU topology

<!-- cli-example -->

```sh
mkdir -p snapshot/sys/devices/system/cpu/cpu0
printf '0\n' > snapshot/sys/devices/system/cpu/online
cargo run -q -p lscpu -- --sysroot snapshot -e=CPU,ONLINE
```

List CPU, core and socket IDs on a Linux machine with `lscpu -e=CPU,CORE,SOCKET`.
Pass `-a`, `-b` or `-c` to select every, online or offline processor. `-p=FIELDS`
writes CSV with a commented header. CPU, CORE, SOCKET, NODE and ONLINE are
supported. Use `-y` for physical topology IDs and `-J` for JSON. The summary
reports CPU count, the online list, socket count and available model, vendor and
flags. Cache, virtualization and architecture-specific fields are outside this
implementation.

[Command index](../../README.md)
