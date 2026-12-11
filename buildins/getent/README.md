# getent

Query account, host, service and protocol databases.

## Look up the TCP protocol number

<!-- cli-example -->

```sh
cargo run -q -p getent -- protocols tcp
```

The result identifies TCP as protocol 6. Pass multiple keys to query in order.
A missing key sets exit status 2 and other matching keys still produce rows.

The `passwd` and `group` databases resolve keyed queries using the host account
service. Use `-s files` to query local text files explicitly. Unkeyed queries
enumerate the local files. The `hosts`, `protocols`, `services` and `networks`
databases use the local system tables. DNS queries, shadow entries and external
name service plugins for network records are outside this scope.

[Command index](../../README.md)
