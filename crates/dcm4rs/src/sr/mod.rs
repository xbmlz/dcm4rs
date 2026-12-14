//! SR coding concepts: the `Code` type and the DICOM concept dictionaries (PS3.16).
//!
//! This is the equivalent of pydicom's `pydicom.sr` package. Where pydicom writes
//! `codes.DCM.Median`, this crate writes [`code`]`("DCM", "Median")`; where pydicom writes
//! `codes.CID10.Median`, it writes [`context_group_code`]`(10, "Median")`. A keyword may name
//! more than one code, in which case the lookup says so and a context group lookup can pick the
//! code the group lists, as pydicom's `Collection` and `CID` do.
//!
//! The dictionaries are generated from the DICOM FHIR value sets and PS3.16 chapters D and O by
//! the `cidgen` binary; see `data/README.md`.

mod generated;

pub use generated::{
    Concept, ContextGroup, CONCEPTS, CONTEXT_GROUPS, SNOMED_SCT_TO_SRT, SNOMED_SRT_TO_SCT,
};

use std::fmt;

/// A coded concept: a code value, its scheme designator, its meaning and an optional scheme
/// version.
///
/// This is pydicom's `Code`. Two codes are equal when they name the same concept; SNOMED RT
/// codes compare equal to their SNOMED CT counterparts, as pydicom's `Code.__eq__` does.
#[derive(Clone, Debug, Default)]
pub struct Code {
    /// The code value, e.g. `130290`.
    pub value: String,
    /// The scheme designator, e.g. `DCM`.
    pub scheme_designator: String,
    /// The code meaning, e.g. `Median`.
    pub meaning: String,
    /// The scheme version, when one is known.
    pub scheme_version: Option<String>,
}

impl Code {
    /// A code with no scheme version.
    pub fn new(
        value: impl Into<String>,
        scheme_designator: impl Into<String>,
        meaning: impl Into<String>,
    ) -> Self {
        Self {
            value: value.into(),
            scheme_designator: scheme_designator.into(),
            meaning: meaning.into(),
            scheme_version: None,
        }
    }

    /// A code with an explicit scheme version.
    pub fn with_version(
        value: impl Into<String>,
        scheme_designator: impl Into<String>,
        meaning: impl Into<String>,
        version: impl Into<String>,
    ) -> Self {
        Self {
            scheme_version: Some(version.into()),
            ..Self::new(value, scheme_designator, meaning)
        }
    }

    fn key(&self) -> (&str, &str, Option<&str>) {
        let (value, scheme) = if self.scheme_designator == "SRT" {
            match snomed_srt_to_sct(&self.value) {
                Some(sct) => (sct, "SCT"),
                None => (self.value.as_str(), self.scheme_designator.as_str()),
            }
        } else {
            (self.value.as_str(), self.scheme_designator.as_str())
        };
        (scheme, value, self.scheme_version.as_deref())
    }
}

impl PartialEq for Code {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Code {}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Code(value={:?}, scheme_designator={:?}, meaning={:?}, scheme_version={:?})",
            self.value, self.scheme_designator, self.meaning, self.scheme_version
        )
    }
}

