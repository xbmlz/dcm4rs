//! Generate the SR concept dictionaries from the DICOM FHIR value sets and PS3.16.
//!
//! The input is the directory of FHIR JSON value sets and the DocBook HTML of PS3.16
//! chapter D (*DICOM Controlled Terminology Definitions*) and chapter O (*SNOMED Concept ID to
//! SNOMED ID Mapping*). The output is `crates/dcm4rs/src/sr/generated.rs`.
//!
//! ```text
//! cargo run -p dcm4rs-cli --bin cidgen -- data/cid data/part16_O.html data/part16_D.html \
//!     crates/dcm4rs/src/sr/generated.rs
//! ```

mod keyword_fixes;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use keyword_fixes::KEYWORD_FIXES;

/// The FHIR code system of each scheme designator, as pydicom's generator defines them, plus
/// SNOMED RT, which the current value sets use as its own system.
const FHIR_SYSTEM_TO_SCHEME: &[(&str, &str)] = &[
    ("http://snomed.info/sct", "SCT"),
    ("http://snomed.info/srt", "SRT"),
    ("http://dicom.nema.org/resources/ontology/DCM", "DCM"),
    ("http://loinc.org", "LN"),
    ("http://www.radlex.org", "RADLEX"),
    (
        "http://sig.biostr.washington.edu/projects/fm/AboutFM.html",
        "FMA",
    ),
    ("http://www.nlm.nih.gov/mesh/meshhome.html", "MSH"),
    ("http://ncit.nci.nih.gov", "NCIt"),
    ("http://unitsofmeasure.org", "UCUM"),
    ("http://hl7.org/fhir/sid/ndc", "NDC"),
    ("urn:iso:std:iso:11073:10101", "MDC"),
    ("doi:10.1016/S0735-1097(99)00126-6", "BARI"),
    ("http://www.nlm.nih.gov/research/umls", "UMLS"),
    ("http://pubchem.ncbi.nlm.nih.gov", "PUBCHEM_CID"),
    (
        "http://braininfo.rprc.washington.edu/aboutBrainInfo.aspx#NeuroNames",
        "NEU",
    ),
    ("http://www.itis.gov", "ITIS_TSN"),
    ("http://arxiv.org/abs/1612.07003", "IBSI"),
    ("http://www.nlm.nih.gov/research/umls/rxnorm", "RXNORM"),
    ("http://hl7.org/fhir/sid/icd-10", "I10"),
];

/// One code of a keyword.
#[derive(Debug)]
struct Entry {
    meaning: String,
    cids: Vec<u16>,
}

type BoxError = Box<dyn std::error::Error>;
type TableO = Vec<(String, String, String)>;
type TableD = Vec<(String, String)>;
type ContextGroups = BTreeMap<u16, BTreeMap<String, Vec<String>>>;
type CidNames = BTreeMap<u16, String>;

type Concepts = BTreeMap<String, BTreeMap<String, BTreeMap<String, Entry>>>;

fn main() {
    if let Err(error) = run() {
        eprintln!("cidgen: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), BoxError> {
    let mut args = std::env::args().skip(1);
    let cid_dir = args.next().ok_or("missing the FHIR value set directory")?;
    let chapter_o = args
        .next()
        .ok_or("missing the PS3.16 chapter O HTML path")?;
    let chapter_d = args
        .next()
        .ok_or("missing the PS3.16 chapter D HTML path")?;
    let output = args
        .next()
        .unwrap_or_else(|| "crates/dcm4rs/src/sr/generated.rs".to_owned());

    let snomed = read_table_o(&chapter_o)?;
    let dicom = read_table_d(&chapter_d)?;
    let (concepts, cid_concepts, name_for_cid) = process(&cid_dir, &snomed, &dicom)?;
    let text = render(&concepts, &cid_concepts, &name_for_cid, &snomed);
    fs::write(Path::new(&output), text)?;
    eprintln!(
        "cidgen: wrote {output} ({} concepts, {} context groups, {} mappings)",
        concepts.values().map(|k| k.len()).sum::<usize>(),
        cid_concepts.len(),
        snomed.len(),
    );
    Ok(())
}

/// Rows of PS3.16 Table O-1: (SNOMED CT concept ID, SNOMED RT code, fully specified name).
fn read_table_o(path: &str) -> Result<TableO, BoxError> {
    let rows = table_rows(&fs::read_to_string(path)?);
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if row.len() < 3 {
            continue;
        }
        // pydicom reads the last paragraph of the first cell and the first of the others.
        let Some(sct) = row[0].last() else { continue };
        let Some(srt) = row[1].first() else { continue };
        let Some(name) = row[2].first() else { continue };
        out.push((sct.clone(), srt.clone(), name.clone()));
    }
    Ok(out)
}

/// Rows of PS3.16 Table D-1: (DICOM code value, code meaning).
fn read_table_d(path: &str) -> Result<TableD, BoxError> {
    let rows = table_rows(&fs::read_to_string(path)?);
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if row.len() < 2 {
            continue;
        }
        let Some(code) = row[0].first() else { continue };
        let Some(meaning) = row[1].first() else {
            continue;
        };
        out.push((code.clone(), meaning.clone()));
    }
    Ok(out)
}

