use std::path::{Path, PathBuf};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("aarch64")
    {
        return;
    }

    let mlx_c_dir = PathBuf::from("mlx-c");
    if !mlx_c_dir.join("CMakeLists.txt").exists() {
        panic!("mlx-c directory not found in crates/cohere-mlx/mlx-c");
    }

    let deployment_target =
        std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "14.0".to_string());

    let mut cfg = cmake::Config::new(&mlx_c_dir);
    cfg.define("MLX_BUILD_TESTS", "OFF")
        .define("MLX_BUILD_EXAMPLES", "OFF")
        .define("MLX_BUILD_BENCHMARKS", "OFF")
        .define("MLX_C_BUILD_EXAMPLES", "OFF")
        .define("BUILD_SHARED_LIBS", "OFF")
        .define("CMAKE_OSX_DEPLOYMENT_TARGET", &deployment_target);

    if let Ok(src) = std::env::var("MLX_SRC_DIR") {
        if Path::new(&src).join("CMakeLists.txt").exists() {
            cfg.define("FETCHCONTENT_SOURCE_DIR_MLX", src);
        }
    }

    let dst = cfg.build();

    let lib_dir = dst.join("lib");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    let lib64_dir = dst.join("lib64");
    if lib64_dir.exists() {
        println!("cargo:rustc-link-search=native={}", lib64_dir.display());
    }

    println!("cargo:rustc-link-lib=static=mlxc");
    println!("cargo:rustc-link-lib=static=mlx");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=Accelerate");
    println!("cargo:rustc-link-lib=framework=MetalPerformanceShaders");
    println!("cargo:rustc-link-lib=c++");

    let clang_rt = std::process::Command::new("clang")
        .args(["--print-file-name", "libclang_rt.osx.a"])
        .output()
        .expect("failed to run clang --print-file-name");
    let clang_rt_path = String::from_utf8(clang_rt.stdout)
        .expect("non-utf8 clang output")
        .trim()
        .to_string();
    if Path::new(&clang_rt_path).exists() {
        println!("cargo:rustc-link-arg={clang_rt_path}");
    }

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let target_dir = Path::new(&out_dir)
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(|p| p.parent())
        .expect("cannot derive target dir from OUT_DIR");

    if let Some(metallib) = find_file(&dst, "mlx.metallib") {
        let dest = target_dir.join("mlx.metallib");
        std::fs::copy(&metallib, &dest).unwrap_or_else(|e| {
            panic!(
                "Failed to copy {} → {}: {}",
                metallib.display(),
                dest.display(),
                e
            )
        });
    } else {
        println!("cargo:warning=mlx.metallib not found in cmake build tree");
    }

    println!("cargo:rerun-if-changed=mlx-c/CMakeLists.txt");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MLX_SRC_DIR");
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.is_file() && path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        }
    }
    None
}
