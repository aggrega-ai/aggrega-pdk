# label-transform (Go fixture)

A small Go governance plugin for the governance socket's `label-transform`
role. Its `mutate` export reads a `MutatorInput` payload and emits a
`MutatorOutput` carrying one JSON Patch per node, in sorted node order. Each
patch is one `add` that sets the label `fixture.aggrega-pdk/touched` to
`label-transform-go` on that node. A non-empty `label_value` string in the
attachment's settings replaces `label-transform-go` as the value written.

The socket's wire carries canonical CBOR in both directions, read and
written through the generated codec on the payload type
(`in.DecodeCBOR(...)` and `out.EncodeCBOR()`). The patch documents the
output carries are JSON: the socket carries them verbatim and neither
side reads into them.

## Build

Standard Go required (the build targets `GOOS=wasip1`). Run from this
directory:

```sh
bash build.sh
```

Destination resolution:

1. `$AGGREGA_PDK_WASM_OUT` if set — explicit override (the `aggrega-cli`
   test harness sets it when it builds this example as a fixture, staging
   into a temporary directory).
2. Otherwise, the PDK's own `testdata/` directory.

## Source-level dependency

This fixture consumes the PDK via a `replace` directive in `go.mod`
pointing at the PDK source in this repository at `../../`. The ABI module
it depends on resolves from the module proxy at the released version its
`go.mod` names. A plugin copied out of this repository drops the `replace`
and requires the published `github.com/aggrega-ai/aggrega-pdk/go` instead.
