SECTIONS {
 .first 0x2100 : AT(0x3100) { *(.first) }
 .second 0x5100 : AT(0x3110) { *(.second) }
}
