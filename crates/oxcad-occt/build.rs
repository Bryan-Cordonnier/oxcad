fn main() {
    cxx_build::bridge("src/lib.rs")
        .file("cpp/facade.cc")
        .std("c++17")
        // shortcut: Debian's include path, make it a setting when we build elsewhere (Flatpak).
        .flag("-isystem/usr/include/opencascade")
        .compile("oxcad-facade");
    for lib in [
        "TKShHealing",
        "TKOffset",
        "TKFillet",
        "TKMesh",
        "TKBO",
        "TKPrim",
        "TKTopAlgo",
        "TKBRep",
        "TKGeomBase",
        "TKG3d",
        "TKG2d",
        "TKMath",
        "TKernel",
    ] {
        println!("cargo:rustc-link-lib=dylib={lib}");
    }
    println!("cargo:rerun-if-changed=cpp/facade.cc");
    println!("cargo:rerun-if-changed=cpp/facade.h");
}
