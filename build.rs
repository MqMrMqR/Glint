use std::{env, fs, io, path::Path};
// Original, scale-independent four-point glint for the shell and setup wizard.
fn icon(path: &Path) -> io::Result<()> {
    let mut bytes = vec![0, 0, 1, 0, 6, 0];
    let sizes = [16u32, 24, 32, 48, 64, 256];
    let mut offset = 6 + 16 * sizes.len() as u32;
    for s in sizes {
        let length = 40 + 4 * s * s + 4 * s * s.div_ceil(32);
        bytes.extend([s as u8, s as u8, 0, 0, 1, 0, 32, 0]);
        bytes.extend(length.to_le_bytes());
        bytes.extend(offset.to_le_bytes());
        offset += length;
    }
    for s in sizes {
        for n in [40, s, s * 2, 0x00200001, 0, 4 * s * s, 0, 0, 0, 0] {
            bytes.extend(n.to_le_bytes());
        }
        for j in (0..s).rev() {
            for i in 0..s {
                let norm = |a: u32| ((a as f32 + 0.5) * 2. / s as f32 - 1.).abs();
                let (x, y) = (norm(i), norm(j));
                let k = j as f32 / s as f32;
                let coverage = |d: f32| (d * s as f32 * 0.5 + 0.5).clamp(0., 1.);
                let alpha = coverage(0.31 - (x - 0.66).max(0.).hypot((y - 0.66).max(0.)));
                let shine = coverage((x - 0.785).hypot(y - 0.785) - 0.78);
                let mix = |a: f32, b: f32| (a + (b - a) * shine) as u8;
                bytes.extend([
                    mix(63. - 30. * k, 255.),
                    mix(29. - 9. * k, 158. + 37. * k),
                    mix(38. - 20. * k, 224. - 103. * k),
                    (255. * alpha) as u8,
                ]);
            }
        }
        bytes.resize(bytes.len() + (4 * s * s.div_ceil(32)) as usize, 0);
    }
    fs::write(path, bytes)
}
fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("Glint.ico");
    icon(&out)?;
    winresource::WindowsResource::new()
        .set("ProductName", "Glint")
        .set("FileDescription", "Glint")
        .set("CompanyName","MqMrMqR")
        .set_icon(&out.to_string_lossy())
        .set_manifest(r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo></assembly>"#)
        .compile()
}
