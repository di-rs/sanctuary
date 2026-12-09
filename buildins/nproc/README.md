# nproc

Report the number of logical processors available for a job.

## Apply a thread budget

<!-- cli-example -->

```sh
export OMP_NUM_THREADS=4 OMP_THREAD_LIMIT=3
cargo run -q -p nproc -- --ignore=1
```

The example prints 2. By default Rust queries the parallelism available to the process, including supported affinity and cgroup restrictions. A positive first entry in `OMP_NUM_THREADS` supplies the count, capped by a positive `OMP_THREAD_LIMIT`. Use `--all` to ignore the OpenMP variables and, on Linux, query the configured processor count through sysconf. Other Unix systems use the available parallelism estimate for `--all`. `--ignore=N` subtracts N and always leaves at least one processor. Failure to obtain a processor count falls back to one.

[GNU nproc](https://www.gnu.org/software/coreutils/manual/html_node/nproc-invocation.html) · [All commands](../../README.md#commands)
