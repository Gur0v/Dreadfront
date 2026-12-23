//! Compiles the shaders to the SPIR-V file named by the argument.

use spirv_builder::SpirvBuilder;

fn main() {
    let to = std::env::args().nth(1).expect("where to put the shaders");
    let built = SpirvBuilder::new("..", "spirv-unknown-vulkan1.2")
        .build()
        .expect("the shaders crate compiles for the GPU");
    std::fs::copy(built.module.unwrap_single(), to).expect("the shaders can be saved");
}
