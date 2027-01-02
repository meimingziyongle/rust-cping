// 品牌资源：把程序图标与基础版本信息写进 Windows EXE（资源管理器 / 任务栏 / Alt+Tab）。
// 由 apps/rscping-gui/build.rs 与 apps/rscping-cli/build.rs 共同 include。

fn main() {
    #[cfg(windows)]
    {
        use std::path::PathBuf;

        let manifest_dir =
            PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|apps| apps.parent())
            .expect("crate 应位于 apps/<name> 下");
        // rc.exe 在 OUT_DIR 下运行，相对路径会解析失败，这里统一用绝对路径。
        let icon = repo_root
            .join("docs")
            .join("brand")
            .join("app-icon")
            .join("rscping.ico");
        let icon = icon.to_string_lossy().into_owned();
        println!("cargo:rerun-if-changed={icon}");

        let mut res = winresource::WindowsResource::new();
        res.set_icon(&icon)
            .set("ProductName", "rscping")
            .set("FileDescription", "rscping - subnet ping for Windows")
            .set("LegalCopyright", "Apache-2.0 OR MIT");
        if let Err(err) = res.compile() {
            panic!("编译 Windows 资源失败（图标 {icon}）：{err}");
        }
    }
}
