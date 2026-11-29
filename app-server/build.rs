fn main() -> Result<(), Box<dyn std::error::Error>> {
    let files = [
        "../browser-worker/protocol/kupotato/browserworker/v1/worker.proto",
        "../user-browser/protocol/kupotato/userbrowser/v1/user_browser.proto",
    ];
    tonic_prost_build::configure()
        .build_server(true)
        .server_mod_attribute(".", "#[cfg(test)]")
        .compile_protos(
            &files,
            &["../browser-worker/protocol", "../user-browser/protocol"],
        )?;
    for file in files {
        println!("cargo:rerun-if-changed={file}");
    }
    Ok(())
}
