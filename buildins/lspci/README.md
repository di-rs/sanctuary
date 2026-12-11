# lspci

List PCI functions by address, device class and vendor.

## Read a captured PCI header

<!-- cli-example -->

```sh
printf '00:01.0 Device\n00: 34 12 78 56 00 00 00 00 01 00 00 02 00 00 00 00\n' > pci.dump
cargo run -q -p lspci -- -n -F pci.dump
```

The result identifies function `00:01.0`, class `0200`, vendor `1234` and
device `5678`. Without a dump, the command reads Linux PCI attributes from sysfs.
Use `--sysroot PATH` to select a captured filesystem instead.

`-D` displays all domain numbers. Select domains, buses, slots and functions
with `-s` and use `-d VENDOR:DEVICE` for hexadecimal ID filters. Empty fields
match any identifier. The default output resolves names using a local `pci.ids`
database when available. Pass `-i FILE` to choose a database, `-n` for numbers
or `-nn` for both. Verbose capability and register dumps are outside this scope.

[Command index](../../README.md)