/// Why a concept or context group lookup did not return a single code.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CodeError {
    /// No concept scheme has this designator.
    UnknownScheme {
        /// The scheme designator asked for.
        scheme: String,
    },
    /// The scheme has no keyword with this name.
    UnknownKeyword {
        /// The scheme designator asked for.
        scheme: String,
        /// The keyword asked for.
        keyword: String,
    },
    /// The keyword names more than one code in the scheme.
    AmbiguousKeyword {
        /// The scheme designator asked for.
        scheme: String,
        /// The keyword asked for.
        keyword: String,
        /// The code values the keyword names.
        codes: Vec<String>,
    },
    /// No context group has this identifier.
    UnknownContextGroup {
        /// The context group identifier asked for.
        id: u16,
    },
    /// The context group lists no keyword with this name.
    UnknownContextGroupKeyword {
        /// The context group identifier asked for.
        id: u16,
        /// The keyword asked for.
        keyword: String,
    },
    /// The context group lists the keyword for more than one code.
    AmbiguousContextGroupKeyword {
        /// The context group identifier asked for.
        id: u16,
        /// The keyword asked for.
        keyword: String,
        /// The code values the group lists for the keyword.
        codes: Vec<String>,
    },
    /// The context group lists the keyword under more than one scheme designator.
    AmbiguousContextGroupScheme {
        /// The context group identifier asked for.
        id: u16,
        /// The keyword asked for.
        keyword: String,
        /// The scheme designators the group lists the keyword under.
        schemes: Vec<String>,
    },
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownScheme { scheme } => write!(f, "unknown scheme designator {scheme:?}"),
            Self::UnknownKeyword { scheme, keyword } => {
                write!(f, "no keyword {keyword:?} in scheme {scheme:?}")
            }
            Self::AmbiguousKeyword {
                scheme,
                keyword,
                codes,
            } => write!(
                f,
                "keyword {keyword:?} names several codes in scheme {scheme:?}: {}",
                codes.join(", ")
            ),
            Self::UnknownContextGroup { id } => write!(f, "unknown context group CID {id}"),
            Self::UnknownContextGroupKeyword { id, keyword } => {
                write!(f, "no keyword {keyword:?} in CID {id}")
            }
            Self::AmbiguousContextGroupKeyword { id, keyword, codes } => write!(
                f,
                "keyword {keyword:?} names several codes in CID {id}: {}",
                codes.join(", ")
            ),
            Self::AmbiguousContextGroupScheme {
                id,
                keyword,
                schemes,
            } => write!(
                f,
                "keyword {keyword:?} is listed under several schemes in CID {id}: {}",
                schemes.join(", ")
            ),
        }
    }
}

impl std::error::Error for CodeError {}

/// The concepts of a scheme, sorted by keyword and code.
fn scheme_concepts(scheme: &str) -> &'static [Concept] {
    let start = CONCEPTS.partition_point(|concept| concept.scheme < scheme);
    let end = CONCEPTS.partition_point(|concept| concept.scheme <= scheme);
    &CONCEPTS[start..end]
}

/// The concepts of a `(scheme, keyword)` pair, one per code.
fn keyword_concepts(scheme: &str, keyword: &str) -> &'static [Concept] {
    let concepts = scheme_concepts(scheme);
    let start = concepts.partition_point(|concept| concept.keyword < keyword);
    let end = concepts.partition_point(|concept| concept.keyword <= keyword);
    &concepts[start..end]
}

fn code_of(concept: &Concept) -> Code {
    Code::new(concept.code, concept.scheme, concept.meaning)
}

/// The code a keyword names in `scheme`, as pydicom's `codes.<scheme>.<keyword>`.
pub fn code(scheme: &str, keyword: &str) -> Result<Code, CodeError> {
    if scheme_concepts(scheme).is_empty() {
        return Err(CodeError::UnknownScheme {
            scheme: scheme.to_owned(),
        });
    }
    match keyword_concepts(scheme, keyword) {
        [] => Err(CodeError::UnknownKeyword {
            scheme: scheme.to_owned(),
            keyword: keyword.to_owned(),
        }),
        [concept] => Ok(code_of(concept)),
        concepts => Err(CodeError::AmbiguousKeyword {
            scheme: scheme.to_owned(),
            keyword: keyword.to_owned(),
            codes: concepts
                .iter()
                .map(|concept| concept.code.to_owned())
                .collect(),
        }),
    }
}

/// The scheme designators the dictionaries know, sorted.
///
/// The list is computed once and kept, so repeated calls borrow it instead of walking the whole
/// dictionary again.
pub fn schemes() -> &'static [&'static str] {
    static SCHEMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    SCHEMES.get_or_init(|| {
        let mut schemes: Vec<&'static str> = Vec::new();
        let mut concept = 0;
        while concept < CONCEPTS.len() {
            let scheme = CONCEPTS[concept].scheme;
            schemes.push(scheme);
            concept = CONCEPTS.partition_point(|c| c.scheme <= scheme);
        }
        schemes
    })
}

