use spirv_builder::SpirvBuilder;

fn main() {
    let built = SpirvBuilder::new("../shaders", "spirv-unknown-vulkan1.2")
        .build()
        .expect("the shaders crate compiles for the GPU");
    println!("cargo::rustc-env=SHADERS_SPV={}", built.module.unwrap_single().display());
}
