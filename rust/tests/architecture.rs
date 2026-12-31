//! Check direct crate/self/super paths. Indirect aliases and macros need compiler resolution.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use syn::ext::IdentExt;
use syn::visit::Visit;
use syn::UseTree;

struct CrateRoots {
    depth: usize,
    modules: Vec<String>,
}

impl CrateRoots {
    // Stop at the first ordinary name. A local sibling named dashboard is not crate::dashboard.
    fn segment(&mut self, depth: usize, ident: &syn::Ident) -> Option<usize> {
        match ident.to_string().as_str() {
            "crate" => Some(0),
            "self" => Some(depth),
            "super" => depth.checked_sub(1),
            _ => {
                if depth == 0 {
                    self.modules.push(ident.unraw().to_string());
                }
                None
            }
        }
    }

    fn imports(&mut self, tree: &UseTree, depth: usize) {
        match tree {
            UseTree::Group(group) => {
                for item in &group.items {
                    self.imports(item, depth);
                }
            }
            UseTree::Path(path) => {
                if let Some(next) = self.segment(depth, &path.ident) {
                    self.imports(&path.tree, next);
                }
            }
            UseTree::Name(name) => {
                self.segment(depth, &name.ident);
            }
            UseTree::Rename(rename) => {
                self.segment(depth, &rename.ident);
            }
            UseTree::Glob(_) if depth == 0 => self.modules.push("*".into()),
            UseTree::Glob(_) => {}
        }
    }
}

impl<'ast> Visit<'ast> for CrateRoots {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.imports(&item.tree, self.depth);
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.depth += 1;
        syn::visit::visit_item_mod(self, item);
        self.depth -= 1;
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut depth = self.depth;
        for part in &path.segments {
            let Some(next) = self.segment(depth, &part.ident) else {
                break;
            };
            depth = next;
        }
        syn::visit::visit_path(self, path);
    }
}

#[test]
fn recognizes_groups_aliases_and_paths_but_not_strings() {
    let mut roots = CrateRoots {
        depth: 1,
        modules: vec![],
    };
    roots.visit_file(&syn::parse_quote! {
        use crate::{dashboard::Foo, alert as a};
        fn f() { crate::sync::run("crate::cli::ignored"); }
    });
    assert_eq!(roots.modules, ["dashboard", "alert", "sync"]);
}

#[test]
fn root_globs_are_distinct_from_local_test_imports() {
    let mut roots = CrateRoots {
        depth: 1,
        modules: vec![],
    };
    roots.visit_file(&syn::parse_quote! {
        use crate::*;
        use super::*;
        mod tests { use super::*; }
    });
    assert_eq!(roots.modules, ["*", "*"]);
}

#[test]
fn relative_paths_must_reach_the_crate_root() {
    let mut roots = CrateRoots {
        depth: 1,
        modules: vec![],
    };
    roots.visit_file(&syn::parse_quote! {
        use self::dashboard;
        use super::{common::{self, dashboard}, alert as a};
        mod nested {
            use super::{dashboard, super::{sync as s, profile_config::*}};
            fn f(_: super::dashboard::Local) {
                self::super::super::project_status_command::run();
                Vec::<super::super::r#dashboard::Item>::new();
            }
        }
        use super::http;
    });
    assert_eq!(
        roots.modules,
        [
            "common",
            "alert",
            "sync",
            "profile_config",
            "project_status_command",
            "dashboard",
            "http"
        ]
    );
}

// Use declarations for depth, and physical paths for policy. For example, the
// the status contract owns render.rs via #[path] despite sharing a directory.
fn children(
    items: &[syn::Item],
    dir: &Path,
    default_dir: &Path,
    depth: usize,
    out: &mut Vec<(PathBuf, usize)>,
) {
    for item in items {
        let syn::Item::Mod(module) = item else {
            continue;
        };
        let name = module.ident.to_string();
        let explicit = module
            .attrs
            .iter()
            .find(|a| a.path().is_ident("path"))
            .map(|attr| {
                let syn::Meta::NameValue(value) = &attr.meta else {
                    panic!("expected #[path = ...]")
                };
                let syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(path),
                    ..
                }) = &value.value
                else {
                    panic!("expected literal path")
                };
                dir.join(path.value())
            });
        if let Some((_, nested)) = &module.content {
            let child_dir = explicit.unwrap_or_else(|| default_dir.join(name));
            children(nested, &child_dir, &child_dir, depth + 1, out);
        } else {
            let path = explicit.unwrap_or_else(|| {
                let file = default_dir.join(format!("{name}.rs"));
                if file.is_file() {
                    file
                } else {
                    default_dir.join(name).join("mod.rs")
                }
            });
            out.push((path, depth + 1));
        }
    }
}

