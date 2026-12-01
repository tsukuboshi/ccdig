//! Checks that ARCHITECTURE.md agrees with the code it describes.
//!
//! - Each module in the table under "## Code map" uses only the modules
//!   before it, or the ones its row names after "uses only". The layers are
//!   built from the table, so a new module needs only a row. Paths inside
//!   macro calls and attributes are not seen here; the ast-grep rules
//!   `no-crate-path-in-macro`, `no-super-super`, and `no-super-in-top-level`
//!   deny the `crate::` and `super::` paths there that could reach another
//!   module. A file archunit cannot read or resolve fails the check too.
//! - The table lists the modules src/lib.rs declares, the test-only ones
//!   aside.
//! - The .rs files the "I/O happens only at the ends." invariant names are
//!   the files outside the tests that expect `clippy::disallowed_methods`.
//! - The .rs files the "Properties hold for any input." invariant names are
//!   the tests/properties.rs files under src, and each runs its properties
//!   through `testing::for_all` or `for_all_cases`.
//!
//! Not read: a table cell with an escaped `\|`, and "uses only" anywhere but
//! in the sentence that lists what a module may use.

#![expect(
    clippy::disallowed_methods,
    reason = "reads ARCHITECTURE.md and the sources"
)]

extern crate alloc;

#[cfg(test)]
mod checks {
    use alloc::collections::BTreeSet;
    use core::error::Error;
    use core::fmt;
    use std::fs;
    use std::path::Path;

    use archunit::{
        CheckOptions, Checkable as _, ExtractionDiagnosticKind, Violation,
        extract_graph_with_options, locate_project_from, pattern, project_layers_in,
    };

    /// For code that breaks the module table: the code is what to fix.
    const CODE_PROBLEM: Wording = Wording {
        advice: "Fix the import, or change the module table in ARCHITECTURE.md if the design changed.",
        prefix: "",
    };

    /// For ARCHITECTURE.md out of step with the code.
    const DOC_DRIFT: Wording = Wording {
        advice: "Update ARCHITECTURE.md and the code together.",
        prefix: "ARCHITECTURE.md: ",
    };

    /// The drift reported when the module table is missing.
    const NO_TABLE: &str = "no module table under \"## Code map\"";

    /// ARCHITECTURE.md and the rows of its module table.
    struct Doc {
        /// The rows of the module table, never empty.
        rows: Vec<Row>,
        /// The whole file.
        text: String,
    }

    /// What a check found out of step, one drift per line, printed as is.
    struct Drifts(String);

