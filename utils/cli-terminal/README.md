# CLI terminal capabilities

`tput` and `clear` load compiled terminfo entries and write the control
sequences that the selected terminal describes. The shared code handles
entry lookup, parameter expansion and optional scrollback clearing.
