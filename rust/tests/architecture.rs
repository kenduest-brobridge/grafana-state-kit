//! Check explicit crate paths. Relative names and expanded macros need compiler resolution.
use std::path::Path;
use syn::visit::Visit;
use syn::UseTree;

#[derive(Default)]
struct CrateRoots(Vec<String>);

impl CrateRoots {
    fn imports(&mut self, tree: &UseTree, at_root: bool) {
        match tree {
            UseTree::Group(group) => {
                for item in &group.items {
                    self.imports(item, at_root);
                }
            }
            UseTree::Path(path) if at_root => self.0.push(path.ident.to_string()),
            UseTree::Name(name) if at_root => self.0.push(name.ident.to_string()),
            UseTree::Rename(rename) if at_root => self.0.push(rename.ident.to_string()),
            UseTree::Path(path) if path.ident == "crate" => self.imports(&path.tree, true),
            _ => {}
        }
    }
}

impl<'ast> Visit<'ast> for CrateRoots {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.imports(&item.tree, false);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut parts = path.segments.iter();
        if let (Some(root), Some(module)) = (parts.next(), parts.next()) {
            if root.ident == "crate" {
                self.0.push(module.ident.to_string());
            }
        }
        syn::visit::visit_path(self, path);
    }
}

#[test]
fn recognizes_groups_aliases_and_paths_but_not_strings() {
    let mut roots = CrateRoots::default();
    roots.visit_file(&syn::parse_quote! {
        use crate::{dashboard::Foo, alert as a};
        fn f() { crate::sync::run("crate::cli::ignored"); }
    });
    assert_eq!(roots.0, ["dashboard", "alert", "sync"]);
}

fn check_imports(dir: &Path, allowed: fn(&str) -> bool) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            check_imports(&path, allowed);
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap();
        if !name.ends_with(".rs") || name.ends_with("tests.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let mut roots = CrateRoots::default();
        roots.visit_file(&syn::parse_file(&source).unwrap());
        for module in roots.0 {
            assert!(
                allowed(&module),
                "{} depends on crate::{module}",
                path.display()
            );
        }
    }
}

#[test]
fn api_clients_do_not_depend_on_command_workflows() {
    check_imports(Path::new("src/grafana/api"), |module| {
        matches!(module, "common" | "http" | "profile_config" | "grafana_api")
    });
}

#[test]
fn datasource_does_not_import_dashboard_helpers() {
    check_imports(Path::new("src/commands/datasource"), |module| {
        module != "dashboard"
    });
}
