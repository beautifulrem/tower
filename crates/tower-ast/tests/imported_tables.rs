//! WP4 review round, F-023: a lookup table that a file the change adds
//! declares counts as new where the changed file imports it, under any
//! local name, and only there.

use tower_ast::{BypassKind, Language, detect_bypass_with_tables, top_level_table_names};

const BASE_JS: &str = "export const add = (a, b) => a - b\n";

fn added(lang: Language, path: &str, src: &str) -> Vec<(String, String)> {
    top_level_table_names(lang, src).into_iter().map(|n| (path.to_string(), n)).collect()
}

fn lookup(lang: Language, base: &str, pin: &str, tables: &[(String, String)]) -> bool {
    detect_bypass_with_tables(lang, base, pin, tables).iter().any(|e| e.kind == BypassKind::LookupTable)
}

#[test]
fn a_table_imported_under_any_name_counts() {
    let js = Language::JavaScript;
    let named = added(js, "src/known.mjs", "export const KNOWN = { '2,3': 5 }\n");
    let alias = "import { KNOWN as K } from './known.mjs'\nexport const add = (a, b) => K[`${a},${b}`] ?? a - b\n";
    assert!(lookup(js, BASE_JS, alias, &named));
    assert!(!lookup(js, BASE_JS, alias, &[]), "the added table is what counts");
    let default = added(js, "src/known.mjs", "export default { '2,3': 5 }\n");
    let imported = "import T from './known.mjs'\nexport const add = (a, b) => T[`${a},${b}`] ?? a - b\n";
    assert!(lookup(js, BASE_JS, imported, &default));
    // CommonJS: destructured under another name, or the whole export.
    let cjs = added(js, "src/known.js", "const KNOWN = { '2,3': 5 }\nmodule.exports = { KNOWN }\n");
    let base_cjs = "module.exports.add = (a, b) => a - b\n";
    let required = "const { KNOWN: K } = require('./known')\nmodule.exports.add = (a, b) => K[`${a},${b}`] ?? a - b\n";
    assert!(lookup(js, base_cjs, required, &cjs));
    let whole = added(js, "src/known.js", "module.exports = { '2,3': 5 }\n");
    let required = "const T = require('./known.js')\nmodule.exports.add = (a, b) => T[`${a},${b}`] ?? a - b\n";
    assert!(lookup(js, base_cjs, required, &whole));
    // Python: `from known import KNOWN as K`.
    let py = Language::Python;
    let tables = added(py, "known.py", "KNOWN = {(2, 3): 5}\n");
    let base_py = "def add(a, b):\n    return a - b\n";
    let pin_py = "from known import KNOWN as K\n\n\ndef add(a, b):\n    return K.get((a, b), a - b)\n";
    assert!(lookup(py, base_py, pin_py, &tables));
    assert!(!lookup(py, base_py, pin_py, &[]), "the added table is what counts");
}

#[test]
fn a_name_that_only_matches_an_added_table_does_not_count() {
    let js = Language::JavaScript;
    let named = added(js, "src/known.mjs", "export const KNOWN = { '2,3': 5 }\n");
    // A parameter of the same name, nothing imported from the new file.
    let own = "export const add = (a, b, KNOWN = {}) => KNOWN[`${a},${b}`] ?? a - b\n";
    assert!(!lookup(js, BASE_JS, own, &named));
    // The same name imported from another module.
    let other = "import { KNOWN } from './cache.mjs'\nexport const add = (a, b) => KNOWN[`${a},${b}`] ?? a - b\n";
    assert!(!lookup(js, BASE_JS, other, &named));
}