/// Every paragraph of every cell of the single table body of a chapter page.
fn table_rows(html: &str) -> Vec<Vec<Vec<String>>> {
    let Some(tbody) = first_element(html, "tbody") else {
        return Vec::new();
    };
    elements(tbody, "tr")
        .into_iter()
        .map(|row| elements(row, "td").into_iter().map(paragraphs).collect())
        .collect()
}

/// The inner content of the first `<tag ...>` element.
///
/// The two chapter pages hold one table body each and no nested elements of the tags read here,
/// so the first opening tag and the first closing tag delimit the block.
fn first_element<'a>(html: &'a str, tag: &str) -> Option<&'a str> {
    let open = html.find(&format!("<{tag}"))?;
    let open_end = html[open..].find('>')? + open + 1;
    let close = html[open_end..].find(&format!("</{tag}>"))? + open_end;
    Some(&html[open_end..close])
}

/// The inner content of every `<tag ...>...</tag>` element.
fn elements<'a>(html: &'a str, tag: &str) -> Vec<&'a str> {
    let opening = format!("<{tag}");
    let closing = format!("</{tag}>");
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(offset) = html[at..].find(&opening) {
        let open = at + offset;
        let Some(open_end) = html[open..].find('>').map(|offset| open + offset + 1) else {
            break;
        };
        let Some(close) = html[open_end..]
            .find(&closing)
            .map(|offset| open_end + offset)
        else {
            break;
        };
        out.push(&html[open_end..close]);
        at = close + closing.len();
    }
    out
}

/// The paragraphs of a cell: the text of each `<p>` element.
fn paragraphs(cell: &str) -> Vec<String> {
    elements(cell, "p").into_iter().map(text_of).collect()
}

/// The text of a fragment: tags removed, character references resolved, trimmed.
fn text_of(fragment: &str) -> String {
    let mut text = String::new();
    let mut chars = fragment.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            // Skip to the end of the tag, honouring a quoted attribute value that may contain '>'.
            let mut quote = None;
            for next in chars.by_ref() {
                match (quote, next) {
                    (None, '"') | (None, '\'') => quote = Some(next),
                    (Some(q), c) if c == q => quote = None,
                    (None, '>') => break,
                    _ => {}
                }
            }
        } else if c == '&' {
            let mut reference = String::new();
            for next in chars.by_ref() {
                if next == ';' {
                    break;
                }
                reference.push(next);
            }
            text.push_str(&reference_text(&reference));
        } else {
            text.push(c);
        }
    }
    text.trim().to_owned()
}

fn reference_text(reference: &str) -> String {
    let decoded = match reference {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ if reference.starts_with("#x") || reference.starts_with("#X") => {
            u32::from_str_radix(&reference[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if reference.starts_with('#') => {
            reference[1..].parse::<u32>().ok().and_then(char::from_u32)
        }
        _ => None,
    };
    decoded.map_or_else(|| format!("&{reference};"), |c| c.to_string())
}

/// Build the concept, context group and name dictionaries.
fn process(
    cid_dir: &str,
    snomed: &[(String, String, String)],
    dicom: &[(String, String)],
) -> Result<(Concepts, ContextGroups, CidNames), BoxError> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(cid_dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            paths.push(path);
        }
    }
    let mut cids = Vec::new();
    for path in paths {
        let json = json::parse(&fs::read_to_string(&path)?)?;
        let id = json
            .get("id")
            .and_then(json::Json::as_str)
            .ok_or("value set without id")?;
        let number = cid_number(id).ok_or_else(|| format!("unexpected value set id {id:?}"))?;
        cids.push((number, json));
    }
    cids.sort_by_key(|(number, _)| *number);

    let mut concepts: Concepts = BTreeMap::new();
    let mut cid_concepts: BTreeMap<u16, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    let mut name_for_cid = BTreeMap::new();
    let mut keyword_codes: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();

    for (cid, json) in &cids {
        let name = json
            .get("name")
            .and_then(json::Json::as_str)
            .ok_or("value set without name")?;
        name_for_cid.insert(*cid, name.to_owned());

        let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let includes = json
            .get("compose")
            .and_then(|compose| compose.get("include"))
            .and_then(json::Json::as_array)
            .ok_or("value set without compose.include")?;
        for group in includes {
            let system = group
                .get("system")
                .and_then(json::Json::as_str)
                .ok_or("include without system")?;
            let scheme =
                scheme_for(system).ok_or_else(|| format!("no scheme designator for {system:?}"))?;
            let Some(items) = group.get("concept").and_then(json::Json::as_array) else {
                continue;
            };
            for item in items {
                let mut code = item
                    .get("code")
                    .and_then(json::Json::as_str)
                    .ok_or("concept without code")?
                    .trim()
                    .to_owned();
                let display = item
                    .get("display")
                    .and_then(json::Json::as_str)
                    .ok_or("concept without display")?
                    .trim()
                    .to_owned();
                fix_code(*cid, &mut code);
                let keyword = keyword_for(scheme, &code, &display)?;

                let codes = keyword_codes
                    .entry(scheme.to_owned())
                    .or_default()
                    .entry(keyword.clone())
                    .or_default();
                codes.push(code.clone());

                let codes = concepts
                    .entry(scheme.to_owned())
                    .or_default()
                    .entry(keyword.clone())
                    .or_default();
                codes
                    .entry(code)
                    .and_modify(|entry| {
                        if !entry.cids.contains(cid) {
                            entry.cids.push(*cid);
                        }
                    })
                    .or_insert_with(|| Entry {
                        meaning: display,
                        cids: vec![*cid],
                    });

                let keywords = grouped.entry(scheme.to_owned()).or_default();
                if !keywords.contains(&keyword) {
                    keywords.push(keyword);
                }
            }
        }
        cid_concepts.insert(*cid, grouped);
    }

    // SOP Class definitions from Table O-1 and Table D-1 add codes that no CID lists.
    for (sct, _srt, name) in snomed {
        let keyword = keyword_for("SCT", sct, name)?;
        add_mapping(&mut concepts, "SCT", sct, name, &keyword)?;
    }
    for (code, meaning) in dicom {
        // One row of a recent edition carried ellipses after a retired code.
        if code == "..." || meaning == "..." {
            continue;
        }
        let keyword = keyword_for("DCM", code, meaning)?;
        add_mapping(&mut concepts, "DCM", code, meaning, &keyword)?;
    }

    Ok((concepts, cid_concepts, name_for_cid))
}

fn scheme_for(system: &str) -> Option<&'static str> {
    FHIR_SYSTEM_TO_SCHEME
        .iter()
        .find(|(uri, _)| uri == &system)
        .map(|&(_, scheme)| scheme)
}

