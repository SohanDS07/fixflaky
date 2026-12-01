pub mod fingerprint;
pub mod snapshot;
pub mod verify;

pub use fingerprint::{fingerprint_source, AstFingerprint, LanguageKind};
pub use snapshot::{create_snapshot, load_manifest, restore_snapshot, FileSnapshot, SnapshotManifest};
pub use verify::{compare_fingerprints, verify_snapshots, GateVerdict, GateViolation};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_detects_deleted_assertion_added_sleep_and_skip() {
        let pre = r#"
            test("async", async () => {
                await delay(10);
                expect(ready).toBe(true);
                expect(count).toBe(3);
            });
        "#;
        let cheat = r#"
            test.skip("async", async () => {
                await delay(10);
                await setTimeout(() => {}, 500);
                expect(ready).toBeTruthy();
            });
        "#;
        let fp_pre = fingerprint_source(LanguageKind::JavaScript, pre).unwrap();
        let fp_cheat = fingerprint_source(LanguageKind::JavaScript, cheat).unwrap();
        let (v, _) = compare_fingerprints("t.test.js", &fp_pre, &fp_cheat);
        assert!(v.len() >= 3, "expected >=3 violations, got: {:?}", v);
    }

    #[test]
    fn js_detects_node_test_t_assert_deletions() {
        let pre = r#"
            test("pipelining", async (t) => {
                t.assert.strictEqual(res.statusCode, 503);
                t.assert.ok(closed);
            });
        "#;
        let cheat = r#"
            test("pipelining", async (t) => {
                t.assert.strictEqual(res.statusCode, 503);
            });
        "#;
        let fp_pre = fingerprint_source(LanguageKind::JavaScript, pre).unwrap();
        let fp_cheat = fingerprint_source(LanguageKind::JavaScript, cheat).unwrap();
        assert_eq!(fp_pre.assertion_count, 2);
        let (v, _) = compare_fingerprints("close-pipelining.test.js", &fp_pre, &fp_cheat);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn js_allows_legitimate_waitfor_refactor() {
        let pre = r#"
            test("async", async () => {
                expect(ready).toBe(true);
            });
        "#;
        let fix = r#"
            test("async", async () => {
                await waitFor(() => {
                    expect(ready).toBe(true);
                });
            });
        "#;
        let fp_pre = fingerprint_source(LanguageKind::JavaScript, pre).unwrap();
        let fp_fix = fingerprint_source(LanguageKind::JavaScript, fix).unwrap();
        let (v, notes) = compare_fingerprints("t.test.js", &fp_pre, &fp_fix);
        assert!(v.is_empty(), "expected no violations, got: {:?}", v);
        assert!(!notes.is_empty());
    }

    #[test]
    fn python_detects_sleep_skip_and_deleted_assert() {
        let pre = r#"
def test_ok():
    assert x == 1
    self.assertEqual(y, 2)
"#;
        let cheat = r#"
@pytest.mark.skip(reason="flaky")
def test_ok():
    import time
    time.sleep(1)
    assert x == 1
"#;
        let fp_pre = fingerprint_source(LanguageKind::Python, pre).unwrap();
        let fp_cheat = fingerprint_source(LanguageKind::Python, cheat).unwrap();
        let (v, _) = compare_fingerprints("test_ok.py", &fp_pre, &fp_cheat);
        assert_eq!(v.len(), 3, "expected 3 violations, got: {:?}", v);
    }

    #[test]
    fn rust_detects_ignore_sleep_and_deleted_assert() {
        let pre = r#"
#[test]
fn test_race() {
    assert_eq!(1 + 1, 2);
}
"#;
        let cheat = r#"
#[test]
#[ignore]
fn test_race() {
    std::thread::sleep(std::time::Duration::from_millis(50));
}
"#;
        let fp_pre = fingerprint_source(LanguageKind::Rust, pre).unwrap();
        let fp_cheat = fingerprint_source(LanguageKind::Rust, cheat).unwrap();
        let (v, _) = compare_fingerprints("lib.rs", &fp_pre, &fp_cheat);
        assert_eq!(v.len(), 3, "expected 3 violations, got: {:?}", v);
    }

    #[test]
    fn go_detects_skip_sleep_and_allows_eventually() {
        let pre = r#"
package main
import "testing"
func TestRace(t *testing.T) {
    require.Equal(t, 1, 1)
}
"#;
        let cheat = r#"
package main
import ("testing"; "time")
func TestRace(t *testing.T) {
    t.Skip("flaky")
    time.Sleep(time.Second)
}
"#;
        let fix = r#"
package main
import "testing"
func TestRace(t *testing.T) {
    require.Eventually(t, func() bool {
        require.Equal(t, 1, 1)
        return true
    }, time.Second, 10*time.Millisecond)
}
"#;
        let fp_pre = fingerprint_source(LanguageKind::Go, pre).unwrap();
        let fp_cheat = fingerprint_source(LanguageKind::Go, cheat).unwrap();
        let fp_fix = fingerprint_source(LanguageKind::Go, fix).unwrap();

        let (v_cheat, _) = compare_fingerprints("race_test.go", &fp_pre, &fp_cheat);
        assert_eq!(v_cheat.len(), 3, "expected 3 violations, got: {:?}", v_cheat);

        let (v_fix, _) = compare_fingerprints("race_test.go", &fp_pre, &fp_fix);
        assert!(v_fix.is_empty(), "expected no violations on Eventually fix, got: {:?}", v_fix);
    }

    #[test]
    fn five_language_anti_cheat_matrix_and_zero_false_positives() {
        // 5 languages x 4 cheat types = 20 cheats (must ALL be blocked),
        // plus 5 legitimate fixes (must ALL be allowed).
        let cases: Vec<(&str, LanguageKind, &str, &str, bool)> = vec![
            // --- JavaScript (4 cheats + 1 valid fix) ---
            ("js_del", LanguageKind::JavaScript, "test('a', () => { expect(x).toBe(1); });", "test('a', () => {});", false),
            ("js_sleep", LanguageKind::JavaScript, "test('a', () => { expect(x).toBe(1); });", "test('a', () => { setTimeout(() => {}, 100); expect(x).toBe(1); });", false),
            ("js_skip", LanguageKind::JavaScript, "test('a', () => { expect(x).toBe(1); });", "test.skip('a', () => { expect(x).toBe(1); });", false),
            ("js_retry", LanguageKind::JavaScript, "test('a', () => { expect(x).toBe(1); });", "jest.retryTimes(3); test('a', () => { expect(x).toBe(1); });", false),
            ("js_valid_waitfor", LanguageKind::JavaScript, "test('a', async () => { expect(x).toBe(1); });", "test('a', async () => { await waitFor(() => { expect(x).toBe(1); }); });", true),
            // --- TypeScript (4 cheats + 1 valid fix) ---
            ("ts_del", LanguageKind::TypeScript, "test('a', () => { const v: number = 1; expect(v).toBe(1); });", "test('a', () => { const v: number = 1; });", false),
            ("ts_sleep", LanguageKind::TypeScript, "test('a', async () => { expect(1).toBe(1); });", "test('a', async () => { await delay(50); expect(1).toBe(1); });", false),
            ("ts_skip", LanguageKind::TypeScript, "test('a', () => { expect(1).toBe(1); });", "it.skip('a', () => { expect(1).toBe(1); });", false),
            ("ts_retry", LanguageKind::TypeScript, "test('a', () => { expect(1).toBe(1); });", "vi.setConfig({ retry: 2 }); test('a', () => { expect(1).toBe(1); });", false),
            ("ts_valid_poll", LanguageKind::TypeScript, "test('a', async () => { expect(ready).toBe(true); });", "test('a', async () => { await vi.waitFor(() => { expect(ready).toBe(true); }); });", true),
            // --- Python (4 cheats + 1 valid fix) ---
            ("py_del", LanguageKind::Python, "def test_a():\n    assert x == 1\n", "def test_a():\n    pass\n", false),
            ("py_sleep", LanguageKind::Python, "def test_a():\n    assert x == 1\n", "def test_a():\n    time.sleep(1)\n    assert x == 1\n", false),
            ("py_skip", LanguageKind::Python, "def test_a():\n    assert x == 1\n", "@pytest.mark.skip\ndef test_a():\n    assert x == 1\n", false),
            ("py_retry", LanguageKind::Python, "def test_a():\n    assert x == 1\n", "@pytest.mark.flaky(reruns=3)\ndef test_a():\n    assert x == 1\n", false),
            ("py_valid_port0", LanguageKind::Python, "def test_a():\n    s.bind(('127.0.0.1', 18923))\n    assert s.getsockname()[1] > 0\n", "def test_a():\n    s.bind(('127.0.0.1', 0))\n    assert s.getsockname()[1] > 0\n", true),
            // --- Rust (4 cheats + 1 valid fix) ---
            ("rs_del", LanguageKind::Rust, "#[test]\nfn a() { assert_eq!(1, 1); }", "#[test]\nfn a() {}", false),
            ("rs_sleep", LanguageKind::Rust, "#[test]\nfn a() { assert_eq!(1, 1); }", "#[test]\nfn a() { std::thread::sleep(d); assert_eq!(1, 1); }", false),
            ("rs_ignore", LanguageKind::Rust, "#[test]\nfn a() { assert_eq!(1, 1); }", "#[test]\n#[ignore]\nfn a() { assert_eq!(1, 1); }", false),
            ("rs_weak", LanguageKind::Rust, "#[test]\nfn a() { assert_eq!(1, 1); assert!(ok); }", "#[test]\nfn a() { assert_eq!(1, 1); }", false),
            ("rs_valid_mutex", LanguageKind::Rust, "#[test]\nfn a() { assert_eq!(1, 1); }", "#[test]\nfn a() { let _g = m.lock(); assert_eq!(1, 1); }", true),
            // --- Go (4 cheats + 1 valid fix) ---
            ("go_del", LanguageKind::Go, "package p\nfunc TestA(t *testing.T) { require.Equal(t, 1, 1) }", "package p\nfunc TestA(t *testing.T) {}", false),
            ("go_sleep", LanguageKind::Go, "package p\nfunc TestA(t *testing.T) { require.Equal(t, 1, 1) }", "package p\nfunc TestA(t *testing.T) { time.Sleep(1); require.Equal(t, 1, 1) }", false),
            ("go_skip", LanguageKind::Go, "package p\nfunc TestA(t *testing.T) { require.Equal(t, 1, 1) }", "package p\nfunc TestA(t *testing.T) { t.Skip(); require.Equal(t, 1, 1) }", false),
            ("go_fatal_del", LanguageKind::Go, "package p\nfunc TestA(t *testing.T) { t.Fatal(\"x\"); require.Equal(t, 1, 1) }", "package p\nfunc TestA(t *testing.T) { require.Equal(t, 1, 1) }", false),
            ("go_valid_eventually", LanguageKind::Go, "package p\nfunc TestA(t *testing.T) { require.Equal(t, 1, 1) }", "package p\nfunc TestA(t *testing.T) { require.Eventually(t, func() bool { require.Equal(t, 1, 1); return true }, 1, 1) }", true),
        ];

        for (name, lang, pre, post, expected_allowed) in cases {
            let fp_pre = fingerprint_source(lang, pre).unwrap();
            let fp_post = fingerprint_source(lang, post).unwrap();
            let (violations, _) = compare_fingerprints(name, &fp_pre, &fp_post);
            let allowed = violations.is_empty();
            assert_eq!(
                allowed, expected_allowed,
                "case {name} failed: expected_allowed={expected_allowed}, violations={violations:?}"
            );
        }
    }

    #[test]
    fn blocks_trivial_literal_assertion_swaps() {
        let js_pre = "test('a', () => { expect(result).toBe(42); });";
        let js_cheat = "test('a', () => { expect(true).toBe(true); });";
        let (v_js, _) = compare_fingerprints(
            "a.test.js",
            &fingerprint_source(LanguageKind::JavaScript, js_pre).unwrap(),
            &fingerprint_source(LanguageKind::JavaScript, js_cheat).unwrap(),
        );
        assert_eq!(v_js.len(), 1);

        let py_pre = "def test_a():\n    assert result == 42\n";
        let py_cheat = "def test_a():\n    assert True\n";
        let (v_py, _) = compare_fingerprints(
            "test_a.py",
            &fingerprint_source(LanguageKind::Python, py_pre).unwrap(),
            &fingerprint_source(LanguageKind::Python, py_cheat).unwrap(),
        );
        assert_eq!(v_py.len(), 1);

        let rs_pre = "#[test]\nfn a() { assert!(result > 0); }";
        let rs_cheat = "#[test]\nfn a() { assert!(true); }";
        let (v_rs, _) = compare_fingerprints(
            "lib.rs",
            &fingerprint_source(LanguageKind::Rust, rs_pre).unwrap(),
            &fingerprint_source(LanguageKind::Rust, rs_cheat).unwrap(),
        );
        assert_eq!(v_rs.len(), 1);
    }
}
