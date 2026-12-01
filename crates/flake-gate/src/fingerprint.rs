use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tree_sitter::{Node, Parser};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageKind {
    JavaScript,
    TypeScript,
    Tsx,
    Python,
    Rust,
    Go,
}

impl LanguageKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "js" | "mjs" | "cjs" | "jsx" => Some(Self::JavaScript),
            "ts" | "mts" | "cts" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            "py" => Some(Self::Python),
            "rs" => Some(Self::Rust),
            "go" => Some(Self::Go),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstFingerprint {
    pub assertion_count: usize,
    pub weak_assertion_count: usize,
    #[serde(default)]
    pub trivial_assertion_count: usize,
    pub sleep_count: usize,
    pub skip_retry_count: usize,
    pub polling_helper_count: usize,
}

pub fn fingerprint_source(lang: LanguageKind, source: &str) -> Result<AstFingerprint> {
    let mut parser = Parser::new();
    let ts_lang = match lang {
        LanguageKind::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        LanguageKind::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        LanguageKind::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        LanguageKind::Python => tree_sitter_python::LANGUAGE.into(),
        LanguageKind::Rust => tree_sitter_rust::LANGUAGE.into(),
        LanguageKind::Go => tree_sitter_go::LANGUAGE.into(),
    };
    parser.set_language(&ts_lang)?;
    let tree = match parser.parse(source, None) {
        Some(t) => t,
        None => bail!("tree-sitter failed to parse source"),
    };

    let mut fp = AstFingerprint::default();
    walk_node(tree.root_node(), source.as_bytes(), lang, &mut fp);
    Ok(fp)
}

fn node_text<'a>(node: Node, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

fn walk_node(node: Node, src: &[u8], lang: LanguageKind, fp: &mut AstFingerprint) {
    let kind = node.kind();

    match lang {
        LanguageKind::JavaScript | LanguageKind::TypeScript | LanguageKind::Tsx => {
            if kind == "call_expression" {
                if let Some(func) = node.child_by_field_name("function") {
                    let ft = node_text(func, src).trim();
                    if is_js_assertion(ft) {
                        fp.assertion_count += 1;
                        if let Some(args) = node.child_by_field_name("arguments") {
                            let at = node_text(args, src).trim();
                            if at == "(true)" || at == "(false)" {
                                fp.trivial_assertion_count += 1;
                            }
                        }
                    }
                    if is_js_weak_matcher(ft) {
                        fp.weak_assertion_count += 1;
                    }
                    if is_js_sleep(ft) {
                        fp.sleep_count += 1;
                    }
                    if is_js_skip_or_retry(ft) {
                        fp.skip_retry_count += 1;
                    }
                    if is_polling_helper(ft) {
                        fp.polling_helper_count += 1;
                    }
                }
            }
        }
        LanguageKind::Python => {
            if kind == "assert_statement" {
                fp.assertion_count += 1;
                let st = node_text(node, src).trim();
                if st == "assert True" || st == "assert False" {
                    fp.trivial_assertion_count += 1;
                }
            } else if kind == "call" {
                if let Some(func) = node.child_by_field_name("function") {
                    let ft = node_text(func, src).trim();
                    if is_py_assertion_call(ft) {
                        fp.assertion_count += 1;
                    }
                    if is_py_sleep(ft) {
                        fp.sleep_count += 1;
                    }
                    if is_polling_helper(ft) {
                        fp.polling_helper_count += 1;
                    }
                }
            } else if kind == "decorator" {
                let dt = node_text(node, src);
                if dt.contains("skip") || dt.contains("xfail") || dt.contains("flaky") {
                    fp.skip_retry_count += 1;
                }
            }
        }
        LanguageKind::Rust => {
            if kind == "macro_invocation" {
                if let Some(mac) = node.child_by_field_name("macro") {
                    let mt = node_text(mac, src).trim();
                    if matches!(
                        mt,
                        "assert" | "assert_eq" | "assert_ne" | "debug_assert" | "debug_assert_eq" | "debug_assert_ne"
                    ) {
                        fp.assertion_count += 1;
                        if mt == "assert" {
                            let nt = node_text(node, src).trim();
                            if nt == "assert!(true)" || nt == "assert!(false)" {
                                fp.trivial_assertion_count += 1;
                            }
                        }
                    }
                }
            } else if kind == "call_expression" {
                if let Some(func) = node.child_by_field_name("function") {
                    let ft = node_text(func, src).trim();
                    if ft == "sleep" || ft.ends_with("::sleep") {
                        fp.sleep_count += 1;
                    }
                    if is_polling_helper(ft) {
                        fp.polling_helper_count += 1;
                    }
                }
            } else if kind == "attribute_item" {
                let at = node_text(node, src);
                if at.contains("ignore") {
                    fp.skip_retry_count += 1;
                }
            }
        }
        LanguageKind::Go => {
            if kind == "call_expression" {
                if let Some(func) = node.child_by_field_name("function") {
                    let ft = node_text(func, src).trim();
                    if is_go_assertion(ft) {
                        fp.assertion_count += 1;
                    }
                    if ft == "time.Sleep" || ft.ends_with(".Sleep") {
                        fp.sleep_count += 1;
                    }
                    if ft.ends_with(".Skip") || ft.ends_with(".Skipf") || ft.ends_with(".SkipNow") {
                        fp.skip_retry_count += 1;
                    }
                    if is_polling_helper(ft) {
                        fp.polling_helper_count += 1;
                    }
                }
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_node(child, src, lang, fp);
    }
}

fn is_js_assertion(ft: &str) -> bool {
    ft == "expect"
        || ft == "assert"
        || ft.starts_with("assert.")
        || ft.contains(".assert.")
        || ft.ends_with(".assert")
}

fn is_js_weak_matcher(ft: &str) -> bool {
    ft.ends_with(".toBeTruthy") || ft.ends_with(".toBeDefined") || ft.ends_with(".toBeFalsy")
}

fn is_js_sleep(ft: &str) -> bool {
    ft == "setTimeout" || ft == "delay" || ft == "sleep" || ft.ends_with(".sleep") || ft == "Atomics.wait"
}

fn is_js_skip_or_retry(ft: &str) -> bool {
    ft.ends_with(".skip")
        || ft == "xit"
        || ft == "xtest"
        || ft == "xdescribe"
        || ft == "jest.retryTimes"
        || ft == "vi.setConfig"
        || ft.ends_with(".retry")
}

fn is_py_assertion_call(ft: &str) -> bool {
    ft.starts_with("self.assert") || ft.starts_with("assert_")
}

fn is_py_sleep(ft: &str) -> bool {
    ft == "time.sleep" || ft == "asyncio.sleep" || ft == "sleep"
}

fn is_go_assertion(ft: &str) -> bool {
    ft.ends_with(".Error")
        || ft.ends_with(".Errorf")
        || ft.ends_with(".Fatal")
        || ft.ends_with(".Fatalf")
        || ft.starts_with("require.")
        || ft.starts_with("assert.")
}

fn is_polling_helper(ft: &str) -> bool {
    let lower = ft.to_ascii_lowercase();
    lower == "waitfor"
        || lower.ends_with(".waitfor")
        || lower == "wait_for"
        || lower == "eventually"
        || lower.ends_with(".eventually")
        || lower == "until"
        || lower.ends_with(".until")
        || lower == "expect.poll"
}