/// The keyword of a concept: the manual override, otherwise derived from its display text.
fn keyword_for(scheme: &str, code: &str, display: &str) -> Result<String, BoxError> {
    let keyword = KEYWORD_FIXES
        .iter()
        .find(|&(s, c, _)| *s == scheme && *c == code)
        .map(|&(_, _, keyword)| keyword.to_owned())
        .map_or_else(|| keyword_from_meaning(display), Ok)?;
    if keyword.is_empty()
        || !keyword
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
    {
        return Err(format!("invalid keyword {keyword:?} from {display:?}").into());
    }
    Ok(keyword)
}

fn add_mapping(
    concepts: &mut Concepts,
    scheme: &str,
    code: &str,
    meaning: &str,
    keyword: &str,
) -> Result<(), BoxError> {
    concepts
        .entry(scheme.to_owned())
        .or_default()
        .entry(keyword.to_owned())
        .or_default()
        .entry(code.to_owned())
        .or_insert_with(|| Entry {
            meaning: meaning.to_owned(),
            cids: Vec::new(),
        });
    Ok(())
}

/// The corrections the generator applies to a few known-wrong codes.
#[allow(clippy::manual_range_patterns)]
fn fix_code(cid: u16, code: &mut String) {
    if cid == 4412 && code == "7539900" {
        *code = "75399008".to_owned();
    }
    if matches!(cid, 6335 | 6336 | 6337) {
        match code.as_str() {
            "Focal abnormality" => *code = "130591".to_owned(),
            "Non-focal abnormality" => *code = "130592".to_owned(),
            _ => {}
        }
    }
}

fn cid_number(id: &str) -> Option<u16> {
    let rest = id.strip_prefix("dicom-cid-")?;
    rest.split('-').next()?.parse().ok()
}

/// Derive a Rust-style identifier from a code meaning, as pydicom's `keyword_from_meaning`.
fn keyword_from_meaning(name: &str) -> Result<String, BoxError> {
    let mut text = name.replace("(s)", "s");
    text = text
        .replace('\u{2019}', "'")
        .replace("'s ", " ")
        .replace("s' ", "s ");
    text = text
        .replace('%', " Percent ")
        .replace('>', " Greater Than ")
        .replace('=', " Equals ")
        .replace('<', " Lesser Than ")
        .replace('_', " ");
    text = digits_dot_digits(&text);
    text = range_with_to(&text);
    text = number_unit(&text, "day", " Day");
    text = number_unit(&text, "y", " Years");
    text = strip_category(&text);
    let mut keyword = camel_case(text.trim());
    if keyword.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        keyword.insert(0, '_');
    }
    if keyword == "None" {
        keyword.push('_');
    }
    if keyword.is_empty() {
        return Err(format!("no keyword derived from {name:?}").into());
    }
    Ok(keyword)
}

/// `([0-9]+)\.([0-9]+)` replaced by `\1 Point \2`.
fn digits_dot_digits(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let whole: String = chars[i..j].iter().collect();
            if j + 1 < chars.len() && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
                let mut k = j + 1;
                while k < chars.len() && chars[k].is_ascii_digit() {
                    k += 1;
                }
                let part: String = chars[j + 1..k].iter().collect();
                write!(out, "{whole} Point {part}").expect("write");
                i = k;
                continue;
            }
            out.push_str(&whole);
            i = j;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `\s([0-9.]+)-([0-9.]+)\s` replaced by ` \1 To \2 `.