/// The keywords of `scheme`, sorted, as pydicom's `Collection.dir()`.
///
/// The keywords of a scheme are collected on first use and kept, so the lookup costs a binary
/// search over the schemes after the first call rather than a walk over every concept.
pub fn keywords(scheme: &str) -> &'static [&'static str] {
    static KEYWORDS: std::sync::OnceLock<
        std::collections::BTreeMap<&'static str, Vec<&'static str>>,
    > = std::sync::OnceLock::new();
    let keywords = KEYWORDS.get_or_init(|| {
        let mut map = std::collections::BTreeMap::new();
        for scheme in schemes() {
            let concepts = scheme_concepts(scheme);
            let mut keywords: Vec<&'static str> = Vec::new();
            let mut concept = 0;
            while concept < concepts.len() {
                let keyword = concepts[concept].keyword;
                keywords.push(keyword);
                concept = concepts.partition_point(|c| c.keyword <= keyword);
            }
            map.insert(*scheme, keywords);
        }
        map
    });
    keywords.get(scheme).map_or(&[], Vec::as_slice)
}

/// The context group with this identifier, as pydicom's `codes.CID<n>`.
pub fn context_group(id: u16) -> Result<&'static ContextGroup, CodeError> {
    CONTEXT_GROUPS
        .binary_search_by_key(&id, |group| group.id)
        .map(|index| &CONTEXT_GROUPS[index])
        .map_err(|_| CodeError::UnknownContextGroup { id })
}

/// The code a keyword names within a context group's definition.
///
/// A keyword that names several codes in its scheme resolves to the one the group lists, the
/// way pydicom's `CID.__getattr__` does.
pub fn context_group_code(id: u16, keyword: &str) -> Result<Code, CodeError> {
    let group = context_group(id)?;
    let schemes: Vec<&'static str> = group
        .concepts
        .iter()
        .filter(|(_, keywords)| keywords.contains(&keyword))
        .map(|&(scheme, _)| scheme)
        .collect();
    let scheme = match schemes.as_slice() {
        [] => {
            return Err(CodeError::UnknownContextGroupKeyword {
                id,
                keyword: keyword.to_owned(),
            })
        }
        [scheme] => *scheme,
        schemes => {
            return Err(CodeError::AmbiguousContextGroupScheme {
                id,
                keyword: keyword.to_owned(),
                schemes: schemes.iter().map(|scheme| scheme.to_string()).collect(),
            })
        }
    };
    let matching: Vec<&Concept> = keyword_concepts(scheme, keyword)
        .iter()
        .filter(|concept| concept.context_groups.contains(&id))
        .collect();
    match matching.as_slice() {
        [] => Err(CodeError::UnknownContextGroupKeyword {
            id,
            keyword: keyword.to_owned(),
        }),
        [concept] => Ok(code_of(concept)),
        concepts => Err(CodeError::AmbiguousContextGroupKeyword {
            id,
            keyword: keyword.to_owned(),
            codes: concepts
                .iter()
                .map(|concept| concept.code.to_owned())
                .collect(),
        }),
    }
}

/// The SNOMED CT concept ID of a SNOMED RT code (PS3.16 Table O-1).
pub fn snomed_srt_to_sct(srt: &str) -> Option<&'static str> {
    SNOMED_SRT_TO_SCT
        .binary_search_by_key(&srt, |(code, _)| code)
        .ok()
        .map(|index| SNOMED_SRT_TO_SCT[index].1)
}

/// The SNOMED RT code of a SNOMED CT concept ID (PS3.16 Table O-1).
pub fn snomed_sct_to_srt(sct: &str) -> Option<&'static str> {
    SNOMED_SCT_TO_SRT
        .binary_search_by_key(&sct, |(code, _)| code)
        .ok()
        .map(|index| SNOMED_SCT_TO_SRT[index].1)
}

impl Concept {
    /// The code this concept names.
    pub fn code(&self) -> Code {
        code_of(self)
    }
}

