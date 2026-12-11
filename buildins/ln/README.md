# ln

Create hard links or symbolic links. A hard link adds a name for the same inode. A symbolic link stores the target path as supplied, including a target that does not exist.

## Create a symbolic link

<!-- cli-example -->

```sh
cargo run -q -p ln -- -s report.csv latest.csv
```

Afterward, `readlink latest.csv` prints `report.csv`.

Use `ln TARGET NAME` for one link and `ln TARGET... DIRECTORY` or `ln -t DIRECTORY TARGET...` for a directory of links. A single target creates a link under its basename in the current directory. With `-s` or `--symbolic`, the target text is interpreted from the link's parent when read.

By default, an existing link name is an error. `-f` or `--force` replaces a non-directory entry. `-n` or `--no-dereference` treats a destination symlink to a directory as the link name. `-T` or `--no-target-directory` always treats the second operand as the link name. `-L` or `--logical` follows a source symlink for hard links. `-P` or `--physical` links the source symlink itself. The default is physical on Linux and logical on macOS.

With two existing regular files, `ln source destination` exits 1 and preserves the destination. After `ln -f source destination`, both names refer to the original source inode. To check this in Bash, run `[[ ! -L destination && source -ef destination ]]`. This succeeds for a hard link and fails for a copy or a symbolic link.

The implemented options cover creation and forced replacement on Unix. GNU backup policies, prompting, verbose output and automatic relative-path calculation are outside this command's current scope. Success exits 0, filesystem errors exit 1, and invalid options exit 2.

[GNU ln](https://www.gnu.org/software/coreutils/manual/html_node/ln-invocation.html) · [All commands](../../README.md#commands)
