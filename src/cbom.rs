// SPDX-License-Identifier: AGPL-3.0-only
//! An inventory of the cryptography a COBOL source asks for, laid out as a
//! CycloneDX 1.6 cryptography bill of materials (CBOM). The output has not
//! yet been validated against the CycloneDX schema, nor the table of
//! services against IBM's documentation. It reads tokens only, so it works
//! on any fixed-format COBOL, including programs the translator refuses.
//!
//! What is found: calls to ICSF callable services by literal name
//! (CALL 'CSNBENC'), and such names in other literals, which is how a
//! dynamic CALL through a data item gets its target. Nothing is said about
//! which algorithm a service runs when its rule array decides that at run
//! time; no cryptography is implemented here.

use crate::diag::Diag;
use crate::emit::{json_string, VERSION};
use crate::lexer::{lex, Tk};

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// The service name as written, upper case.
    pub service: String,
    pub line: u32,
    /// True for CALL 'NAME'; false for the name in some other literal.
    pub called: bool,
}

/// What is known of a service: its title, the CycloneDX primitive and
/// functions, and the algorithms it can stand for.
pub struct Service {
    pub title: &'static str,
    pub primitive: &'static str,
    pub functions: &'static [&'static str],
    pub family: &'static str,
}

/// CCA services, by the letters after CSNB / CSNE (and the CSF alias).
const CCA_SYMMETRIC: &[(&str, Service)] = &[
    (
        "ENC",
        Service {
            title: "Encipher",
            primitive: "block-cipher",
            functions: &["encrypt"],
            family: "DES, Triple-DES",
        },
    ),
    (
        "DEC",
        Service {
            title: "Decipher",
            primitive: "block-cipher",
            functions: &["decrypt"],
            family: "DES, Triple-DES",
        },
    ),
    (
        "SAE",
        Service {
            title: "Symmetric Algorithm Encipher",
            primitive: "block-cipher",
            functions: &["encrypt"],
            family: "AES",
        },
    ),
    (
        "SAD",
        Service {
            title: "Symmetric Algorithm Decipher",
            primitive: "block-cipher",
            functions: &["decrypt"],
            family: "AES",
        },
    ),
    (
        "SYE",
        Service {
            title: "Symmetric Key Encipher",
            primitive: "block-cipher",
            functions: &["encrypt"],
            family: "AES, DES, Triple-DES",
        },
    ),
    (
        "SYD",
        Service {
            title: "Symmetric Key Decipher",
            primitive: "block-cipher",
            functions: &["decrypt"],
            family: "AES, DES, Triple-DES",
        },
    ),
    (
        "OWH",
        Service {
            title: "One-Way Hash Generate",
            primitive: "hash",
            functions: &["digest"],
            family: "SHA-1, SHA-2, MD5, RIPEMD-160 (by rule array)",
        },
    ),
    (
        "MGN",
        Service {
            title: "MAC Generate",
            primitive: "mac",
            functions: &["tag"],
            family: "DES / Triple-DES MAC",
        },
    ),
    (
        "MVR",
        Service {
            title: "MAC Verify",
            primitive: "mac",
            functions: &["verify"],
            family: "DES / Triple-DES MAC",
        },
    ),
    (
        "HMG",
        Service {
            title: "HMAC Generate",
            primitive: "mac",
            functions: &["tag"],
            family: "HMAC-SHA",
        },
    ),
    (
        "HMV",
        Service {
            title: "HMAC Verify",
            primitive: "mac",
            functions: &["verify"],
            family: "HMAC-SHA",
        },
    ),
    (
        "RNG",
        Service {
            title: "Random Number Generate",
            primitive: "drbg",
            functions: &["generate"],
            family: "random numbers",
        },
    ),
    (
        "RNGL",
        Service {
            title: "Random Number Generate Long",
            primitive: "drbg",
            functions: &["generate"],
            family: "random numbers",
        },
    ),
    (
        "KGN",
        Service {
            title: "Key Generate",
            primitive: "other",
            functions: &["keygen"],
            family: "DES, AES keys",
        },
    ),
    (
        "KGN2",
        Service {
            title: "Key Generate2",
            primitive: "other",
            functions: &["keygen"],
            family: "AES, HMAC keys",
        },
    ),
    (
        "KEX",
        Service {
            title: "Key Export",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "KIM",
        Service {
            title: "Key Import",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "KTB",
        Service {
            title: "Key Token Build",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "KPI",
        Service {
            title: "Key Part Import",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "CKI",
        Service {
            title: "Clear Key Import",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "CKM",
        Service {
            title: "Multiple Clear Key Import",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "SKI",
        Service {
            title: "Secure Key Import",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "KYT",
        Service {
            title: "Key Test",
            primitive: "other",
            functions: &["verify"],
            family: "key management",
        },
    ),
    (
        "PGN",
        Service {
            title: "Clear PIN Generate",
            primitive: "other",
            functions: &["generate"],
            family: "PIN processing (DES)",
        },
    ),
    (
        "EPG",
        Service {
            title: "Encrypted PIN Generate",
            primitive: "other",
            functions: &["generate"],
            family: "PIN processing (DES)",
        },
    ),
    (
        "PVR",
        Service {
            title: "Encrypted PIN Verify",
            primitive: "other",
            functions: &["verify"],
            family: "PIN processing (DES)",
        },
    ),
    (
        "PTR",
        Service {
            title: "Encrypted PIN Translate",
            primitive: "other",
            functions: &["other"],
            family: "PIN processing (DES)",
        },
    ),
    (
        "CPE",
        Service {
            title: "Clear PIN Encrypt",
            primitive: "other",
            functions: &["encrypt"],
            family: "PIN processing (DES)",
        },
    ),
];

/// CCA public-key services, by the letters after CSND / CSNF.
const CCA_PKA: &[(&str, Service)] = &[
    (
        "DSG",
        Service {
            title: "Digital Signature Generate",
            primitive: "signature",
            functions: &["sign"],
            family: "RSA, ECDSA (by key token)",
        },
    ),
    (
        "DSV",
        Service {
            title: "Digital Signature Verify",
            primitive: "signature",
            functions: &["verify"],
            family: "RSA, ECDSA (by key token)",
        },
    ),
    (
        "PKE",
        Service {
            title: "PKA Encrypt",
            primitive: "pke",
            functions: &["encrypt"],
            family: "RSA",
        },
    ),
    (
        "PKD",
        Service {
            title: "PKA Decrypt",
            primitive: "pke",
            functions: &["decrypt"],
            family: "RSA",
        },
    ),
    (
        "PKG",
        Service {
            title: "PKA Key Generate",
            primitive: "other",
            functions: &["keygen"],
            family: "RSA, ECC keys",
        },
    ),
    (
        "PKB",
        Service {
            title: "PKA Key Token Build",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "PKI",
        Service {
            title: "PKA Key Import",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "PKX",
        Service {
            title: "PKA Public Key Extract",
            primitive: "other",
            functions: &["other"],
            family: "key management",
        },
    ),
    (
        "SYX",
        Service {
            title: "Symmetric Key Export",
            primitive: "other",
            functions: &["other"],
            family: "key transport (RSA)",
        },
    ),
    (
        "SYI",
        Service {
            title: "Symmetric Key Import",
            primitive: "other",
            functions: &["other"],
            family: "key transport (RSA)",
        },
    ),
    (
        "SYG",
        Service {
            title: "Symmetric Key Generate",
            primitive: "other",
            functions: &["keygen"],
            family: "key transport (RSA)",
        },
    ),
    (
        "EDH",
        Service {
            title: "ECC Diffie-Hellman",
            primitive: "key-agree",
            functions: &["keyderive"],
            family: "ECDH",
        },
    ),
];

/// PKCS #11 services, by the letters after CSFP.
const PKCS11: &[(&str, Service)] = &[
    (
        "TRC",
        Service {
            title: "PKCS #11 Token Record Create",
            primitive: "other",
            functions: &["other"],
            family: "token management",
        },
    ),
    (
        "TRD",
        Service {
            title: "PKCS #11 Token Record Delete",
            primitive: "other",
            functions: &["other"],
            family: "token management",
        },
    ),
    (
        "TRL",
        Service {
            title: "PKCS #11 Token Record List",
            primitive: "other",
            functions: &["other"],
            family: "token management",
        },
    ),
    (
        "GAV",
        Service {
            title: "PKCS #11 Get Attribute Value",
            primitive: "other",
            functions: &["other"],
            family: "token management",
        },
    ),
    (
        "SAV",
        Service {
            title: "PKCS #11 Set Attribute Value",
            primitive: "other",
            functions: &["other"],
            family: "token management",
        },
    ),
    (
        "GSK",
        Service {
            title: "PKCS #11 Generate Secret Key",
            primitive: "other",
            functions: &["keygen"],
            family: "by mechanism",
        },
    ),
    (
        "GKP",
        Service {
            title: "PKCS #11 Generate Key Pair",
            primitive: "other",
            functions: &["keygen"],
            family: "by mechanism",
        },
    ),
    (
        "SKE",
        Service {
            title: "PKCS #11 Secret Key Encrypt",
            primitive: "block-cipher",
            functions: &["encrypt"],
            family: "by mechanism",
        },
    ),
    (
        "SKD",
        Service {
            title: "PKCS #11 Secret Key Decrypt",
            primitive: "block-cipher",
            functions: &["decrypt"],
            family: "by mechanism",
        },
    ),
    (
        "PKS",
        Service {
            title: "PKCS #11 Private Key Sign",
            primitive: "signature",
            functions: &["sign"],
            family: "by mechanism",
        },
    ),
    (
        "PKV",
        Service {
            title: "PKCS #11 Public Key Verify",
            primitive: "signature",
            functions: &["verify"],
            family: "by mechanism",
        },
    ),
    (
        "OWH",
        Service {
            title: "PKCS #11 One-Way Hash, Sign or Verify",
            primitive: "hash",
            functions: &["digest"],
            family: "by mechanism",
        },
    ),
    (
        "HMG",
        Service {
            title: "PKCS #11 Generate Keyed MAC",
            primitive: "mac",
            functions: &["tag"],
            family: "by mechanism",
        },
    ),
    (
        "HMV",
        Service {
            title: "PKCS #11 Verify Keyed MAC",
            primitive: "mac",
            functions: &["verify"],
            family: "by mechanism",
        },
    ),
    (
        "PRF",
        Service {
            title: "PKCS #11 Pseudo-Random Function",
            primitive: "drbg",
            functions: &["generate"],
            family: "by mechanism",
        },
    ),
    (
        "DVK",
        Service {
            title: "PKCS #11 Derive Key",
            primitive: "kdf",
            functions: &["keyderive"],
            family: "by mechanism",
        },
    ),
    (
        "DMK",
        Service {
            title: "PKCS #11 Derive Multiple Keys",
            primitive: "kdf",
            functions: &["keyderive"],
            family: "by mechanism",
        },
    ),
    (
        "WPK",
        Service {
            title: "PKCS #11 Wrap Key",
            primitive: "other",
            functions: &["encapsulate"],
            family: "by mechanism",
        },
    ),
    (
        "UWK",
        Service {
            title: "PKCS #11 Unwrap Key",
            primitive: "other",
            functions: &["decapsulate"],
            family: "by mechanism",
        },
    ),
];

const UNCLASSIFIED: Service = Service {
    title: "ICSF callable service not in COBOL Neo's table",
    primitive: "unknown",
    functions: &["unknown"],
    family: "unknown",
};

/// The interface a name belongs to and its suffix, if it has the shape of
/// an ICSF callable service name.
fn split(name: &str) -> Option<(&'static str, &str)> {
    if !(6..=8).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return None;
    }
    let after = |prefix: &str| name.strip_prefix(prefix);
    if let Some(rest) = after("CSNB").or(after("CSNE")) {
        Some(("CCA", rest))
    } else if let Some(rest) = after("CSND").or(after("CSNF")) {
        Some(("CCA-PKA", rest))
    } else if let Some(rest) = after("CSFP") {
        Some(("PKCS11", rest))
    } else {
        after("CSF").map(|rest| ("CSF", rest))
    }
}

pub fn is_service(name: &str) -> bool {
    split(name).is_some()
}

/// The interface (for the BOM's properties) and what is known of a service.
pub fn describe(name: &str) -> (&'static str, &'static Service) {
    let find = |table: &'static [(&'static str, Service)], suffix: &str| {
        table.iter().find(|(s, _)| *s == suffix).map(|(_, v)| v)
    };
    match split(name) {
        Some(("CCA", s)) => (
            "IBM ICSF, CCA",
            find(CCA_SYMMETRIC, s).unwrap_or(&UNCLASSIFIED),
        ),
        Some(("CCA-PKA", s)) => (
            "IBM ICSF, CCA public-key",
            find(CCA_PKA, s).unwrap_or(&UNCLASSIFIED),
        ),
        Some(("PKCS11", s)) => (
            "IBM ICSF, PKCS #11",
            find(PKCS11, s).unwrap_or(&UNCLASSIFIED),
        ),
        Some((_, s)) => (
            "IBM ICSF, CCA (CSF alias)",
            find(CCA_SYMMETRIC, s)
                .or_else(|| find(CCA_PKA, s))
                .unwrap_or(&UNCLASSIFIED),
        ),
        None => ("unknown", &UNCLASSIFIED),
    }
}

pub fn scan(src: &str) -> Result<Vec<Finding>, Diag> {
    let lexed = lex(src)?;
    let mut out = Vec::new();
    for (i, t) in lexed.toks.iter().enumerate() {
        if t.kind != Tk::Str {
            continue;
        }
        let name = t.text.trim().to_ascii_uppercase();
        if !is_service(&name) {
            continue;
        }
        let called = i > 0 && lexed.toks[i - 1].kind == Tk::Word && lexed.toks[i - 1].up == "CALL";
        out.push(Finding {
            service: name,
            line: t.line,
            called,
        });
    }
    Ok(out)
}

/// The CBOM for some sources: each a name and what was found in it.
pub fn cbom_json(sources: &[(String, Vec<Finding>)]) -> String {
    let q = json_string;
    let mut names: Vec<&str> = sources
        .iter()
        .flat_map(|(_, f)| f.iter().map(|x| x.service.as_str()))
        .collect();
    names.sort();
    names.dedup();
    let subject = if sources.len() == 1 {
        sources[0].0.clone()
    } else {
        "COBOL sources".to_string()
    };
    let subject_ref = format!("source:{}", subject);

    let mut s = String::new();
    s.push_str("{\n");
    s.push_str("  \"bomFormat\": \"CycloneDX\",\n");
    s.push_str("  \"specVersion\": \"1.6\",\n");
    s.push_str("  \"version\": 1,\n");
    s.push_str("  \"metadata\": {\n");
    s.push_str(&format!(
        "    \"tools\": {{\"components\": [{{\"type\": \"application\", \"name\": \"cobneo\", \"version\": {}}}]}},\n",
        q(VERSION)
    ));
    s.push_str(&format!(
        "    \"component\": {{\"type\": \"application\", \"bom-ref\": {}, \"name\": {}}}\n",
        q(&subject_ref),
        q(&subject)
    ));
    s.push_str("  },\n");
    s.push_str("  \"components\": [\n");
    for (k, name) in names.iter().enumerate() {
        let (interface, svc) = describe(name);
        s.push_str("    {\n");
        s.push_str("      \"type\": \"cryptographic-asset\",\n");
        s.push_str(&format!(
            "      \"bom-ref\": {},\n",
            q(&format!("crypto:{}", name))
        ));
        s.push_str(&format!("      \"name\": {},\n", q(name)));
        s.push_str(&format!(
            "      \"description\": {},\n",
            q(&format!(
                "{} ({}). Found by name only: the algorithm, mode and key length are chosen at run time and are not resolved by COBOL Neo {}.",
                svc.title, interface, VERSION
            ))
        ));
        s.push_str("      \"cryptoProperties\": {\n");
        s.push_str("        \"assetType\": \"algorithm\",\n");
        let funcs: Vec<String> = svc.functions.iter().map(|f| q(f)).collect();
        s.push_str(&format!(
            "        \"algorithmProperties\": {{\"primitive\": {}, \"cryptoFunctions\": [{}], \"implementationPlatform\": \"s390x\", \"executionEnvironment\": \"unknown\"}}\n",
            q(svc.primitive),
            funcs.join(", ")
        ));
        s.push_str("      },\n");
        s.push_str("      \"evidence\": {\"occurrences\": [\n");
        let mut occ: Vec<String> = Vec::new();
        for (file, findings) in sources {
            for f in findings.iter().filter(|f| f.service == *name) {
                occ.push(format!(
                    "        {{\"location\": {}, \"line\": {}, \"additionalContext\": {}}}",
                    q(file),
                    f.line,
                    q(if f.called {
                        "CALL with a literal name"
                    } else {
                        "the name in a literal, as used for a dynamic CALL"
                    })
                ));
            }
        }
        s.push_str(&occ.join(",\n"));
        s.push_str("\n      ]},\n");
        s.push_str("      \"properties\": [\n");
        s.push_str(&format!(
            "        {{\"name\": \"cobol-neo:interface\", \"value\": {}}},\n",
            q(interface)
        ));
        s.push_str(&format!(
            "        {{\"name\": \"cobol-neo:algorithm-family\", \"value\": {}}}\n",
            q(svc.family)
        ));
        s.push_str("      ]\n");
        s.push_str(&format!(
            "    }}{}\n",
            if k + 1 == names.len() { "" } else { "," }
        ));
    }
    s.push_str("  ],\n");
    let refs: Vec<String> = names.iter().map(|n| q(&format!("crypto:{}", n))).collect();
    s.push_str(&format!(
        "  \"dependencies\": [{{\"ref\": {}, \"dependsOn\": [{}]}}]\n",
        q(&subject_ref),
        refs.join(", ")
    ));
    s.push_str("}\n");
    s
}
