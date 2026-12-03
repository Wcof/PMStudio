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
            let content = fs::read_to_string(path)?;
            let reference = reference.as_object_mut().ok_or("参考材料必须是映射")?;
            reference.remove("path");
            reference.insert("content".into(), content.into());
        }
    }
    let output = PathBuf::from(env::var("OUT_DIR")?).join("method-catalog.json");
    fs::write(output, serde_json::to_vec(&registry)?)?;
    Ok(())
}