#[test]
fn path_attributes_and_inline_modules_determine_depth() {
    let file: syn::File = syn::parse_quote! {
        #[path = "commands/status/contract.rs"] mod project_status;
        mod nested { #[path = "one/two.rs"] mod helper; }
    };
    let mut files = vec![];
    children(
        &file.items,
        Path::new("src"),
        Path::new("src"),
        0,
        &mut files,
    );
    assert_eq!(
        files,
        [
            (PathBuf::from("src/commands/status/contract.rs"), 1),
            (PathBuf::from("src/nested/one/two.rs"), 2),
        ]
    );
}

type Allowed = fn(&str) -> bool;

// Commands can name wire types, but only the shared transport should issue requests.
#[derive(Default)]
struct DirectHttp(bool);

impl DirectHttp {
    fn wire_import(tree: &UseTree) -> bool {
        match tree {
            UseTree::Group(group) => group.items.iter().all(Self::wire_import),
            UseTree::Path(path) => {
                path.ident == "header"
                    && matches!(&*path.tree, UseTree::Name(name) if name.ident == "AUTHORIZATION")
            }
            UseTree::Name(name) => matches!(name.ident.to_string().as_str(), "Method" | "Url"),
            UseTree::Rename(name) => matches!(name.ident.to_string().as_str(), "Method" | "Url"),
            UseTree::Glob(_) => false,
        }
    }
}

impl<'ast> Visit<'ast> for DirectHttp {
    fn visit_use_tree(&mut self, tree: &'ast UseTree) {
        self.0 |= match tree {
            UseTree::Path(path) => {
                path.ident.unraw() == "reqwest" && !Self::wire_import(&path.tree)
            }
            UseTree::Name(name) => name.ident.unraw() == "reqwest",
            UseTree::Rename(name) => name.ident.unraw() == "reqwest",
            _ => false,
        };
        syn::visit::visit_use_tree(self, tree);
    }

    fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
        self.0 |= item.ident.unraw() == "reqwest";
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut parts = path.segments.iter().map(|part| part.ident.unraw());
        if parts.next().is_some_and(|name| name == "reqwest") {
            self.0 |= !parts.next().is_some_and(|name| {
                name == "Method"
                    || name == "Url"
                    || (name == "header" && parts.next().is_some_and(|n| n == "AUTHORIZATION"))
            });
        }
        syn::visit::visit_path(self, path);
    }
}

#[test]
fn http_guard_distinguishes_wire_types_from_client_access() {
    for (code, blocked) in [
        (
            "use reqwest::{Url, Method as Verb, header::AUTHORIZATION};",
            false,
        ),
        ("fn f() { let _ = reqwest::Method::GET; }", false),
        ("use reqwest::{Method, blocking::Client as Http};", true),
        ("use reqwest as client;", true),
        ("use r#reqwest::Client;", true),
        ("use reqwest::*;", true),
        ("fn f() { ::reqwest::blocking::get(url); }", true),
    ] {
        let mut check = DirectHttp::default();
        check.visit_file(&syn::parse_file(code).unwrap());
        assert_eq!(check.0, blocked, "{code}");
    }
}

fn collect_files(dir: &Path, allowed: Allowed, files: &mut BTreeMap<PathBuf, Allowed>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(&path, allowed, files);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && !path.to_string_lossy().ends_with("tests.rs")
        {
            files.insert(path, allowed);
        }
    }
}

#[test]
fn commands_use_shared_http_transport() {
    let mut files = BTreeMap::new();
    collect_files(Path::new("src/commands"), |_| true, &mut files);
    for path in files.keys() {
        let source = std::fs::read_to_string(path).unwrap();
        if source.contains("reqwest") {
            let mut check = DirectHttp::default();
            check.visit_file(&syn::parse_file(&source).unwrap());
            assert!(!check.0, "{} bypasses crate::http", path.display());
        }
    }
}

#[test]
fn protected_module_dependencies() {
    let src = Path::new("src").canonicalize().unwrap();
    let mut files = BTreeMap::new();
    collect_files(
        &src.join("grafana/api"),
        |module| matches!(module, "common" | "http" | "grafana_api"),
        &mut files,
    );
    for dir in ["commands/datasource", "commands/config"] {
        collect_files(&src.join(dir), |module| module != "dashboard", &mut files);
    }
    collect_files(
        &src.join("common"),
        |module| module != "profile_config",
        &mut files,
    );
    collect_files(
        &src.join("commands/sync"),
        |module| module != "project_status_command",
        &mut files,
    );
    for name in ["contract", "render", "discovery_model", "freshness"] {
        files.insert(src.join(format!("commands/status/{name}.rs")), |module| {
            !matches!(module, "sync" | "project_status_command" | "overview")
        });
    }
    for name in ["mod", "staged", "staged_artifacts", "staged_support"] {
        files.insert(src.join(format!("commands/status/{name}.rs")), |module| {
            module != "overview"
        });
    }
    let lib = syn::parse_file(include_str!("../src/lib.rs")).unwrap();
    files.insert(src.join("commands/status/staged_inputs.rs"), |_| false);
    let mut pending = vec![];
    children(&lib.items, &src, &src, 0, &mut pending);
    while let Some((path, depth)) = pending.pop() {
        let path = path.canonicalize().unwrap();
        let Some(allowed) = files.remove(&path) else {
            continue;
        };
        let file = syn::parse_file(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let dir = path.parent().unwrap();
        let default_dir = if path.ends_with("mod.rs") {
            dir.to_owned()
        } else {
            path.with_extension("")
        };
        children(&file.items, dir, &default_dir, depth, &mut pending);
        let mut roots = CrateRoots {
            depth,
            modules: vec![],
        };
        roots.visit_file(&file);
        let relative = path.strip_prefix(&src).unwrap();
        for module in roots.modules {
            assert!(
                module != "*" && allowed(&module),
                "{} depends on crate::{module}",
                relative.display()
            );
        }
    }
    assert!(
        files.is_empty(),
        "unresolved module ownership: {:?}",
        files.keys()
    );
}
