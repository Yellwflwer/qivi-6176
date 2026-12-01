---
name: cross-platform-vst3-ci
description: >-
  Ensures 100% cross-platform Rust VST3 portability between Windows
  (x86_64-pc-windows-msvc) and macOS Universal (aarch64-apple-darwin +
  x86_64-apple-darwin), and configures GitHub Actions workflows to build,
  merge macOS Universal binaries with lipo, ad-hoc codesign, and publish .vst3
  artifacts. Use when editing Cargo/xtask build configs, platform-specific code,
  or GitHub Actions CI/release pipelines.
---

# Cross-Platform VST3 Compatibility & GitHub Actions CI

Follow these guidelines whenever configuring build files, writing platform-sensitive Rust code, or maintaining CI/CD pipelines for the VST3 plugin.

## 1. 100% Cross-Platform Rust Compatibility

Target platforms:
- **Windows**: `x86_64-pc-windows-msvc`
- **macOS Universal**: `aarch64-apple-darwin` (Apple Silicon) + `x86_64-apple-darwin` (Intel)

Portability rules:
- **Portable DSP & Math**: Avoid unguarded x86-only intrinsics (`std::arch::x86_64`) or OS-specific system calls in DSP crates. Gate any architecture-specific SIMD optimizations behind `#[cfg(target_arch = "...")]` with a verified scalar fallback.
- **Filesystem & Paths**: Always use `std::path::Path` / `PathBuf` (never hardcoded `/` or `\` separators).
- **Embedded Assets**: Bundle fonts, SVGs, and static lookup tables directly into the binary via `include_bytes!` / `include_str!` so `.vst3` bundles are completely self-contained on both Windows and macOS.
- **GUI Backend Portability**: Ensure the chosen `nih-plug` editor crate and graphics backend (`baseview` / OpenGL / Metal / DirectX / `femtovg` / `vello`) compile cleanly with default feature flags on both MSVC and Apple Clang without requiring undocumented local SDKs.
- **Toolchain Consistency**: Pin or document the minimum supported Rust version (e.g., via `rust-toolchain.toml` or `rust-version` in `Cargo.toml`) so local and CI builds behave identically.

## 2. GitHub Actions CI Workflow (`.github/workflows/build-vst3.yml`)

Configure parallel jobs for Windows and macOS Universal on push, pull request, and version tags (`v*`):

### Windows Job (`windows-latest`)
1. Checkout repo and set up stable Rust with target `x86_64-pc-windows-msvc` + `Swatinem/rust-cache@v2`.
2. Run verification: `cargo test --workspace` and `cargo clippy --workspace --all-targets`.
3. Build VST3 bundle:
   ```powershell
   cargo xtask bundle <crate> --release
   ```
4. Verify `target/bundled/<PluginName>.vst3` exists, archive it cleanly (e.g., `Compress-Archive`), and upload via `actions/upload-artifact@v4`.

### macOS Universal Job (`macos-latest`)
1. Checkout repo and set up stable Rust with both targets:
   ```bash
   rustup target add aarch64-apple-darwin x86_64-apple-darwin
   ```
2. Run verification: `cargo test --workspace`.
3. Build both architectures in release mode:
   ```bash
   cargo xtask bundle <crate> --release --target aarch64-apple-darwin
   cp -R target/bundled/<PluginName>.vst3 /tmp/<PluginName>-arm64.vst3

   cargo xtask bundle <crate> --release --target x86_64-apple-darwin
   cp -R target/bundled/<PluginName>.vst3 /tmp/<PluginName>-x86_64.vst3
   ```
4. Merge the Mach-O executables into a single Universal binary using `lipo`:
   ```bash
   mkdir -p dist
   cp -R /tmp/<PluginName>-arm64.vst3 dist/<PluginName>.vst3
   lipo -create \
     /tmp/<PluginName>-arm64.vst3/Contents/MacOS/<BinaryName> \
     /tmp/<PluginName>-x86_64.vst3/Contents/MacOS/<BinaryName> \
     -output dist/<PluginName>.vst3/Contents/MacOS/<BinaryName>
   ```
5. Verify the Universal binary contains both architectures:
   ```bash
   lipo -info dist/<PluginName>.vst3/Contents/MacOS/<BinaryName>
   # Must report both: x86_64 arm64
   ```
6. Ad-hoc codesign the `.vst3` bundle (mandatory on Apple Silicon so macOS does not terminate unsigned Mach-O binaries on load):
   ```bash
   codesign --force --deep --sign - dist/<PluginName>.vst3
   codesign --verify --deep --strict dist/<PluginName>.vst3
   ```
7. Package the bundle preserving macOS permissions and bundle metadata (`ditto -c -k --sequesterRsrc --keepParent dist/<PluginName>.vst3 <PluginName>-macos-universal.zip` or `zip -r -y`) and upload via `actions/upload-artifact@v4`.

*(Note: For public distribution outside local/CI testing, document optional Developer ID signing and `xcrun notarytool` notarization using repository secrets.)*

## 3. CI & Release Verification Checklist

1. Validate workflow YAML syntax and ensure `<crate>`, `<PluginName>`, and `<BinaryName>` match `Cargo.toml` and `bundler.toml`.
2. Confirm `lipo -info` explicitly verifies both `arm64` and `x86_64` in the macOS job log.
3. Confirm `codesign --verify --deep --strict` succeeds before packaging the macOS `.vst3`.
4. Confirm both Windows and macOS `.vst3` artifacts are uploaded with clear platform- and target-labeled filenames.
