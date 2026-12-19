// The protocol's one source is the relay's own copy.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto = "../../servers/sango-spectate-server/proto/spectate.proto";
    println!("cargo:rerun-if-changed={proto}");
    prost_build::compile_protos(&[proto], &["../../servers/sango-spectate-server/proto"])?;
    Ok(())
}
