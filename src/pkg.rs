use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub description: String,
    pub dependencies: Vec<(String, String)>,
}

impl Manifest {
    pub fn default_for(name: &str) -> Self {
        Self {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            entry: "src/main.cook".to_string(),
            description: "cooked up with the cook programming language".to_string(),
            dependencies: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let mut m = Self::default_for("app");
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_string();
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                if section == "package" || section.is_empty() {
                    match key.as_str() {
                        "name" => m.name = val,
                        "version" => m.version = val,
                        "entry" => m.entry = val,
                        "description" => m.description = val,
                        _ => {}
                    }
                } else if section == "dependencies" {
                    m.dependencies.push((key, val));
                }
            }
        }
        Ok(m)
    }

    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        out.push_str("[package]\n");
        out.push_str(&format!("name = {:?}\n", self.name));
        out.push_str(&format!("version = {:?}\n", self.version));
        out.push_str(&format!("entry = {:?}\n", self.entry));
        out.push_str(&format!("description = {:?}\n", self.description));
        out.push_str("\n[dependencies]\n");
        for (k, v) in &self.dependencies {
            out.push_str(&format!("{k} = {:?}\n", v));
        }
        out
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        fs::write(path, self.to_toml())
            .map_err(|e| format!("failed to write {}: {e}", path.display()))
    }
}

fn escape_cook_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            _ => out.push(c),
        }
    }
    out
}

pub fn validate_pkg_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("package name cannot be empty".to_string());
    }
    if name == "." || name == ".." {
        return Err(format!("invalid package name `{name}`"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "invalid package name `{name}` — only [a-zA-Z0-9_-] characters are allowed"
        ));
    }
    Ok(())
}

fn safe_module_dst(modules_dir: &Path, pkg_name: &str) -> Result<PathBuf, String> {
    validate_pkg_name(pkg_name)?;
    let canon_modules = modules_dir
        .canonicalize()
        .map_err(|e| format!("failed to canonicalize {}: {e}", modules_dir.display()))?;
    let dst = canon_modules.join(pkg_name);
    if !dst.starts_with(&canon_modules) || dst == canon_modules {
        return Err(format!("path traversal blocked for package `{pkg_name}`"));
    }
    if let Ok(meta) = fs::symlink_metadata(&dst) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "refusing to operate on symlinked package directory `{pkg_name}`"
            ));
        }
        let canon_dst = dst
            .canonicalize()
            .map_err(|e| format!("failed to canonicalize {}: {e}", dst.display()))?;
        if !canon_dst.starts_with(&canon_modules) || canon_dst == canon_modules {
            return Err(format!("path traversal blocked for package `{pkg_name}`"));
        }
    }
    Ok(dst)
}

pub fn init_project(dir: &Path, name: &str) -> Result<(), String> {
    fs::create_dir_all(dir.join("src")).map_err(|e| format!("mkdir src: {e}"))?;
    fs::create_dir_all(dir.join("tests")).map_err(|e| format!("mkdir tests: {e}"))?;

    let manifest = Manifest::default_for(name);
    manifest.save(&dir.join("cook.toml"))?;

    let main_cook = concat!(
        "cook greet(who = \"chat\") {\n",
        "    yeet \"yo ${who}, let him cook\"\n",
        "}\n",
        "\n",
        "yap(greet())\n",
        "bet(2 + 2 == 4, \"math ain't mathing\")\n",
    );
    fs::write(dir.join("src/main.cook"), main_cook).map_err(|e| e.to_string())?;

    let escaped_name = escape_cook_str(name);
    let test_cook = format!(
        concat!(
            "yoink {{ describe, test, expect }} from \"testing\"\n",
            "\n",
            "describe(\"{name}\", cook() {{\n",
            "    test(\"basic vibe check\", cook() {{\n",
            "        expect(2 + 2).to_be(4)\n",
            "        expect(\"cook\").to_contain(\"oo\")\n",
            "    }})\n",
            "}})\n",
        ),
        name = escaped_name
    );
    fs::write(dir.join("tests/main.test.cook"), test_cook).map_err(|e| e.to_string())?;

    let readme = format!(
        "# {name}\n\nBuilt with [`cook`](https://ahmed-rahil.github.io/cook) — the standalone Gen-Z programming language.\n\n```sh\ncook run src/main.cook\ncook test\ncook fmt\ncook build src/main.cook -o {name}\n```\n"
    );
    fs::write(dir.join("README.md"), readme).map_err(|e| e.to_string())?;
    fs::write(dir.join(".gitignore"), "cook_modules/\n*.cooked\ndist/\n").map_err(|e| e.to_string())?;
    Ok(())
}

