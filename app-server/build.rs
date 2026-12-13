fn main() -> Result<(), Box<dyn std::error::Error>> {
    let files = [
        "../spec/proto/kupotato/browser/v1/cookie.proto",
        "../spec/proto/kupotato/browserworker/v1/browser_worker.proto",
        "../spec/proto/kupotato/userbrowser/v1/user_browser.proto",
    ];
    tonic_prost_build::configure()
        .build_server(true)
        .server_mod_attribute(".", "#[cfg(test)]")
        .compile_protos(&files, &["../spec/proto"])?;
    for file in files {
        println!("cargo:rerun-if-changed={file}");
    }
    Ok(())
}
