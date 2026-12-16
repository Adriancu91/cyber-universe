//! Import maps (HTML 8.1.6.2): which address stands behind the name of a module.

use crate::url::{self, Url};
use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// (name, address); no address = the name is blocked. The longest names come first.
type Names = Vec<(String, Option<String>)>;

#[derive(Default)]
pub struct ImportMap {
    names: Names,
    /// (beginning of the addresses of the modules it is for, names)
    scopes: Vec<(String, Names)>,
    /// (name, module that asked) already resolved: later rules do not change them.
    used: BTreeSet<(String, String)>,
}

impl ImportMap {
    /// One rule, already normalized; `scope` "" = for all modules. A rule that is already there stays.
    pub fn add(&mut self, scope: &str, name: &str, address: Option<&str>) {
        let begins = |long: &str, short: &str| long == short || (short.ends_with('/') && long.starts_with(short));
        if self.used.iter().any(|(n, from)| begins(n, name) && (scope.is_empty() || begins(from, scope))) {
            return;
        }
        let names = if scope.is_empty() {
            &mut self.names
        } else {
            let at = match self.scopes.iter().position(|s| s.0 == scope) {
                Some(i) => i,
                None => {
                    let i = self.scopes.iter().position(|s| s.0.as_str() < scope).unwrap_or(self.scopes.len());
                    self.scopes.insert(i, (scope.to_string(), Vec::new()));
                    i
                }
            };
            &mut self.scopes[at].1
        };
        if names.iter().all(|n| n.0 != name) {
            let i = names.iter().position(|n| n.0.as_str() < name).unwrap_or(names.len());
            names.insert(i, (name.to_string(), address.map(String::from)));
        }
    }

    /// "Resolve a module specifier"; `None` = it cannot be used.
    pub fn resolve(&mut self, specifier: &str, referrer: &str) -> Option<String> {
        let own = like_url(specifier, referrer);
        let name = own.as_deref().unwrap_or(specifier);
        if self.used.len() < 100_000 {
            self.used.insert((name.to_string(), referrer.to_string()));
        }
        for (scope, names) in &self.scopes {
            if scope == referrer || (scope.ends_with('/') && referrer.starts_with(scope.as_str())) {
                if let Some(found) = look(names, name, own.is_some()) {
                    return found;
                }
            }
        }
        look(&self.names, name, own.is_some()).unwrap_or(own)
    }
}

/// "Resolve a URL-like module specifier": absolute, or beginning with `/`, `./` or `../`.
pub fn like_url(specifier: &str, base: &str) -> Option<String> {
    if ["/", "./", "../"].iter().any(|p| specifier.starts_with(p)) {
        return url::resolve(specifier, base);
    }
    Url::parse(specifier, None).map(|u| u.href())
}

/// `None` = there is no rule for it; `Some(None)` = it is blocked.
fn look(names: &Names, name: &str, is_url: bool) -> Option<Option<String>> {
    for (key, address) in names {
        if key == name {
            return Some(address.clone());
        }
        if !key.ends_with('/') || !name.starts_with(key.as_str()) {
            continue;
        }
        let special = || ["http:", "https:", "file:", "ws:", "wss:", "ftp:"].iter().any(|s| name.starts_with(s));
        if is_url && !special() {
            continue;
        }
        let Some(address) = address else { return Some(None) };
        return Some(url::resolve(&name[key.len()..], address).filter(|u| u.starts_with(address.as_str())));
    }
    None
}
