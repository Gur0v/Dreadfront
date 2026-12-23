# Dreadfront

A real-time strategy game about swallowing the map. Native desktop, written in Rust down to the shaders.

```bash
cargo run --release
```

Click free land to spawn, then click land next to yours to push into it. Drag to pan, scroll to zoom.
Your troops and land are in the window title.

You need `rustup` (it fetches the pinned nightly), a C++ compiler, a Vulkan, Metal or DX12 GPU and, on x86, a CPU with AVX2.
The first build is slow because it also builds the shader compiler.

| Crate | What it is |
|---|---|
| `tile` | How one map tile is packed into a `u32`, shared by the CPU and the GPU |
| `sim` | The deterministic game rules: integers only, no dependencies |
| `shaders` | GPU code, compiled from Rust with rust-gpu |
| `game` | The window, input and renderer (winit + wgpu) |

Tests: `cargo test --workspace`. Commits follow [Conventional Commits](https://www.conventionalcommits.org).

## License

Code: [PolyForm Noncommercial 1.0.0](LICENSE.md). Everything in `assets/`: [CC BY-NC-SA 4.0](assets/LICENSE.txt).
