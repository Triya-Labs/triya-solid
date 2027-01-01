<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# 4. Samples, scripts and AI agents

## The sample library
**Samples…** on the toolbar opens eleven finished vessels and eight exchangers. Open one, change
it, draw it: a sample opens as an ordinary design (one undo step takes it away again).

Six of them are also cards on the **Start page** (the house at the top left), under *Pressure vessels
and heat exchangers*. A card opens its example in a tab of its own and builds the solid.

| Id | Sample |
| --- | --- |
| `vessel-a` | Process vessel on a skirt (cone, six nozzles, manway with davit, limpet coil, chairs) |
| `vessel-b` | Horizontal drum on saddles |
| `vessel-c` | Small vessel on legs |
| `nozzles` | Vessel with every kind of nozzle (leaning, turned under the skirt, nozzle on nozzle, manways) |
| `column` | Column with trays, platform and ladder |
| `separator` | Horizontal separator with internals |
| `jacketed-reactor` | Jacketed reactor on brackets |
| `knock-out-drum` | Knock-out drum on a skirt |
| `air-receiver` | Air receiver on legs |
| `storage-on-lugs` | Storage vessel with hemispherical heads on lugs |
| `filter-bolted-cover` | Basket filter with a bolted cover |
| `hx-aes`, `hx-bem`, `hx-beu`, `hx-ael`, `hx-aep`, `hx-aet`, `hx-aew`, `hx-akt` | one TEMA exchanger of each common type |

In the web app a link opens a sample: `https://triya-solid.openengtools.com/?sample=hx-beu`. Add
`&regenerate` to build it at once (`&join` joins the nozzles; `&shell` leaves the attachments out).

## Commands
Everything in the workspace is a command, and every command can be run from a script, the
command line or an AI agent: `vessel.sample.open {"id": "column"}`, `vessel.regenerate`,
`vessel.ga.generate`, `vessel.weights`, `hx.new {"designation": "BEU 450-4877"}`, …
`triya-cli commands` lists them all with their parameters.

A script is a JSON object with a list of commands:

```json
{
  "commands": [
    {"command": "vessel.sample.open", "params": {"id": "air-receiver"}},
    {"command": "vessel.regenerate", "params": {}},
    {"command": "vessel.ga.generate", "params": {}},
    {"command": "vessel.ga.export", "params": {"format": "pdf", "path": "air-receiver.pdf"}}
  ]
}
```

Run it with `triya-cli run script.json --out air-receiver.step`.

## AI agents (MCP)
`triya-cli mcp` is an MCP server on standard input and output; it reports itself as
`triya-solid`. Point your agent at it and ask for a vessel in words: the agent sees the same
commands, with their schemas.
