//! Totals per language, the largest files, and the language colour slots.

use std::collections::HashMap;

use crate::count::LineCounts;
use crate::palette;
use crate::walk::FileStat;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LangSummary {
    pub name: &'static str,
    pub files: u64,
    pub counts: LineCounts,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Most code first, then most lines, then by name.
    pub languages: Vec<LangSummary>,
    pub files: u64,
    pub counts: LineCounts,
    pub bytes: u64,
}

/// One part of the "share of code" bar: a language, or everything past the seventh as "Other".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub name: String,
    pub code: u64,
    /// Colour slot, or `None` for "Other".
    pub slot: Option<usize>,
}

impl Summary {
    /// The colour slot of a language in this report (`None` = the neutral "Other" colour).
    pub fn slot_for(&self, name: &str) -> Option<usize> {
        let rank = self.languages.iter().position(|l| l.name == name)?;
        palette::slot(rank, self.languages.len())
    }

    /// Share-of-code parts in rank order. Languages without code are left out.
    pub fn segments(&self) -> Vec<Segment> {
        let mut out: Vec<Segment> = Vec::new();
        let mut other = 0;
        for (rank, l) in self.languages.iter().enumerate() {
            match palette::slot(rank, self.languages.len()) {
                Some(slot) if l.counts.code > 0 => {
                    out.push(Segment { name: l.name.to_string(), code: l.counts.code, slot: Some(slot) })
                }
                Some(_) => {}
                None => other += l.counts.code,
            }
        }
        if other > 0 {
            out.push(Segment { name: "Other".to_string(), code: other, slot: None });
        }
        out
    }
}

pub fn summarize(files: &[FileStat]) -> Summary {
    let mut by_lang: HashMap<&'static str, LangSummary> = HashMap::new();
    let mut summary = Summary::default();
    for f in files {
        let entry = by_lang.entry(f.language.name).or_insert_with(|| LangSummary {
            name: f.language.name,
            files: 0,
            counts: LineCounts::default(),
            bytes: 0,
        });
        entry.files += 1;
        entry.counts.add(f.counts);
        entry.bytes += f.bytes;
        summary.files += 1;
        summary.counts.add(f.counts);
        summary.bytes += f.bytes;
    }
    summary.languages = by_lang.into_values().collect();
    summary.languages.sort_by(|a, b| {
        b.counts
            .code
            .cmp(&a.counts.code)
            .then(b.counts.total().cmp(&a.counts.total()))
            .then(a.name.cmp(b.name))
    });
    summary
}

/// The `n` files with the most lines (ties: more bytes, then by path).
pub fn largest(files: &[FileStat], n: usize) -> Vec<FileStat> {
    let mut sorted: Vec<&FileStat> = files.iter().collect();
    sorted.sort_by(|a, b| {
        b.counts.total().cmp(&a.counts.total()).then(b.bytes.cmp(&a.bytes)).then(a.path.cmp(&b.path))
    });
    sorted.into_iter().take(n).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{LANGUAGES, by_name};

    fn file(path: &str, lang: &str, code: u64, comment: u64, blank: u64) -> FileStat {
        FileStat {
            path: path.into(),
            language: by_name(lang).unwrap(),
            counts: LineCounts { code, comment, blank },
            bytes: (code + comment + blank) * 10,
        }
    }

    #[test]
    fn totals_and_ordering() {
        let files = vec![
            file("a.py", "Python", 10, 2, 1),
            file("b.rs", "Rust", 50, 5, 5),
            file("c.rs", "Rust", 20, 0, 2),
            file("d.md", "Markdown", 10, 0, 4),
        ];
        let s = summarize(&files);
        assert_eq!(s.files, 4);
        assert_eq!(s.counts, LineCounts { code: 90, comment: 7, blank: 12 });
        assert_eq!(s.bytes, 1090);
        let names: Vec<_> = s.languages.iter().map(|l| l.name).collect();
        // Python and Markdown tie on code; Markdown has more lines.
        assert_eq!(names, ["Rust", "Markdown", "Python"]);
        assert_eq!(s.languages[0].files, 2);
        assert_eq!(s.languages[0].counts, LineCounts { code: 70, comment: 5, blank: 7 });
    }

    #[test]
    fn largest_files_by_lines() {
        let files = vec![
            file("small.rs", "Rust", 1, 0, 0),
            file("big.rs", "Rust", 100, 0, 0),
            file("mid.py", "Python", 50, 0, 0),
        ];
        let top: Vec<_> = largest(&files, 2).into_iter().map(|f| f.path).collect();
        assert_eq!(top, ["big.rs", "mid.py"]);
        assert_eq!(largest(&files, 10).len(), 3);
    }

    #[test]
    fn segments_fold_extra_languages_into_other() {
        let files: Vec<FileStat> = LANGUAGES
            .iter()
            .take(10)
            .enumerate()
            .map(|(i, l)| file(&format!("f{i}"), l.name, 100 - i as u64, 0, 0))
            .collect();
        let s = summarize(&files);
        let segs = s.segments();
        assert_eq!(segs.len(), 8);
        assert_eq!(segs[7].name, "Other");
        assert_eq!(segs[7].slot, None);
        assert_eq!(segs[7].code, 93 + 92 + 91);
        assert_eq!(segs.iter().map(|s| s.code).sum::<u64>(), s.counts.code);
        assert_eq!(s.slot_for(s.languages[0].name), Some(0));
        assert_eq!(s.slot_for(s.languages[9].name), None);
        assert_eq!(s.slot_for("Nope"), None);
    }

    #[test]
    fn eight_languages_need_no_other() {
        let files: Vec<FileStat> = LANGUAGES.iter().take(8).map(|l| file(l.name, l.name, 10, 0, 0)).collect();
        let segs = summarize(&files).segments();
        assert_eq!(segs.len(), 8);
        assert!(segs.iter().all(|s| s.slot.is_some()));
    }
}
