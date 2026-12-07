// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

// Fixture pack-source-probe plugin for the Aggrega Wasm runtime, authored with
// the Go PDK and built with the standard Go toolchain for GOOS=wasip1.
//
// It exercises the aggrega_pack_source host function end-to-end: the probe
// export reads "op\npath" from its input, asks the host to pack that selection
// of the acquired source through aggrega.PackSource, and returns the resulting
// SourceProjection as JSON. On any failure (including a sandbox rejection of a
// path escaping the source root) it returns the in-band failure as
// "code=<code> message=<message>", so a host-side test can assert the failure
// surface without special-casing the call.
//
// It self-describes as a provider plugin whose probe export declares the
// aggrega_pack_source host function, so the load-time cross-check of the
// descriptor's declared host functions against the binary's imports covers it.
//
// Build: GOOS=wasip1 GOARCH=wasm go build -buildmode=c-shared -o pack-source-probe-go.wasm ./
package main

import (
	"encoding/json"
	"errors"
	"strings"

	pdk "github.com/extism/go-pdk"

	"github.com/aggrega-ai/aggrega-pdk/go/pkg/aggrega"
)

// descriptor is the static describe() self-report: a provider plugin whose
// probe export imports the aggrega_pack_source host function.
func descriptor() aggrega.PluginDescriptor {
	return aggrega.PluginDescriptor{
		AbiVersion:  aggrega.APIVersion,
		PluginType:  "provider",
		Description: "Probe the aggrega_pack_source host function end-to-end.",
		Exports: []aggrega.PluginExport{{
			Name:          "probe",
			HostFunctions: []string{"aggrega_pack_source"},
		}},
		Metadata: &aggrega.PluginDescriptorMeta{Author: "aggrega", License: "Apache-2.0"},
	}
}

//go:wasmexport describe
func describe() int32 {
	out, err := aggrega.MarshalDescriptor(descriptor())
	if err != nil {
		pdk.SetError(err)
		return 1
	}
	pdk.Output(out)
	return 0
}

//go:wasmexport probe
func probe() int32 {
	op, path, _ := strings.Cut(string(pdk.Input()), "\n")

	projection, err := aggrega.PackSource(op, path)
	if err != nil {
		pdk.OutputString(failureOutput(err))
		return 0
	}
	out, err := json.Marshal(projection)
	if err != nil {
		pdk.OutputString(failureOutput(err))
		return 0
	}
	pdk.Output(out)
	return 0
}

// failureOutput carries a host failure out as its machine-matchable code beside
// the preserved message; a failure with no code is carried as its message.
func failureOutput(err error) string {
	var he *aggrega.HostError
	if !errors.As(err, &he) {
		return err.Error()
	}
	return "code=" + he.Code + " message=" + he.Error()
}

func main() {}
