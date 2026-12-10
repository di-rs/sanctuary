# factor

Print the prime factors of unsigned integers.

## Run factor

<!-- cli-example -->

```sh
cargo run -q -p factor -- --exponents 360
```

The result is `360: 2^3 3^2 5`.

## Input and output

Pass decimal integers as operands or pipe whitespace-separated numbers on stdin. Each accepted integer produces one line. Factors are sorted and repeated unless `-h` or `--exponents` is given. Zero and one produce an empty list. Invalid inputs produce diagnostics and status 1, and subsequent numbers are still processed.

This implementation accepts integers up to `18446744073709551615` (`u64::MAX`).

## How factorization works

The implementation removes small prime factors first. It then uses Miller–Rabin primality tests with a fixed 64-bit witness set and splits composites with Brent’s variant of Pollard’s rho algorithm. Products use 128-bit intermediates before modular reduction. The catalog checks a prime near the 64-bit limit, a product of two large primes and the maximum 64-bit integer against GNU factor output.

[Command index](../../README.md)
