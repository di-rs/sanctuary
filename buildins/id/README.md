# id

Print user and group identities for the current process or a named account.

## Run id

<!-- cli-example -->

```sh
cargo run -q -p id -- -u
```

The numeric effective user ID appears on one line.

## Behavior

`-u` prints one user ID, `-g` prints one group ID and `-G` lists group IDs. Add `-n` for names or `-r` for the real ID. The default report includes the real user, real group, differing effective IDs and memberships. Supply one user name or numeric UID to inspect a stored account. SELinux contexts and GNU NUL-delimited output are outside this interface.

[Command index](../../README.md)
