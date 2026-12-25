//! A Git is started in one place (#1440): the runtime's `git::start`. Any
//! other code that names a `git` to run is refused, tests apart. Not seen:
//! a name inside a macro's arguments, one held in a variable or built from
//! pieces, a `git` that a shell or another program starts, and what a
//! dependency starts.
use super::tree::{Source, test_only};
use std::path::{Path, PathBuf};
use syn::visit::{self, Visit};
use syn::{Expr, ExprCall, ExprMethodCall, ImplItemFn, Item, Lit};

/// The one file that may.
const HOME: &str = "crates/writfold-runtime/src/git/start.rs";

/// The files and lines of `sources` that name a `git` to run.
pub fn starts(sources: &[Source]) -> Vec<(PathBuf, usize)> {
    let mut found = Vec::new();
    for source in sources {
        if source.test || source.path.ends_with(Path::new(HOME)) {
            continue;
        }
        let mut seen = Seen(Vec::new());
        seen.visit_file(&source.file);
        found.extend(seen.0.into_iter().map(|line| (source.path.clone(), line)));
    }
    found
}

struct Seen(Vec<usize>);

/// The line of `argument` when it is the text `git`, or a path to it.
fn names_git(argument: Option<&Expr>) -> Option<usize> {
    let Some(Expr::Lit(lit)) = argument else {
        return None;
    };
    let Lit::Str(text) = &lit.lit else {
        return None;
    };
    let value = text.value();
    (value == "git" || value.ends_with("/git")).then(|| text.span().start().line)
}

impl<'ast> Visit<'ast> for Seen {
    fn visit_item(&mut self, item: &'ast Item) {
        let attributes = match item {
            Item::Fn(item) => &item.attrs,
            Item::Impl(item) => &item.attrs,
            Item::Mod(item) => &item.attrs,
            _ => return visit::visit_item(self, item),
        };
        if !test_only(attributes) {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if !test_only(&item.attrs) {
            visit::visit_impl_item_fn(self, item);
        }
    }

    /// `Command::new("git")`, however `Command` is written.
    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(path) = &*call.func {
            let mut last = path.path.segments.iter().rev().map(|one| &one.ident);
            let new = last.next().is_some_and(|name| name == "new");
            if new && last.next().is_some_and(|name| name == "Command") {
                self.0.extend(names_git(call.args.first()));
            }
        }
        visit::visit_expr_call(self, call);
    }

    /// `folder.join("git")`: how a `git` is looked for.
    fn visit_expr_method_call(&mut self, call: &'ast ExprMethodCall) {
        if call.method == "join" {
            self.0.extend(names_git(call.args.first()));
        }
        visit::visit_expr_method_call(self, call);
    }
}