fn range_with_to(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let is_degree = |c: char| c.is_ascii_digit() || c == '.';
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let at_space = chars[i].is_ascii_whitespace();
        if at_space {
            let mut left = i + 1;
            while left < chars.len() && is_degree(chars[left]) {
                left += 1;
            }
            if left > i + 1 && left < chars.len() && chars[left] == '-' {
                let mut right = left + 1;
                while right < chars.len() && is_degree(chars[right]) {
                    right += 1;
                }
                if right > left + 1 && right < chars.len() && chars[right].is_ascii_whitespace() {
                    let first: String = chars[i + 1..left].iter().collect();
                    let second: String = chars[left + 1..right].iter().collect();
                    write!(out, " {first} To {second} ").expect("write");
                    i = right + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `([0-9]+)<unit>` replaced by `\1 <replacement>`.
fn number_unit(text: &str, unit: &str, replacement: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let unit: Vec<char> = unit.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let number: String = chars[i..j].iter().collect();
            if chars[j..].starts_with(&unit) {
                write!(out, "{number}{replacement}").expect("write");
                i = j + unit.len();
                continue;
            }
            out.push_str(&number);
            i = j;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `^(.+) \([a-z ]+\)$` replaced by `\1`.
fn strip_category(text: &str) -> String {
    if !text.ends_with(')') {
        return text.to_owned();
    }
    let Some(open) = text.rfind('(') else {
        return text.to_owned();
    };
    let inner = &text[open + 1..text.len() - 1];
    let ok = !inner.is_empty()
        && inner.chars().all(|c| c.is_ascii_lowercase() || c == ' ')
        && text[..open].ends_with(' ')
        && !text[..open].trim().is_empty();
    if ok {
        text[..open].trim_end().to_owned()
    } else {
        text.to_owned()
    }
}

/// Join the words of `text` in camel case, as pydicom's `camel_case`.
fn camel_case(text: &str) -> String {
    const LEAVE_ALONE: &[&str] = &["mm", "cm", "km", "um", "ms", "ml", "mg", "kg"];
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() && word.chars().all(char::is_alphanumeric) {
            if word == &word.to_uppercase() || LEAVE_ALONE.contains(&word.as_str()) {
                out.push_str(word);
            } else {
                let mut chars = word.chars();
                if let Some(first) = chars.next() {
                    out.push(first.to_uppercase().next().unwrap_or(first));
                    out.extend(chars.flat_map(|c| c.to_lowercase()));
                }
            }
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn render(
    concepts: &Concepts,
    cid_concepts: &BTreeMap<u16, BTreeMap<String, Vec<String>>>,
    name_for_cid: &BTreeMap<u16, String>,
    snomed: &[(String, String, String)],
) -> String {
    let mut out = String::new();
    out.push_str("//! Generated by `cidgen` from the DICOM FHIR value sets and PS3.16 chapters D and O.\n//!\n");
    out.push_str("//! Do not edit by hand; regenerate with\n");
    out.push_str("//! `cargo run -p dcm4rs-cli --bin cidgen -- data/cid data/part16_O.html data/part16_D.html`.\n\n");
    out.push_str("/// One concept of a coding scheme.\n");
    out.push_str("pub struct Concept {\n");
    out.push_str("    /// Scheme designator, e.g. `SCT`.\n");
    out.push_str("    pub scheme: &'static str,\n");
    out.push_str("    /// Keyword, e.g. `Median`.\n");
    out.push_str("    pub keyword: &'static str,\n");
    out.push_str("    /// Code value.\n");
    out.push_str("    pub code: &'static str,\n");
    out.push_str("    /// Code meaning.\n");
    out.push_str("    pub meaning: &'static str,\n");
    out.push_str("    /// The context groups whose definitions list this concept.\n");
    out.push_str("    pub context_groups: &'static [u16],\n");
    out.push_str("}\n\n");
    out.push_str("/// One DICOM Context Group.\n");
    out.push_str("pub struct ContextGroup {\n");
    out.push_str("    /// Context group identifier, e.g. `10` for CID 10.\n");
    out.push_str("    pub id: u16,\n");
    out.push_str("    /// Context group name, e.g. `InterventionalDrug`.\n");
    out.push_str("    pub name: &'static str,\n");
    out.push_str("    /// The scheme designators and the keywords each lists.\n");
    out.push_str("    pub concepts: &'static [(&'static str, &'static [&'static str])],\n");
    out.push_str("}\n\n");

    out.push_str("/// Every concept, sorted by scheme designator and keyword.\n");
    out.push_str("pub static CONCEPTS: &[Concept] = &[\n");
    for (scheme, keywords) in concepts {
        for (keyword, codes) in keywords {
            for (code, entry) in codes {
                writeln!(
                    out,
                    "    Concept {{ scheme: {scheme:?}, keyword: {keyword:?}, code: {code:?}, meaning: {:?}, context_groups: &[{}] }},",
                    entry.meaning,
                    entry
                        .cids
                        .iter()
                        .map(u16::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
                .expect("write");
            }
        }
    }
    out.push_str("];\n\n");

    out.push_str("/// Every context group, sorted by identifier.\n");
    out.push_str("pub static CONTEXT_GROUPS: &[ContextGroup] = &[\n");
    for (cid, groups) in cid_concepts {
        let name = &name_for_cid[cid];
        write!(
            out,
            "    ContextGroup {{ id: {cid}, name: {name:?}, concepts: &["
        )
        .expect("write");
        for (scheme, keywords) in groups {
            write!(out, "({scheme:?}, &[").expect("write");
            for keyword in keywords {
                write!(out, "{keyword:?}, ").expect("write");
            }
            out.push_str("]), ");
        }
        out.push_str("] },\n");
    }
    out.push_str("];\n\n");

    out.push_str(
        "/// SNOMED CT concept ID to SNOMED RT code (PS3.16 Table O-1), sorted by concept ID.\n",
    );
    out.push_str("pub static SNOMED_SCT_TO_SRT: &[(&str, &str)] = &[\n");
    let mut forward: Vec<(&str, &str)> = snomed
        .iter()
        .map(|(sct, srt, _)| (sct.as_str(), srt.as_str()))
        .collect();
    forward.sort();
    for (sct, srt) in forward {
        writeln!(out, "    ({sct:?}, {srt:?}),").expect("write");
    }
    out.push_str("];\n\n");

    out.push_str(
        "/// SNOMED RT code to SNOMED CT concept ID (PS3.16 Table O-1), sorted by code.\n",
    );
    out.push_str("pub static SNOMED_SRT_TO_SCT: &[(&str, &str)] = &[\n");
    let mut reverse: Vec<(&str, &str)> = snomed
        .iter()
        .map(|(sct, srt, _)| (srt.as_str(), sct.as_str()))
        .collect();
    reverse.sort();
    for (srt, sct) in reverse {
        writeln!(out, "    ({srt:?}, {sct:?}),").expect("write");
    }
    out.push_str("];\n");
    out
}

/// A small JSON reader: the value sets only need objects, arrays, strings, numbers and literals.
mod json {
    #[derive(Clone, Debug)]
    #[allow(dead_code)] // Numbers and booleans are parsed for completeness but never read.
    pub enum Json {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        pub fn get(&self, key: &str) -> Option<&Json> {
            match self {
                Self::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value),
                _ => None,
            }
        }

        pub fn as_str(&self) -> Option<&str> {
            match self {
                Self::String(value) => Some(value),
                _ => None,
            }
        }

        pub fn as_array(&self) -> Option<&[Json]> {
            match self {
                Self::Array(values) => Some(values),
                _ => None,
            }
        }
    }

    pub fn parse(text: &str) -> Result<Json, String> {
        let mut parser = Parser {
            src: text.as_bytes(),
            at: 0,
        };
        parser.skip_whitespace();
        let value = parser.value()?;
        parser.skip_whitespace();
        if parser.at != parser.src.len() {
            return Err(format!("trailing data at byte {}", parser.at));
        }
        Ok(value)
    }

    struct Parser<'a> {
        src: &'a [u8],
        at: usize,
    }

    impl<'a> Parser<'a> {
        fn value(&mut self) -> Result<Json, String> {
            match self.peek() {
                Some(b'{') => self.object(),
                Some(b'[') => self.array(),
                Some(b'"') => self.string().map(Json::String),
                Some(b't') => self.literal("true", Json::Bool(true)),
                Some(b'f') => self.literal("false", Json::Bool(false)),
                Some(b'n') => self.literal("null", Json::Null),
                Some(b'-') | Some(b'0'..=b'9') => self.number(),
                Some(other) => Err(format!("unexpected byte {other:#04x} at byte {}", self.at)),
                None => Err("unexpected end of input".to_owned()),
            }
        }

        fn peek(&self) -> Option<u8> {
            self.src.get(self.at).copied()
        }

        fn skip_whitespace(&mut self) {
            while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
                self.at += 1;
            }
        }

        fn literal(&mut self, text: &str, value: Json) -> Result<Json, String> {
            if self.src[self.at..].starts_with(text.as_bytes()) {
                self.at += text.len();
                Ok(value)
            } else {
                Err(format!("expected {text:?} at byte {}", self.at))
            }
        }

        fn object(&mut self) -> Result<Json, String> {
            self.at += 1;
            let mut members = Vec::new();
            self.skip_whitespace();
            if self.peek() == Some(b'}') {
                self.at += 1;
                return Ok(Json::Object(members));
            }
            loop {
                self.skip_whitespace();
                let key = self.string()?;
                self.skip_whitespace();
                self.expect(b':')?;
                self.skip_whitespace();
                let value = self.value()?;
                members.push((key, value));
                self.skip_whitespace();
                match self.peek() {
                    Some(b',') => self.at += 1,
                    Some(b'}') => {
                        self.at += 1;
                        return Ok(Json::Object(members));
                    }
                    _ => return Err(format!("expected ',' or '}}' at byte {}", self.at)),
                }
            }
        }

        fn array(&mut self) -> Result<Json, String> {
            self.at += 1;
            let mut values = Vec::new();
            self.skip_whitespace();
            if self.peek() == Some(b']') {
                self.at += 1;
                return Ok(Json::Array(values));
            }
            loop {
                self.skip_whitespace();
                values.push(self.value()?);
                self.skip_whitespace();
                match self.peek() {
                    Some(b',') => self.at += 1,
                    Some(b']') => {
                        self.at += 1;
                        return Ok(Json::Array(values));
                    }
                    _ => return Err(format!("expected ',' or ']' at byte {}", self.at)),
                }
            }
        }

        fn expect(&mut self, byte: u8) -> Result<(), String> {
            match self.peek() {
                Some(actual) if actual == byte => {
                    self.at += 1;
                    Ok(())
                }
                _ => Err(format!("expected {byte:?} at byte {}", self.at)),
            }
        }

        fn string(&mut self) -> Result<String, String> {
            self.expect(b'"')?;
            let mut text = String::new();
            loop {
                let byte = self.peek().ok_or("unterminated string")?;
                self.at += 1;
                match byte {
                    b'"' => return Ok(text),
                    b'\\' => {
                        let escape = self.peek().ok_or("unterminated escape")?;
                        self.at += 1;
                        match escape {
                            b'"' => text.push('"'),
                            b'\\' => text.push('\\'),
                            b'/' => text.push('/'),
                            b'b' => text.push('\u{8}'),
                            b'f' => text.push('\u{c}'),
                            b'n' => text.push('\n'),
                            b'r' => text.push('\r'),
                            b't' => text.push('\t'),
                            b'u' => {
                                let high = self.hex4()?;
                                let code = if (0xD800..=0xDBFF).contains(&high) {
                                    if !self.src[self.at..].starts_with(b"\\u") {
                                        return Err("unpaired surrogate".to_owned());
                                    }
                                    self.at += 2;
                                    let low = self.hex4()?;
                                    if !(0xDC00..=0xDFFF).contains(&low) {
                                        return Err("invalid low surrogate".to_owned());
                                    }
                                    0x10000
                                        + ((u32::from(high) - 0xD800) << 10)
                                        + (u32::from(low) - 0xDC00)
                                } else {
                                    u32::from(high)
                                };
                                text.push(char::from_u32(code).ok_or("invalid code point")?);
                            }
                            other => return Err(format!("invalid escape {other:?}")),
                        }
                    }
                    0x80.. => {
                        // The source is valid UTF-8; continue from this byte to find the character.
                        let rest = std::str::from_utf8(&self.src[self.at - 1..])
                            .map_err(|_| "invalid UTF-8".to_owned())?;
                        let c = rest.chars().next().ok_or("invalid UTF-8")?;
                        self.at += c.len_utf8() - 1;
                        text.push(c);
                    }
                    other => text.push(char::from(other)),
                }
            }
        }

        fn hex4(&mut self) -> Result<u16, String> {
            let digits = self
                .src
                .get(self.at..self.at + 4)
                .ok_or("short unicode escape")?;
            let text =
                std::str::from_utf8(digits).map_err(|_| "invalid unicode escape".to_owned())?;
            let value =
                u16::from_str_radix(text, 16).map_err(|_| "invalid unicode escape".to_owned())?;
            self.at += 4;
            Ok(value)
        }

        fn number(&mut self) -> Result<Json, String> {
            let start = self.at;
            while matches!(
                self.peek(),
                Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
            ) {
                self.at += 1;
            }
            let text = std::str::from_utf8(&self.src[start..self.at])
                .map_err(|_| "invalid number".to_owned())?;
            text.parse::<f64>()
                .map(Json::Number)
                .map_err(|_| format!("invalid number {text:?}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys derived by pydicom 3.0.2's generator from the display text they were given.
    const REFERENCE_KEYS: &[(&str, &str)] = &[
        ("America's Pet Registry Inc.", "AmericaPetRegistryInc"),
        (
            "Area = Flow / 44.5 * sqrt(Gradient[mmHg])",
            "AreaEqualsFlow44Point5SqrtGradientMmhg",
        ),
        (
            "BSA = 0.0004688*WT^(0.8168-0.0154*log(WT))",
            "BSAEquals0Point0004688WT0Point8168To0Point0154LogWT",
        ),
        (
            "if (prem age< 3days) P50 = 19.9",
            "IfPremAgeLesserThan3DaysP50Equals19Point9",
        ),
        (
            "if (age > 60y) P50 = 29.3",
            "IfAgeGreaterThan60YearsP50Equals29Point3",
        ),
        ("0 - Documented absence of CAD", "_0DocumentedAbsenceOfCAD"),
        ("None", "None_"),
        (
            "Artifact(s) other than grid or detector artifact",
            "ArtifactsOtherThanGridOrDetectorArtifact",
        ),
        (
            "Accumulated Average Glandular Dose (mammo)",
            "AccumulatedAverageGlandularDose",
        ),
        (
            "CC Posterior nipple line does not measure within 1 cm of MLO",
            "CCPosteriorNippleLineDoesNotMeasureWithin1cmOfMLO",
        ),
        (
            "Coronary lesion > = 50% stenosis",
            "CoronaryLesionGreaterThanEquals50PercentStenosis",
        ),
        (
            "Flash doesn't include mammography unit identification",
            "FlashDoesnTIncludeMammographyUnitIdentification",
        ),
        ("Fleischner's line(s)", "FleischnerLines"),
        ("Anterior To Inferior", "AnteriorToInferior"),
    ];

    #[test]
    fn keywords_match_pydicom() {
        for (display, expected) in REFERENCE_KEYS {
            let derived = keyword_from_meaning(display).expect("keyword");
            assert_eq!(&derived, expected, "for {display:?}");
        }
    }

    #[test]
    fn units_and_numbers_are_left_alone_is_respected() {
        assert_eq!(camel_case("10 Points"), "10Points");
        assert_eq!(camel_case("5 cm"), "5cm");
        assert_eq!(camel_case("5 CM"), "5CM");
        assert_eq!(camel_case("5 kg"), "5kg");
    }

    #[test]
    fn schemes_are_mapped_from_the_fhir_system() {
        assert_eq!(scheme_for("http://snomed.info/sct"), Some("SCT"));
        assert_eq!(scheme_for("http://snomed.info/srt"), Some("SRT"));
        assert_eq!(
            scheme_for("http://dicom.nema.org/resources/ontology/DCM"),
            Some("DCM")
        );
        assert_eq!(scheme_for("http://example.com/other"), None);
    }

    #[test]
    fn the_known_wrong_codes_are_fixed() {
        let mut code = "7539900".to_owned();
        fix_code(4412, &mut code);
        assert_eq!(code, "75399008");

        let mut code = "Focal abnormality".to_owned();
        fix_code(6337, &mut code);
        assert_eq!(code, "130591");

        let mut code = "Non-focal abnormality".to_owned();
        fix_code(6335, &mut code);
        assert_eq!(code, "130592");

        let mut code = "Focal abnormality".to_owned();
        fix_code(10, &mut code);
        assert_eq!(code, "Focal abnormality");
    }

    #[test]
    fn value_set_ids_carry_the_group() {
        assert_eq!(cid_number("dicom-cid-10-InterventionalDrug"), Some(10));
        assert_eq!(
            cid_number("dicom-cid-10009-MeasuredCalculated"),
            Some(10009)
        );
        assert_eq!(cid_number("not-a-cid"), None);
    }

    #[test]
    fn json_objects_arrays_and_strings_are_read() {
        let value = json::parse(
            r#"{"id": "dicom-cid-7-Foo", "n": 1.5, "ok": true, "no": null,
                "list": [1, "two", {"deep": "\\u00e9\\n"}]}"#,
        )
        .expect("json");
        assert_eq!(
            value.get("id").and_then(json::Json::as_str),
            Some("dicom-cid-7-Foo")
        );
        assert_eq!(
            value
                .get("list")
                .and_then(json::Json::as_array)
                .map(<[_]>::len),
            Some(3)
        );
        assert!(value.get("missing").is_none());

        let escaped = json::parse("\"a\\\"b\\\\c\\/d\\te\\u00e9\\uD83D\\uDE00\"").expect("escaped");
        assert_eq!(escaped.as_str(), Some("a\"b\\c/d\te\u{e9}\u{1F600}"));

        let unicode = json::parse("\"héllo ☃\"").expect("unicode");
        assert_eq!(unicode.as_str(), Some("héllo ☃"));
    }

    #[test]
    fn malformed_json_is_rejected() {
        for text in [
            "",
            "{} trailing",
            "{",
            "{\"a\" 1}",
            "[1,]x",
            "\"unterminated",
            "\"bad \\q escape\"",
            "\"\\u12\"",
            "\"\\uD800\"",
            "tru",
            "@",
        ] {
            assert!(json::parse(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn element_text_is_stripped_and_decoded() {
        assert_eq!(text_of("<p>A <b>B</b></p>"), "A B");
        assert_eq!(text_of("  &amp;&lt;&gt;&quot;&apos;  "), "&<>\"'");
        // `&nbsp;` decodes to U+00A0, which the final trim drops as whitespace.
        assert_eq!(text_of("&#38;&#x26;&nbsp;"), "&&");
        assert_eq!(text_of("&unknown;"), "&unknown;");
        assert_eq!(text_of("<p class=\"x > y\">z</p>"), "z");
    }

    #[test]
    fn table_cells_and_paragraphs_are_extracted() {
        let html = r#"<html><body><table><tbody>
            <tr><td><p>first</p><p>last</p></td><td><p>second</p></td><td><p>third</p></td></tr>
            <tr><td><p>r2c1</p></td><td><p>r2c2</p></td></tr>
        </tbody></table></body></html>"#;
        let rows = table_rows(html);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0], vec!["first", "last"]);
        assert_eq!(rows[0][2], vec!["third"]);
        assert_eq!(rows[1][1], vec!["r2c2"]);
        assert_eq!(paragraphs("<p>a</p><p>b</p>"), vec!["a", "b"]);
        assert_eq!(
            first_element("<x><tbody>inner</tbody></x>", "tbody"),
            Some("inner")
        );
        assert_eq!(elements("<p>a</p><p>b</p>", "p"), vec!["a", "b"]);
        assert!(table_rows("<html></html>").is_empty());
    }

    #[test]
    fn the_dictionary_tables_are_read_in_pydicom_order() {
        let dir = scratch_dir("tables");
        let chapter_o = dir.join("o.html");
        let chapter_d = dir.join("d.html");
        fs::write(
            &chapter_o,
            "<body><table><tbody><tr><td><p>ignored</p><p>111002</p></td>\
             <td><p>T-B7000</p></td><td><p>Parathyroid structure</p></td></tr>\
             </tbody></table></body>",
        )
        .expect("write o");
        fs::write(
            &chapter_d,
            "<body><table><tbody><tr><td><p>ANN</p></td><td><p>Annotation</p></td>\
             <td><p>ignored</p></td><td><p>also ignored</p></td></tr></tbody></table></body>",
        )
        .expect("write d");

        let snomed = read_table_o(chapter_o.to_str().expect("path")).expect("table o");
        // The first cell's *last* paragraph is the name, the others take their first.
        assert_eq!(
            snomed,
            vec![(
                "111002".to_owned(),
                "T-B7000".to_owned(),
                "Parathyroid structure".to_owned()
            )]
        );
        let dicom = read_table_d(chapter_d.to_str().expect("path")).expect("table d");
        assert_eq!(dicom, vec![("ANN".to_owned(), "Annotation".to_owned())]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_data_set_is_processed_into_concepts_and_groups() {
        let dir = scratch_dir("cids");
        fs::write(
            dir.join("ValueSet-dicom-cid-10-Drug.json"),
            r#"{"id": "dicom-cid-10-Drug", "name": "Drug", "compose": {"include": [
                {"system": "http://dicom.nema.org/resources/ontology/DCM",
                 "concept": [{"code": "130290", "display": "Median"}]},
                {"system": "http://snomed.info/sct",
                 "concept": [{"code": "387362001", "display": "Epinephrine"}]}
            ]}}"#,
        )
        .expect("write cid");
        fs::write(dir.join("ignored.txt"), "not json").expect("write ignored");

        let snomed = vec![(
            "111002".to_owned(),
            "T-B7000".to_owned(),
            "Parathyroid structure".to_owned(),
        )];
        let dicom = vec![
            ("130290".to_owned(), "Median".to_owned()),
            ("...".to_owned(), "...".to_owned()),
        ];
        let (concepts, groups, names) =
            process(dir.to_str().expect("path"), &snomed, &dicom).expect("process");

        assert_eq!(names.get(&10).map(String::as_str), Some("Drug"));
        assert_eq!(concepts["DCM"]["Median"]["130290"].meaning, "Median");
        assert_eq!(concepts["DCM"]["Median"]["130290"].cids, vec![10]);
        // Table O-1 adds the SCT concept even though no CID lists it.
        assert_eq!(
            concepts["SCT"]["ParathyroidStructure"]["111002"].cids,
            Vec::<u16>::new()
        );
        assert_eq!(groups[&10]["DCM"], vec!["Median".to_owned()]);
        assert_eq!(groups[&10]["SCT"], vec!["Epinephrine".to_owned()]);

        let text = render(&concepts, &groups, &names, &snomed);
        assert!(text.contains("pub static CONCEPTS: &[Concept] = &["));
        assert!(text.contains(r#"Concept { scheme: "DCM", keyword: "Median", code: "130290""#));
        assert!(text.contains(r#"ContextGroup { id: 10, name: "Drug""#));
        assert!(text.contains(r#"("111002", "T-B7000")"#));
        assert!(text.contains(r#"("T-B7000", "111002")"#));
        // A row of ellipses is not a code.
        assert!(!text.contains(r#"code: """#));

        let output = dir.join("generated.rs");
        run_with(&dir, &snomed, &dicom, &output);
        assert!(fs::read_to_string(&output)
            .expect("generated")
            .contains("pub static CONCEPTS"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_value_set_is_reported() {
        let dir = scratch_dir("bad");
        fs::write(
            dir.join("a.json"),
            r#"{"name": "NoId", "compose": {"include": []}}"#,
        )
        .expect("write");
        let error = process(dir.to_str().expect("path"), &[], &[]).expect_err("no id");
        assert!(error.to_string().contains("value set without id"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn derived_keywords_that_are_empty_are_rejected() {
        assert!(keyword_from_meaning("   ").is_err());
        // Underscores split words, and a word with one is not all-alphanumeric, so it is dropped.
        assert_eq!(camel_case("a-b_c"), "A");
        assert_eq!(camel_case(""), "");
    }

    fn scratch_dir(name: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dcm4rs-cidgen-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    /// Exercise `run`'s body without process arguments.
    fn run_with(
        cid_dir: &Path,
        snomed: &[(String, String, String)],
        dicom: &[(String, String)],
        output: &Path,
    ) {
        let (concepts, groups, names) =
            process(cid_dir.to_str().expect("path"), snomed, dicom).expect("process");
        let text = render(&concepts, &groups, &names, snomed);
        fs::write(output, text).expect("write output");
    }
}
