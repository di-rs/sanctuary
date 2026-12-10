# cli-input

Process a list of file operands with a buffered reader. An empty operand list selects standard input. Each literal dash selects the same standard input stream at its current position. Errors preserve the path that failed to open.

Use `named_inputs` when output records include an operand name or a command must
continue after an open error. Each item carries the original path and a buffered
reader or its open error. Implicit standard input has no name.