    impl fmt::Display for Drifts {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&self.0)
        }
    }

    /// A failing test prints its error with `Debug`, so show the readable form.
    impl fmt::Debug for Drifts {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt::Display::fmt(self, f)
        }
    }

    impl Error for Drifts {}

    /// A row of the module table.
    #[derive(Debug, PartialEq, Eq)]
    struct Row {
        /// The module.
        name: String,
        /// The modules its row names after "uses only", if it says so.
        uses_only: Option<Vec<String>>,
    }

    /// How a failed check words what it found.
    struct Wording {
        /// The last line, on what to do.
        advice: &'static str,
        /// Put before each line.
        prefix: &'static str,
    }

    /// The error that lists `drifts`, worded as `wording` says.
    fn failure(drifts: &[String], wording: &Wording) -> Drifts {
        let mut message = String::new();
        for drift in drifts {
            message.push_str(wording.prefix);
            message.push_str(drift);
            message.push('\n');
        }
        message.push_str(wording.advice);
        Drifts(message)
    }

    /// Fails with every drift in `drifts`, if there is any.
    fn report(drifts: &[String], wording: &Wording) -> Result<(), Box<dyn Error>> {
        if drifts.is_empty() {
            return Ok(());
        }
        Err(Box::new(failure(drifts, wording)))
    }

    /// Reads `path`, relative to the root of the crate.
    fn read(path: &str) -> Result<String, Box<dyn Error>> {
        Ok(fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(path),
        )?)
    }

    /// Reads ARCHITECTURE.md, failing when it has no module table.
    fn architecture_doc() -> Result<Doc, Box<dyn Error>> {
        let text = read("ARCHITECTURE.md")?;
        let rows = rows(&text);
        if rows.is_empty() {
            return Err(Box::new(failure(&[NO_TABLE.to_owned()], &DOC_DRIFT)));
        }
        Ok(Doc { rows, text })
    }

    /// The `.rs` files under `src`, as `src/...` paths, sorted.
    fn rust_sources() -> Result<BTreeSet<String>, Box<dyn Error>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = BTreeSet::new();
        let mut directories = vec![root.join("src")];
        while let Some(directory) = directories.pop() {
            for entry in fs::read_dir(&directory)? {
                let path = entry?.path();
                if path.is_dir() {
                    directories.push(path);
                    continue;
                }
                if path.extension().is_some_and(|extension| extension == "rs") {
                    let relative = path.strip_prefix(root)?.to_string_lossy();
                    files.insert(relative.replace('\\', "/"));
                }
            }
        }
        Ok(files)
    }

    /// A drift for each item only `left` holds, worded by `only_left`, then
    /// for each only `right` holds, worded by `only_right`, in order.
    fn both_ways(
        left: &BTreeSet<String>,
        right: &BTreeSet<String>,
        only_left: impl Fn(&str) -> String,
        only_right: impl Fn(&str) -> String,
    ) -> Vec<String> {
        left.difference(right)
            .map(|item| only_left(item))
            .chain(right.difference(left).map(|item| only_right(item)))
            .collect()
    }

    /// One line on what `violation` breaks.
    fn describe(violation: &Violation) -> String {
        violation.as_layer_dependency().map_or_else(
            || format!("{}: {violation:?}", violation.kind()),
            |layer| {
                format!(
                    "{} -> {}: `{}` may not use `{}`",
                    layer.dependency.source_label,
                    layer.dependency.target_label,
                    layer.source_layer,
                    layer.target_layer,
                )
            },
        )
    }

    /// Whether a diagnostic of `kind` means archunit may have missed a
    /// dependency. Unknown references are paths to other crates and the
    /// like; rustc already fails on a missing module or a bad `#[path]`.
    const fn hides_dependencies(kind: ExtractionDiagnosticKind) -> bool {
        matches!(
            kind,
            ExtractionDiagnosticKind::ReadFile
                | ExtractionDiagnosticKind::ParseFile
                | ExtractionDiagnosticKind::ModuleCycle
                | ExtractionDiagnosticKind::AmbiguousModule
                | ExtractionDiagnosticKind::AmbiguousReference
        )
    }

    /// One line on a file archunit could not fully read: where, at `line`
    /// if known, and why, with `detail` if there is any.
    fn unreadable(
        source: &str,
        line: Option<usize>,
        kind: ExtractionDiagnosticKind,
        detail: Option<&str>,
    ) -> String {
        let place = line.map_or_else(|| source.to_owned(), |number| format!("{source}:{number}"));
        let why = detail.map_or_else(
            || kind.as_str().to_owned(),
            |text| format!("{}: {text}", kind.as_str()),
        );
        format!("{place}: archunit could not read the dependencies ({why})")
    }

    /// Fails unless `got` equals `want`, naming `what`.
    fn check_eq<G, W>(got: &G, want: &W, what: &str) -> Result<(), Box<dyn Error>>
    where
        G: PartialEq<W> + fmt::Debug,
        W: fmt::Debug,
    {
        if got == want {
            return Ok(());
        }
        Err(format!("{what}: got {got:?}, want {want:?}").into())
    }

    /// Whether `letter` may be part of a module name.
    const fn is_name_char(letter: char) -> bool {
        letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_'
    }

    /// Whether `text` is a module name: `[a-z0-9_]+`.
    fn is_name(text: &str) -> bool {
        !text.is_empty() && text.chars().all(is_name_char)
    }

    /// The module names in backticks in `text`, left to right.
    fn backticked_names(text: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('`') {
            let after = rest.get(open.saturating_add(1)..).unwrap_or_default();
            let length = after
                .find(|letter: char| !is_name_char(letter))
                .unwrap_or(after.len());
            if length > 0
                && after
                    .get(length..)
                    .is_some_and(|tail| tail.starts_with('`'))
            {
                names.push(after.get(..length).unwrap_or_default().to_owned());
                rest = after.get(length.saturating_add(1)..).unwrap_or_default();
            } else {
                rest = after;
            }
        }
        names
    }

    /// The row a line of the module table holds, if it is one: it starts
    /// with `` | `name` | ``.
    fn table_row(line: &str) -> Option<Row> {
        let mut cells = line.split('|');
        let (Some(""), Some(name_cell), role_cell) = (cells.next(), cells.next(), cells.next())
        else {
            return None;
        };
        let name = name_cell.strip_prefix(" `")?.strip_suffix("` ")?;
        if !is_name(name) {
            return None;
        }
        let role = role_cell.unwrap_or_default();
        let uses_only = role.find("uses only").map(|start| {
            let rest = role.get(start..).unwrap_or_default();
            let sentence = rest.split('.').next().unwrap_or_default();
            backticked_names(sentence)
        });
        Some(Row {
            name: name.to_owned(),
            uses_only,
        })
    }

    /// The rows of the module table under "## Code map", in order.
    fn rows(doc: &str) -> Vec<Row> {
        let mut inside = false;
        let mut rows = Vec::new();
        for line in doc.lines() {
            if line.starts_with("## ") {
                inside = line == "## Code map";
                continue;
            }
            if inside && let Some(row) = table_row(line) {
                rows.push(row);
            }
        }
        rows
    }

    /// Each module of the table with the modules it may use: those its row
    /// names after "uses only", or else every module before it.
    fn layers(rows: &[Row]) -> Vec<(String, Vec<String>)> {
        let mut earlier: Vec<String> = Vec::new();
        let mut layers = Vec::new();
        for table_row in rows {
            let allowed = table_row
                .uses_only
                .clone()
                .unwrap_or_else(|| earlier.clone());
            layers.push((table_row.name.clone(), allowed));
            earlier.push(table_row.name.clone());
        }
        layers
    }

    /// The modules `lib` declares, whatever their visibility, without the
    /// one on the line right after a `#[cfg(test)]` line.
    fn declared(lib: &str) -> Vec<String> {
        let mut under_test = false;
        let mut modules = Vec::new();
        for line in lib.lines() {
            if line.starts_with("#[cfg(test)]") {
                under_test = true;
                continue;
            }
            if !under_test && declares_module(line) {
                // The name after the last "mod ", so a path in the visibility,
                // as in `pub(in crate::x) mod scoped;`, is skipped.
                let after = line
                    .rfind("mod ")
                    .and_then(|start| line.get(start.saturating_add(4)..))
                    .unwrap_or_default();
                modules.push(after.split(';').next().unwrap_or_default().to_owned());
            }
            under_test = false;
        }
        modules
    }

    /// Whether `line` starts with `mod name;`, after `pub ` or
    /// `pub(path) ` if any.
    fn declares_module(line: &str) -> bool {
        let rest = line.strip_prefix("pub ").unwrap_or_else(|| {
            line.strip_prefix("pub(")
                .and_then(|inner| inner.split_once(") "))
                .filter(|&(path, _)| {
                    !path.is_empty()
                        && path.chars().all(|letter| {
                            letter.is_ascii_lowercase() || matches!(letter, ':' | ' ')
                        })
                })
                .map_or(line, |(_, after)| after)
        });
        rest.strip_prefix("mod ")
            .and_then(|after| after.split_once(';'))
            .is_some_and(|(name, _)| is_name(name))
    }

    /// The `.rs` files, under `src/`, sorted and each once, that the
    /// invariant whose bold title is `title` names. Its bullet runs from its
    /// `- **` line to the next one or the next `## ` heading.
    fn named_files(doc: &str, title: &str) -> Vec<String> {
        let bold = format!("**{title}**");
        let mut inside = false;
        let mut files = BTreeSet::new();
        for line in doc.lines() {
            if line.starts_with("## ") {
                inside = false;
            }
            if line.starts_with("- **") {
                inside = line.contains(&bold);
            }
            if inside {
                files.extend(rust_files(line).map(|file| format!("src/{file}")));
            }
        }
        files.into_iter().collect()
    }

    /// The text in backticks in `line` that ends with `.rs`, left to right.
    fn rust_files(line: &str) -> impl Iterator<Item = &str> {
        let mut spans = Vec::new();
        let mut rest = line;
        while let Some(open) = rest.find('`') {
            let after = rest.get(open.saturating_add(1)..).unwrap_or_default();
            let Some(close) = after.find('`') else {
                break;
            };
            let inner = after.get(..close).unwrap_or_default();
            if inner.strip_suffix(".rs").is_some() {
                spans.push(inner);
                rest = after.get(close.saturating_add(1)..).unwrap_or_default();
            } else {
                rest = after.get(close..).unwrap_or_default();
            }
        }
        spans.into_iter()
    }

    /// Whether a `#![expect(...)]` attribute in `source`, from a line that
    /// starts with `#![expect(` to one that holds `)]`, names
    /// `clippy::disallowed_methods`.
    fn expects_disallowed_methods(source: &str) -> bool {
        let mut open = false;
        for line in source.lines() {
            if line.starts_with("#![expect(") {
                open = true;
            }
            if open && line.contains("clippy::disallowed_methods") {
                return true;
            }
            if open && line.contains(")]") {
                open = false;
            }
        }
        false
    }

    /// Builds a row from string slices.
    fn row(name: &str, uses_only: Option<&[&str]>) -> Row {
        Row {
            name: name.to_owned(),
            uses_only: uses_only.map(|names| names.iter().map(|&n| n.to_owned()).collect()),
        }
    }

    #[test]
    fn a_dependency_archunit_may_have_missed_fails_the_check() -> Result<(), Box<dyn Error>> {
        for (kind, want) in [
            (ExtractionDiagnosticKind::ReadFile, true),
            (ExtractionDiagnosticKind::ParseFile, true),
            (ExtractionDiagnosticKind::ModuleCycle, true),
            (ExtractionDiagnosticKind::AmbiguousModule, true),
            (ExtractionDiagnosticKind::AmbiguousReference, true),
            (ExtractionDiagnosticKind::UnknownReference, false),
            (ExtractionDiagnosticKind::MissingModule, false),
            (ExtractionDiagnosticKind::InvalidPathAttribute, false),
        ] {
            check_eq(&hides_dependencies(kind), &want, kind.as_str())?;
        }
        Ok(())
    }

    #[test]
    fn a_diagnostic_names_where_and_why() -> Result<(), Box<dyn Error>> {
        for (line, detail, want) in [
            (
                Some(3),
                Some("expected `;`"),
                "src/a.rs:3: archunit could not read the dependencies (parse-file: expected `;`)",
            ),
            (
                None,
                None,
                "src/a.rs: archunit could not read the dependencies (parse-file)",
            ),
        ] {
            let got = unreadable(
                "src/a.rs",
                line,
                ExtractionDiagnosticKind::ParseFile,
                detail,
            );
            check_eq(&got.as_str(), &want, "message")?;
        }
        Ok(())
    }

    #[test]
    fn a_layer_violation_reads_as_a_code_problem() -> Result<(), Box<dyn Error>> {
        let drifts = ["a.rs -> b.rs: `a` may not use `b`".to_owned()];
        for (wording, want) in [
            (
                &CODE_PROBLEM,
                concat!(
                    "a.rs -> b.rs: `a` may not use `b`\n",
                    "Fix the import, or change the module table in ARCHITECTURE.md if the design changed.",
                ),
            ),
            (
                &DOC_DRIFT,
                concat!(
                    "ARCHITECTURE.md: a.rs -> b.rs: `a` may not use `b`\n",
                    "Update ARCHITECTURE.md and the code together.",
                ),
            ),
        ] {
            check_eq(
                &failure(&drifts, wording).to_string().as_str(),
                &want,
                "report",
            )?;
        }
        Ok(())
    }

    #[test]
    fn both_ways_reports_what_each_side_lacks() -> Result<(), Box<dyn Error>> {
        let left: BTreeSet<String> = ["a", "b", "c"].map(str::to_owned).into();
        let right: BTreeSet<String> = ["b", "d"].map(str::to_owned).into();
        let got = both_ways(
            &left,
            &right,
            |item| format!("only left {item}"),
            |item| format!("only right {item}"),
        );
        check_eq(
            &got,
            &["only left a", "only left c", "only right d"],
            "drifts",
        )
    }

    #[test]
    fn rows_are_read_from_the_code_map_table() -> Result<(), Box<dyn Error>> {
        let doc = concat!(
            "# A\n",
            "| `outside` | Not under the heading. |\n",
            "## Code map\n",
            "| Module | Role |\n",
            "| --- | --- |\n",
            "| `failure` | The error. |\n",
            "| `Bad` | Upper case. |\n",
            "|`tight`| No spaces. |\n",
            "| `render` | Output. It uses only `record`, `text`, and `failure`. Then `when`. |\n",
            "| `config` | It uses only nothing listed. |\n",
            "| `cli` | `html::markup::Page` is not a name; uses only `a::b`, `c`. |\n",
            "## Invariants\n",
            "| `after` | Under another heading. |\n",
        );
        let want = vec![
            row("failure", None),
            row("render", Some(&["record", "text", "failure"])),
            row("config", Some(&[])),
            row("cli", Some(&["c"])),
        ];
        check_eq(&rows(doc), &want, "rows")
    }

    #[test]
    fn a_module_may_use_those_before_it_unless_its_row_says_otherwise() -> Result<(), Box<dyn Error>>
    {
        let table = [
            row("failure", None),
            row("text", None),
            row("render", Some(&["failure"])),
            row("config", Some(&[])),
            row("cli", None),
        ];
        let want: Vec<(String, Vec<String>)> = [
            ("failure", &[][..]),
            ("text", &["failure"][..]),
            ("render", &["failure"][..]),
            ("config", &[][..]),
            ("cli", &["failure", "text", "render", "config"][..]),
        ]
        .iter()
        .map(|&(name, allowed)| {
            (
                name.to_owned(),
                allowed.iter().map(|&n| n.to_owned()).collect(),
            )
        })
        .collect();
        check_eq(&layers(&table), &want, "layers")
    }

    #[test]
    fn dependencies_point_one_way() -> Result<(), Box<dyn Error>> {
        let layers = layers(&architecture_doc()?.rows);
        let mut architecture = project_layers_in(env!("CARGO_MANIFEST_DIR"));
        for layer in &layers {
            let name = layer.0.as_str();
            for source in [format!("src/{name}.rs"), format!("src/{name}/**")] {
                architecture = architecture.layer(name).defined_by(
                    pattern(source)
                        .except_in_path("src/**/tests.rs")
                        .except_in_path("src/**/tests/**"),
                );
            }
        }
        for layer in &layers {
            let names: Vec<&str> = layer.1.iter().map(String::as_str).collect();
            architecture = architecture
                .where_layer(layer.0.as_str())
                .may_only_depend_on_layers(&names);
        }
        // check() extracts with the default options too, and archunit caches
        // the graph, so this reads the sources once.
        let project = locate_project_from(architecture.project_locator())?;
        let extraction = extract_graph_with_options(&project, &CheckOptions::default())?;
        let mut problems: Vec<String> = extraction
            .diagnostics()
            .iter()
            .filter(|diagnostic| hides_dependencies(diagnostic.kind()))
            .map(|diagnostic| {
                unreadable(
                    diagnostic.source(),
                    diagnostic.line(),
                    diagnostic.kind(),
                    diagnostic.detail().or_else(|| diagnostic.subject()),
                )
            })
            .collect();
        problems.extend(architecture.check()?.iter().map(describe));
        report(&problems, &CODE_PROBLEM)
    }

    #[test]
    fn lib_declares_the_modules_outside_the_tests() -> Result<(), Box<dyn Error>> {
        let lib = concat!(
            "mod failure;\n",
            "pub mod text;\n",
            "pub(crate) mod when;\n",
            "pub(in crate::x) mod scoped;\n",
            "#[cfg(test)]\n",
            "mod testing;\n",
            "#[cfg(test)]\n",
            "/// Docs.\n",
            "mod after_docs;\n",
            "  mod indented;\n",
            "mod inline {}\n",
            "pub(super) mod upper;\n",
            "mod Bad;\n",
            "mod cli; // trailing\n",
        );
        let want = [
            "failure",
            "text",
            "when",
            "scoped",
            "after_docs",
            "upper",
            "cli",
        ];
        check_eq(&declared(lib), &want, "modules")
    }

    #[test]
    fn an_invariant_names_the_files_in_its_bullet() -> Result<(), Box<dyn Error>> {
        let doc = concat!(
            "Before: `before.rs`.\n",
            "- **Other.** `other.rs`\n",
            "- **I/O happens only at the ends.** In `main.rs`,\n",
            "  `cli/environment.rs`, `not rust`, `main.rs` again, `a.rs` and\n",
            "  `config.toml`, and `b.rs`.\n",
            "- **Next.** `next.rs`\n",
            "- **I/O happens only at the ends.** `second.rs`\n",
            "## Heading\n",
            "`after.rs`\n",
        );
        let want = [
            "src/a.rs",
            "src/b.rs",
            "src/cli/environment.rs",
            "src/main.rs",
            "src/second.rs",
        ];
        check_eq(
            &named_files(doc, "I/O happens only at the ends."),
            &want,
            "files",
        )
    }

    #[test]
    fn a_file_expects_the_lint_in_its_inner_attribute() -> Result<(), Box<dyn Error>> {
        for (source, want) in [
            (
                "#![expect(clippy::disallowed_methods, reason = \"x\")]\n",
                true,
            ),
            (
                concat!(
                    "//! Docs.\n",
                    "#![expect(\n",
                    "    clippy::other,\n",
                    "    clippy::disallowed_methods,\n",
                    "    reason = \"x\"\n",
                    ")]\n",
                ),
                true,
            ),
            (
                "#![expect(\n    clippy::other,\n)]\nclippy::disallowed_methods\n",
                false,
            ),
            ("#[expect(clippy::disallowed_methods)]\n", false),
            ("  #![expect(clippy::disallowed_methods)]\n", false),
            ("// clippy::disallowed_methods\n", false),
        ] {
            if expects_disallowed_methods(source) != want {
                return Err(format!("{source:?}: want {want}").into());
            }
        }
        Ok(())
    }

    #[test]
    fn table_lists_the_declared_modules() -> Result<(), Box<dyn Error>> {
        let listed: BTreeSet<String> = architecture_doc()?
            .rows
            .into_iter()
            .map(|table_row| table_row.name)
            .collect();
        let declared: BTreeSet<String> = declared(&read("src/lib.rs")?).into_iter().collect();
        let drifts = both_ways(
            &declared,
            &listed,
            |name| format!("src/lib.rs declares `{name}`, which the module table does not list"),
            |name| format!("the module table lists `{name}`, which src/lib.rs does not declare"),
        );
        report(&drifts, &DOC_DRIFT)
    }

    #[test]
    fn io_invariant_names_the_files_that_expect_the_lint() -> Result<(), Box<dyn Error>> {
        let named: BTreeSet<String> =
            named_files(&architecture_doc()?.text, "I/O happens only at the ends.")
                .into_iter()
                .collect();
        let mut expecting = BTreeSet::new();
        for file in rust_sources()? {
            let outside_the_tests = !file.ends_with("/tests.rs")
                && !file.contains("/tests/")
                && file != "src/testing.rs";
            if outside_the_tests && expects_disallowed_methods(&read(&file)?) {
                expecting.insert(file);
            }
        }
        let drifts = both_ways(
            &named,
            &expecting,
            |file| {
                format!(
                    "the I/O invariant names {file}, which does not expect clippy::disallowed_methods"
                )
            },
            |file| {
                format!(
                    "{file} expects clippy::disallowed_methods, but the I/O invariant does not name it"
                )
            },
        );
        report(&drifts, &DOC_DRIFT)
    }

    #[test]
    fn property_invariant_names_the_property_files() -> Result<(), Box<dyn Error>> {
        let named: BTreeSet<String> =
            named_files(&architecture_doc()?.text, "Properties hold for any input.")
                .into_iter()
                .collect();
        let properties: BTreeSet<String> = rust_sources()?
            .into_iter()
            .filter(|file| file.ends_with("/tests/properties.rs"))
            .collect();
        let mut drifts = both_ways(
            &named,
            &properties,
            |file| format!("the property invariant names {file}, which does not exist"),
            |file| format!("{file} holds properties, but the property invariant does not name it"),
        );
        for file in &properties {
            let source = read(file)?;
            if !source.contains("for_all(") && !source.contains("for_all_cases(") {
                drifts.push(format!("{file} runs no property through testing::for_all"));
            }
        }
        report(&drifts, &DOC_DRIFT)
    }
}
