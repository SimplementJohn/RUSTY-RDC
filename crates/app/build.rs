fn main() {
    println!("cargo:rerun-if-changed=assets/icon");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_NAME");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    // A release build carries the version of its tag.
    let tag = std::env::var("GITHUB_REF_NAME")
        .ok()
        .filter(|_| std::env::var("GITHUB_REF_TYPE").as_deref() == Ok("tag"))
        .and_then(|tag| tag.strip_prefix('v').map(str::to_owned));
    let version = tag.unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    println!("cargo:rustc-env=RUSTY_RDC_VERSION={version}");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let numbers = version.split('-').next().unwrap_or_default().replace('.', ",");
    embed_resource::compile(
        "assets/icon/app.rc",
        [
            format!("APP_VERSION=\"{version}\""),
            format!("APP_VERSION_NUMBERS={numbers},0"),
        ],
    )
    .manifest_optional()
    .expect("the icon and version resources compile");
}
