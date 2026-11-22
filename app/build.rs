//! Bundles `data/` (the application icon) into the binary as a GResource.

fn main() {
    glib_build_tools::compile_resources(
        &["data"],
        "data/gloaming.gresource.xml",
        "gloaming.gresource",
    );
}