impl ContextGroup {
    /// The keywords the group lists for `scheme`, when it lists any.
    pub fn keywords(&self, scheme: &str) -> Option<&'static [&'static str]> {
        self.concepts
            .iter()
            .find(|(designator, _)| *designator == scheme)
            .map(|&(_, keywords)| keywords)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyword_lookup_returns_the_code() {
        let code = code("DCM", "Median").expect("Median");
        assert_eq!(code.value, "130290");
        assert_eq!(code.scheme_designator, "DCM");
        assert_eq!(code.meaning, "Median");

        let concept = keyword_concepts("SCT", "Chest").first().expect("Chest");
        assert_eq!(concept.code, "816094009");
        assert_eq!(concept.code(), code_of(concept));
    }

    #[test]
    fn an_unknown_scheme_or_keyword_is_reported() {
        let error = code("NOPE", "Median").expect_err("unknown scheme");
        assert!(matches!(error, CodeError::UnknownScheme { .. }));

        let error = code("DCM", "NotAKeyword").expect_err("unknown keyword");
        assert!(matches!(error, CodeError::UnknownKeyword { .. }));
    }

    #[test]
    fn a_keyword_that_names_several_codes_is_reported() {
        let error = code("SRT", "Subcostal").expect_err("ambiguous");
        assert!(matches!(
            &error,
            CodeError::AmbiguousKeyword { codes, .. } if codes.len() > 1
        ));
        assert!(error.to_string().contains("Subcostal"));
    }

    #[test]
    fn context_groups_name_the_keywords_they_list() {
        let group = context_group(10).expect("CID 10");
        assert_eq!(group.name, "InterventionalDrug");
        assert!(group.keywords("SCT").is_some());
        assert!(group.keywords("DCM").is_none());
        assert!(context_group(9999).is_err());
    }

    #[test]
    fn the_context_group_picks_the_code_it_lists() {
        // CID 4 lists Subcostal only under SRT, where the keyword names two codes; only one of
        // them is a member of the group.
        assert_eq!(
            context_group_code(4, "Subcostal").expect("CID 4").value,
            "T-D4210"
        );
        assert_eq!(
            context_group_code(2, "Median").expect("CID 2").value,
            "130290"
        );

        // CID 5 lists Subcostal under SCT and SRT, so the scheme is ambiguous, as pydicom's
        // CID raises rather than picking one.
        let error = context_group_code(5, "Subcostal").expect_err("several schemes");
        assert!(matches!(
            &error,
            CodeError::AmbiguousContextGroupScheme { schemes, .. }
                if schemes == &["SCT", "SRT"]
        ));

        assert!(context_group_code(10, "Subcostal").is_err());
        assert!(context_group_code(9999, "Median").is_err());
    }

    #[test]
    fn snomed_rt_and_ct_codes_are_the_same_concept() {
        // Table O-1 maps SNOMED CT 111002 to SNOMED RT T-B7000.
        let ct = Code::new("111002", "SCT", "Parathyroid structure");
        let rt = Code::new("T-B7000", "SRT", "Parathyroid structure (body structure)");
        assert_eq!(ct, rt);
        // The meaning is not part of the concept's identity, as pydicom's `Code.__eq__`.
        assert_eq!(ct, Code::new("111002", "SCT", "Other"));
        assert_ne!(ct, Code::new("T-B7001", "SRT", "Other"));

        assert_eq!(snomed_srt_to_sct("T-B7000"), Some("111002"));
        assert_eq!(snomed_sct_to_srt("111002"), Some("T-B7000"));
        assert_eq!(snomed_srt_to_sct("nope"), None);
    }

    #[test]
    fn a_scheme_version_is_part_of_the_identity() {
        let a = Code::with_version("111002", "SCT", "X", "20240101");
        let b = Code::new("111002", "SCT", "X");
        assert_ne!(a, b);
    }

    #[test]
    fn schemes_and_keywords_are_listed_sorted_and_unique() {
        let schemes = schemes();
        assert!(schemes.contains(&"SCT"));
        assert!(schemes.contains(&"DCM"));
        assert!(schemes.windows(2).all(|pair| pair[0] < pair[1]));

        let listed = keywords("DCM");
        assert!(listed.contains(&"Median"));
        assert!(listed.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(keywords("NOPE").is_empty());
    }
}
