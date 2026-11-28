# PDEA: Policy-Driven Exact Arithmetic

An exact rational arithmetic core in Rust, for native use and WebAssembly,
with explicit policies for size, overflow, approximation and work.

[![Mechatron Prime CI](https://img.shields.io/endpoint?url=https%3A%2F%2Fthelio-nixos.tail66c90.ts.net%2Fbadges%2Fpdea.json&style=for-the-badge)](https://thelio-nixos.tail66c90.ts.net/mechatron-prime/)

Status: `./test` builds and checks a static musl CLI and two
wasm32-unknown-unknown modules. The default profile is exact128-e8.
exact128-e12 is a second compile-time build. Exact(64) is still unfrozen.
See [INTENT.md](INTENT.md),
[PLAN.md](PLAN.md), the specification in [docs/spec/](docs/spec/), and the
measurement in
[docs/plan_context/exact-64-128-experiment.md](docs/plan_context/exact-64-128-experiment.md).

```
./test
./build
```

`./build` publishes `bin/<os>-<arch>/pdea` for the host. The flake builds
`x86_64-linux`.
