# lsusb

List USB devices by bus, address, vendor and product.

## Inspect a captured device

<!-- cli-example -->

```sh
mkdir -p snapshot/sys/bus/usb/devices/usb1
cd snapshot/sys/bus/usb/devices/usb1
printf '1\n' > busnum
printf '2\n' > devnum
printf '1234\n' > idVendor
printf '0010\n' > idProduct
printf 'Camera\n' > product
cd ../../../../../..
cargo run -q -p lsusb -- --sysroot snapshot -s 1:2
```

The result includes bus 001, device 002, the ID `1234:0010` and its product
description. On Linux, omit `--sysroot` to read the live sysfs tree.

Use decimal bus and device addresses with `-s` and hexadecimal vendor or
product IDs with `-d`. For example, `-d 1d6b:` selects devices from that
vendor. Exit status 1 indicates no match or an input error. Each matching row
includes available kernel manufacturer and product strings. Descriptor dumps,
topology reports and external vendor-name databases are outside this scope.

[Command index](../../README.md)
