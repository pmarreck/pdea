# PDEA: Policy-Driven Exact Arithmetic

An exact rational arithmetic core in Rust, for native use and WebAssembly,
with explicit policies for size, overflow, approximation and work.

Status: `./test` builds and checks a static musl CLI and a
wasm32-unknown-unknown module. Four packed profiles are implemented as an
experiment; the field layout is still open. See [INTENT.md](INTENT.md),
[PLAN.md](PLAN.md), the specification in [docs/spec/](docs/spec/), and the
measurement in
[docs/plan_context/exact-64-128-experiment.md](docs/plan_context/exact-64-128-experiment.md).

```
./test
./build
```

`./build` publishes `bin/<os>-<arch>/pdea` for the host. The flake builds
`x86_64-linux`.
