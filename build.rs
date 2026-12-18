//! 将有版本管理的 Markdown 方法打包，避免运行依赖源码目录。
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=methods");
    let mut registry: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string("methods/registry.json")?)?;
    for method in &mut registry {
        let filename = method["path"].as_str().ok_or("方法缺少 path")?;
        let body = fs::read_to_string(filename)?;
        let object = method.as_object_mut().ok_or("方法登记必须是映射")?;
        object.remove("path");
        object.insert("body".into(), body.into());
        let references = object
            .get_mut("references")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or("方法缺少 references")?;
        for reference in references {
            let path = reference["path"].as_str().ok_or("参考材料缺少 path")?;
            println!("cargo:rerun-if-changed={path}");
            let content = fs::read_to_string(path)?;
            let reference = reference.as_object_mut().ok_or("参考材料必须是映射")?;
            reference.remove("path");
            reference.insert("content".into(), content.into());
        }
    }
    let output = PathBuf::from(env::var("OUT_DIR")?).join("method-catalog.json");
    fs::write(output, serde_json::to_vec(&registry)?)?;
    // 同一套画布既供 Skill 安装，也供独立工作空间管理旧项目。
    let canvas = "src/canvas";
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(format!("{canvas}/manifest.json"))?)?;
    let mut assets = std::collections::BTreeMap::new();
    println!("cargo:rerun-if-changed={canvas}");
    println!("cargo:rerun-if-changed=src/studio");
    let mut names = vec!["manifest.json"];
    for group in ["browser", "runtime"] {
        for entry in manifest[group].as_array().ok_or("画布清单缺少资源列表")? {
            names.push(entry.as_str().ok_or("画布资源名称无效")?);
        }
    }
    for name in names {
        assets.insert(
            format!("canvas/{name}"),
            fs::read_to_string(format!("{canvas}/{name}"))?,
        );
    }
    for entry in fs::read_dir("src/studio")? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("无效的应用资源名称")?;
        if name != "bootstrap.mjs"
            && matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("html" | "mjs" | "css")
            )
        {
            assets.insert(name.to_owned(), fs::read_to_string(path)?);
        }
    }
    fs::write(
        PathBuf::from(env::var("OUT_DIR")?).join("studio.json"),
        serde_json::to_vec(&assets)?,
    )?;
    Ok(())
}
