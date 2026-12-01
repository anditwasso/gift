# Gift Browser Playground

Open [index.html](index.html) directly to explore the four embedded language sketches. The page uses a JavaScript simulation to visualize source and control-flow ideas. The examples are embedded in the HTML file.

To serve the same page locally, run this command from the repository root:

```sh
python -m http.server 8080 --directory playground
```

Open `http://localhost:8080/`. The playground's diagnostics and visualizations describe its simulation. Use the [compiler quickstart](../docs/guides/QUICKSTART_HUMAN_5MIN.md) to run actual Gift programs, emit Wasm and inspect a proof certificate. The [trust boundary](../TRUST_BOUNDARY.md) documents the separate verification paths.
