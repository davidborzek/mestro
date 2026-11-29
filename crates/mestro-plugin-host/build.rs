// The image's build-time variables are read with option_env! in
// manifest/mod.rs; a changed variable must recompile. The guard
// test there (build_rs_reruns_on_every_variable_read_here) pins
// this list to the source. Listed in CONTRIBUTING.md "Building for
// another image".
const IMAGE_VARS: &[&str] = &["MESTRO_PLUGIN_DIR"];

fn main() {
    for var in IMAGE_VARS {
        println!("cargo:rerun-if-env-changed={var}");
    }
}
