//! Compiles the XPC shim (DESIGN §7.2). Its `_Static_assert` lines check the hand-written numbers against the SDK (DESIGN §5.1).

fn main() {
    println!("cargo::rerun-if-changed=csrc/xpc_shim.c");
    println!("cargo::rerun-if-changed=csrc/xpc_shim.h");
    // Blocks are on by default in clang for macOS. XPC and dispatch are in libSystem, so nothing extra is linked.
    cc::Build::new().file("csrc/xpc_shim.c").std("c17").warnings(true).extra_warnings(true).warnings_into_errors(true).compile("xpc_shim");
}
