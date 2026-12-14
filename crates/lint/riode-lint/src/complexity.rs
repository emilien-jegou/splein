// Responsibility: Reports per-function cognitive and cyclomatic complexity.

use std::fs;
use std::path::Path;

use cccc_core::report::{compute_summary, compute_top, Metric};

use crate::{files, Config};

const TOP_FUNCTIONS: usize = 10;

pub(crate) fn report(root: &Path, config: &Config) -> u8 {
    let mut reports = Vec::new();
    for path in files::rust_files(root, config) {
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                eprintln!(
                    "riode-lint complexity: cannot read {}: {error}",
                    files::relative(root, &path)
                );
                return 2;
            }
        };
        let mut report = cccc_rs::analyze_source(&path, &source);
        report.path = files::relative(root, &path);
        reports.push(report);
    }

    let summary = compute_summary(&reports);
    let top = compute_top(&reports, Metric::Cognitive, TOP_FUNCTIONS);
    println!(
        "riode-lint complexity: {} files, {} functions · cognitive max {} / p95 {} · cyclomatic max {}",
        summary.file_count,
        summary.function_count,
        summary.cognitive.max,
        summary.cognitive.p95,
        summary.cyclomatic.max,
    );
    for function in top {
        println!(
            "  {}:{} {} · cognitive {} / cyclomatic {}",
            function.path, function.line, function.name, function.cognitive, function.cyclomatic,
        );
    }
    for report in reports {
        for error in report.parse_errors {
            eprintln!(
                "riode-lint complexity: parse warning in {}: {error}",
                report.path
            );
        }
    }
    0
}