/// Add a dependency (local path or git URL) into `cook_modules/`, updating `cook.toml` and `cook.lock`.
pub fn add_package(project_dir: &Path, spec: &str) -> Result<(String, String), String> {
    let manifest_path = project_dir.join("cook.toml");
    let mut manifest = if manifest_path.exists() {
        Manifest::load(&manifest_path)?
    } else {
        let dir_name = project_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app");
        Manifest::default_for(dir_name)
    };

    let modules_dir = project_dir.join("cook_modules");
    fs::create_dir_all(&modules_dir).map_err(|e| format!("mkdir cook_modules: {e}"))?;

    let local_path = Path::new(spec);
    let (pkg_name, resolved_spec) = if local_path.exists() {
        let pkg_name = if local_path.join("cook.toml").exists() {
            Manifest::load(&local_path.join("cook.toml"))?.name
        } else {
            local_path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("invalid package path")?
                .to_string()
        };
        let dst = safe_module_dst(&modules_dir, &pkg_name)?;
        if dst.exists() {
            fs::remove_dir_all(&dst).map_err(|e| e.to_string())?;
        }
        copy_dir_recursive(local_path, &dst)?;
        (pkg_name, format!("path:{}", local_path.display()))
    } else if spec.starts_with("https://") || spec.starts_with("http://") || spec.starts_with("git@") || spec.ends_with(".git") {
        let pkg_name = spec
            .trim_end_matches('/')
            .trim_end_matches(".git")
            .rsplit('/')
            .next()
            .ok_or("cannot infer package name from git URL")?
            .to_string();
        let dst = safe_module_dst(&modules_dir, &pkg_name)?;
        if dst.exists() {
            fs::remove_dir_all(&dst).map_err(|e| e.to_string())?;
        }
        let status = Command::new("git")
            .args(["clone", "--depth", "1", "--", spec, &dst.to_string_lossy()])
            .status()
            .map_err(|e| format!("failed to run git clone: {e}"))?;
        if !status.success() {
            return Err(format!("git clone failed for {spec}"));
        }
        (pkg_name, format!("git:{spec}"))
    } else {
        return Err(format!(
            "cannot resolve package `{spec}` — pass a local directory path or a git URL (e.g. https://github.com/user/pkg.git)"
        ));
    };

    if let Some((_, existing)) = manifest.dependencies.iter_mut().find(|(k, _)| k == &pkg_name) {
        *existing = resolved_spec.clone();
    } else {
        manifest.dependencies.push((pkg_name.clone(), resolved_spec.clone()));
    }
    manifest.save(&manifest_path)?;
    write_lockfile(project_dir, &manifest)?;
    Ok((pkg_name, resolved_spec))
}

pub fn install_all(project_dir: &Path) -> Result<Vec<String>, String> {
    let manifest_path = project_dir.join("cook.toml");
    if !manifest_path.exists() {
        return Err("no cook.toml found in current directory — run `cook init` first".to_string());
    }
    let manifest = Manifest::load(&manifest_path)?;
    let mut installed = Vec::new();
    for (name, spec) in manifest.dependencies {
        validate_pkg_name(&name)?;
        let raw = spec
            .strip_prefix("path:")
            .or_else(|| spec.strip_prefix("git:"))
            .unwrap_or(&spec);
        let (n, _) = add_package(project_dir, raw)?;
        installed.push(format!("{n} ({name})"));
    }
    Ok(installed)
}

pub fn remove_package(project_dir: &Path, name: &str) -> Result<(), String> {
    validate_pkg_name(name)?;
    let manifest_path = project_dir.join("cook.toml");
    let mut manifest = Manifest::load(&manifest_path)?;
    let before = manifest.dependencies.len();
    manifest.dependencies.retain(|(k, _)| k != name);
    if manifest.dependencies.len() == before {
        return Err(format!("package `{name}` is not in cook.toml"));
    }
    let modules_dir = project_dir.join("cook_modules");
    if modules_dir.exists() {
        let mod_dir = safe_module_dst(&modules_dir, name)?;
        if mod_dir.exists() {
            fs::remove_dir_all(&mod_dir).map_err(|e| e.to_string())?;
        }
    }
    manifest.save(&manifest_path)?;
    write_lockfile(project_dir, &manifest)?;
    Ok(())
}

fn write_lockfile(project_dir: &Path, manifest: &Manifest) -> Result<(), String> {
    let mut out = String::from("# Auto-generated by cook — do not edit manually\nversion = 1\n\n");
    for (name, spec) in &manifest.dependencies {
        let hash = crate::stdlib::crypto::sha256_hex(format!("{name}={spec}").as_bytes());
        out.push_str(&format!("[[package]]\nname = {:?}\nsource = {:?}\nchecksum = {:?}\n\n", name, spec, &hash[..16]));
    }
    fs::write(project_dir.join("cook.lock"), out).map_err(|e| e.to_string())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let fname = entry.file_name();
        if fname == ".git" || fname == "cook_modules" {
            continue;
        }
        let s = entry.path();
        let d: PathBuf = dst.join(fname);
        if s.is_dir() {
            copy_dir_recursive(&s, &d)?;
        } else {
            fs::copy(&s, &d).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
