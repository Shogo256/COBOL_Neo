// SPDX-License-Identifier: AGPL-3.0-only
//! An inventory of the cryptography a COBOL source asks for, written as a
//! CycloneDX 1.6 cryptography bill of materials (CBOM). It reads tokens
//! only, so it works on any fixed-format COBOL, including programs the
//! translator refuses.
//!
//! What is found: calls to ICSF callable services by literal name
//! (CALL 'CSNBENC'), and such names in other literals, which is how a
//! dynamic CALL through a data item gets its target. Nothing is said about
//! which algorithm a service runs when its rule array decides that at run
//! time; no cryptography is implemented here.
//!
//! The names and titles of the services are those of IBM's book, named in
//! `SOURCE`. Nothing in the table comes from anywhere else.

use crate::copy::{expand, Library, NoLibrary};
use crate::diag::Diag;
use crate::emit::{json_string, VERSION};
use crate::lexer::Tk;

/// The document the table below was taken from.
pub const SOURCE: &str = "z/OS 3.1 Cryptographic Services Integrated Cryptographic Service Facility Application Programmer's Guide, SC14-7508-60, for ICSF FMID HCR77E0, last updated 2025-06-13";

/// Where it was read, and when.
pub const SOURCE_URL: &str =
    "https://www.ibm.com/docs/en/SSLTBW_3.1.0/pdf/csfb400_icsf_apg_hcr77e0.pdf";
pub const SOURCE_READ: &str = "2026-12-04";

/// Appendix I, Table 689, "Resource names for CCA and ICSF entry points":
/// every row, in the order printed. For each service: its descriptive
/// name, then the CCA entry point names (31-bit, 64-bit) and the ICSF
/// entry point names (31-bit, 64-bit); empty where the book prints N/A.
/// Taken from the text of the PDF by a script, not typed in. Two 64-bit
/// names are kept as the table prints them (CSNBECU2, CSNBERG2), though
/// the chapters that describe those services head them otherwise; see
/// `HEADINGS`.
const TABLE: [(&str, [&str; 4]); 197] = [
    (
        "Authentication Parameter Generate",
        ["CSNBAPG", "CSNEAPG", "CSFAPG", "CSFAPG6"],
    ),
    (
        "Cipher Text Translate2",
        ["CSNBCTT2", "CSNECTT2", "CSFCTT2", "CSFCTT26"],
    ),
    (
        "Cipher Text Translate2",
        ["CSNBCTT3", "CSNECTT3", "CSFCTT3", "CSFCTT36"],
    ),
    (
        "CKDS Key Record Create",
        ["CSNBKRC", "CSNEKRC", "CSFKRC", "CSFKRC6"],
    ),
    (
        "CKDS Key Record Create2",
        ["CSNBKRC2", "CSNEKRC2", "CSFKRC2", "CSFKRC26"],
    ),
    (
        "CKDS Key Record Delete",
        ["CSNBKRD", "CSNEKRD", "CSFKRD", "CSFKRD6"],
    ),
    (
        "CKDS Key Record Read",
        ["CSNBKRR", "CSNEKRR", "CSFKRR", "CSFKRR6"],
    ),
    (
        "CKDS Key Record Read2",
        ["CSNBKRR2", "CSNEKRR2", "CSFKRR2", "CSFKRR26"],
    ),
    (
        "CKDS Key Record Write",
        ["CSNBKRW", "CSNEKRW", "CSFKRW", "CSFKRW6"],
    ),
    (
        "CKDS Key Record Write2",
        ["CSNBKRW2", "CSNEKRW2", "CSFKRW2", "CSFKRW26"],
    ),
    (
        "Clear Key Import",
        ["CSNBCKI", "CSNECKI", "CSFCKI", "CSFCKI6"],
    ),
    (
        "Clear PIN Encrypt",
        ["CSNBCPE", "CSNECPE", "CSFCPE", "CSFCPE6"],
    ),
    (
        "Clear PIN Generate",
        ["CSNBPGN", "CSNEPGN", "CSFPGN", "CSFPGN6"],
    ),
    (
        "Clear PIN Generate Alternate",
        ["CSNBCPA", "CSNECPA", "CSFCPA", "CSFCPA6"],
    ),
    (
        "Control Vector Generate",
        ["CSNBCVG", "CSNECVG", "CSFCVG", "CSFCVG6"],
    ),
    (
        "Control Vector Translate",
        ["CSNBCVT", "CSNECVT", "CSFCVT", "CSFCVT6"],
    ),
    (
        "Coordinated KDS Administration",
        ["", "", "CSFCRC", "CSFCRC6"],
    ),
    (
        "Cryptographic Usage Statistic",
        ["", "", "CSFSTAT", "CSFSTAT6"],
    ),
    (
        "Cryptographic Variable Encipher",
        ["CSNBCVE", "CSNECVE", "CSFCVE", "CSFCVE6"],
    ),
    (
        "CVV Key Combine",
        ["CSNBCKC", "CSNECKC", "CSFCKC", "CSFCKC6"],
    ),
    (
        "Data Key Export",
        ["CSNBDKX", "CSNEDKX", "CSFDKX", "CSFDKX6"],
    ),
    (
        "Data Key Import",
        ["CSNBDKM", "CSNEDKM", "CSFDKM", "CSFDKM6"],
    ),
    ("Decipher", ["CSNBDEC", "CSNEDEC", "CSFDEC", "CSFDEC6"]),
    ("Decipher", ["CSNBDEC1", "CSNEDEC1", "CSFDEC1", "CSFDEC16"]),
    ("Decode", ["CSNBDCO", "CSNEDCO", "CSFDCO", "CSFDCO6"]),
    ("Derive ICC MK", ["CSNBDCM", "CSNEDCM", "CSFDCM", "CSFDCM6"]),
    (
        "Derive Session Key",
        ["CSNBDSK", "CSNEDSK", "CSFDSK", "CSFDSK6"],
    ),
    (
        "Digital Signature Generate",
        ["CSNDDSG", "CSNFDSG", "CSFDSG", "CSFDSG6"],
    ),
    (
        "Digital Signature Verify",
        ["CSNDDSV", "CSNFDSV", "CSFDSV", "CSFDSV6"],
    ),
    (
        "Diversified Key Generate",
        ["CSNBDKG", "CSNEDKG", "CSFDKG", "CSFDKG6"],
    ),
    (
        "Diversified Key Generate2",
        ["CSNBDKG2", "CSNEDKG2", "CSFDKG2", "CSFDKG26"],
    ),
    (
        "Diversify Directed Key",
        ["CSNBDDK", "CSNEDDK", "CSFDDK", "CSFDDK6"],
    ),
    (
        "DK Deterministic PIN Generate",
        ["CSNBDDPG", "CSNEDDPG", "CSFDDPG", "CSFDDPG6"],
    ),
    (
        "DK Migrate PIN",
        ["CSNBDMP", "CSNEDMP", "CSFDMP", "CSFDMP6"],
    ),
    (
        "DK PAN Modify in Transaction",
        ["CSNBDPMT", "CSNEDPMT", "CSFDPMT", "CSFDPMT6"],
    ),
    (
        "DK PAN Translate",
        ["CSNBDPT", "CSNEDPT", "CSFDPT", "CSFDPT6"],
    ),
    ("DK PIN Change", ["CSNBDPC", "CSNEDPC", "CSFDPC", "CSFDPC6"]),
    ("DK PIN Verify", ["CSNBDPV", "CSNEDPV", "CSFDPV", "CSFDPV6"]),
    (
        "DK PRW Card Number Update",
        ["CSNBDPNU", "CSNEDPNU", "CSFDPNU", "CSFDPNU6"],
    ),
    (
        "DK PRW Card Number Update2",
        ["CSNBDCU2", "CSNBECU2", "CSFDCU2", "CSFDCU26"],
    ),
    (
        "DK PRW CMAC Generate",
        ["CSNBDPCG", "CSNEDPCG", "CSFDPCG", "CSFDPCG6"],
    ),
    (
        "DK Random PIN Generate",
        ["CSNBDRPG", "CSNEDRPG", "CSFDRPG", "CSFDRPG6"],
    ),
    (
        "DK Random PIN Generate2",
        ["CSNBDRG2", "CSNBERG2", "CSFDRG2", "CSFDRG26"],
    ),
    (
        "DK Regenerate PRW",
        ["CSNBDRP", "CSNEDRP", "CSFDRP", "CSFDRP6"],
    ),
    (
        "ECC Diffie-Hellman",
        ["CSNDEDH", "CSNFEDH", "CSFEDH", "CSFEDH6"],
    ),
    (
        "EMV Scripting Service",
        ["CSNBESC", "CSNEESC", "CSFESC", "CSFESC6"],
    ),
    (
        "EMV Transaction (ARQC/ARPC) Service",
        ["CSNBEAC", "CSNEEAC", "CSFEAC", "CSFEAC6"],
    ),
    (
        "EMV Verification Functions",
        ["CSNBEVF", "CSNEEVF", "CSFEVF", "CSFEVF6"],
    ),
    ("Encipher", ["CSNBENC", "CSNEENC", "CSFENC", "CSFENC6"]),
    ("Encipher", ["CSNBENC1", "CSNEENC1", "CSFENC1", "CSFENC16"]),
    ("Encode", ["CSNBECO", "CSNEECO", "CSFECO", "CSFECO6"]),
    (
        "Encrypted PIN Generate",
        ["CSNBEPG", "CSNEEPG", "CSFEPG", "CSFEPG6"],
    ),
    (
        "Encrypted PIN Translate",
        ["CSNBPTR", "CSNEPTR", "CSFPTR", "CSFPTR6"],
    ),
    (
        "Encrypted PIN Translate2",
        ["CSNBPTR2", "CSNEPTR2", "CSFPTR2", "CSFPTR26"],
    ),
    (
        "Encrypted PIN Translate Enhanced",
        ["CSNBPTRE", "CSNEPTRE", "CSFPTRE", "CSFPTRE6"],
    ),
    (
        "Encrypted PIN Verify",
        ["CSNBPVR", "CSNEPVR", "CSFPVR", "CSFPVR6"],
    ),
    (
        "Encrypted PIN Verify2",
        ["CSNBPVR2", "CSNEPVR2", "CSFPVR2", "CSFPVR26"],
    ),
    (
        "Field Level Decipher",
        ["CSNBFLD", "CSNEFLD", "CSFFLD", "CSFFLD6"],
    ),
    (
        "Field Level Encipher",
        ["CSNBFLE", "CSNEFLE", "CSFFLE", "CSFFLE6"],
    ),
    (
        "Format Preserving Algorithms Decipher",
        ["CSNBFFXD", "CSNEFFXD", "CSFFFXD", "CSFFFXD6"],
    ),
    (
        "Format Preserving Algorithms Encipher",
        ["CSNBFFXE", "CSNEFFXE", "CSFFFXE", "CSFFFXE6"],
    ),
    (
        "Format Preserving Algorithms Translate",
        ["CSNBFFXT", "CSNEFFXT", "CSFFFXT", "CSFFFXT6"],
    ),
    (
        "FPE Decipher",
        ["CSNBFPED", "CSNEFPED", "CSFFPED", "CSFFPED6"],
    ),
    (
        "FPE Encipher",
        ["CSNBFPEE", "CSNEFPEE", "CSFFPEE", "CSFFPEE6"],
    ),
    (
        "FPE Translate",
        ["CSNBFPET", "CSNEFPET", "CSFFPET", "CSFFPET6"],
    ),
    (
        "Generate Issuer MK",
        ["CSNBGIM", "CSNEGIM", "CSFGIM", "CSFGIM6"],
    ),
    ("HMAC Generate", ["CSNBHMG", "CSNEHMG", "CSFHMG", "CSFHMG6"]),
    (
        "HMAC Generate",
        ["CSNBHMG1", "CSNEHMG1", "CSFHMG1", "CSFHMG16"],
    ),
    ("HMAC Verify", ["CSNBHMV", "CSNEHMV", "CSFHMV", "CSFHMV6"]),
    (
        "HMAC Verify",
        ["CSNBHMV1", "CSNEHMV1", "CSFHMV1", "CSFHMV16"],
    ),
    ("ICSF Multi-Purpose Service", ["", "", "CSFMPS", "CSFMPS6"]),
    ("ICSF Query Algorithm", ["", "", "CSFIQA", "CSFIQA6"]),
    ("ICSF Query Facility", ["", "", "CSFIQF", "CSFIQF6"]),
    ("ICSF Query Facility2", ["", "", "CSFIQF2", "CSFIQF26"]),
    ("Key Data Set List", ["", "", "CSFKDSL", "CSFKDSL6"]),
    (
        "Key Data Set Metadata Read",
        ["", "", "CSFKDMR", "CSFKDMR6"],
    ),
    (
        "Key Data Set Metadata Write",
        ["", "", "CSFKDMW", "CSFKDMW6"],
    ),
    (
        "Key Data Set Record Retrieve",
        ["", "", "CSFRRT", "CSFRRT6"],
    ),
    ("Key Data Set Update", ["", "", "CSFKDU", "CSFKDU6"]),
    (
        "Key Encryption Translate",
        ["CSNBKET", "CSNEKET", "CSFKET", "CSFKET6"],
    ),
    ("Key Export", ["CSNBKEX", "CSNEKEX", "CSFKEX", "CSFKEX6"]),
    ("Key Generate", ["CSNBKGN", "CSNEKGN", "CSFKGN", "CSFKGN6"]),
    (
        "Key Generate2",
        ["CSNBKGN2", "CSNEKGN2", "CSFKGN2", "CSFKGN26"],
    ),
    ("Key Import", ["CSNBKIM", "CSNEKIM", "CSFKIM", "CSFKIM6"]),
    (
        "Key Part Import",
        ["CSNBKPI", "CSNEKPI", "CSFKPI", "CSFKPI6"],
    ),
    (
        "Key Part Import2",
        ["CSNBKPI2", "CSNEKPI2", "CSFKPI2", "CSFKPI26"],
    ),
    ("Key Test", ["CSNBKYT", "CSNEKYT", "CSFKYT", "CSFKYT6"]),
    ("Key Test2", ["CSNBKYT2", "CSNEKYT2", "CSFKYT2", "CSFKYT26"]),
    (
        "Key Test Extended",
        ["CSNBKYTX", "CSNEKYTX", "CSFKYTX", "CSFKYTX6"],
    ),
    (
        "Key Token Build",
        ["CSNBKTB", "CSNEKTB", "CSFKTB", "CSFKTB6"],
    ),
    (
        "Key Token Build2",
        ["CSNBKTB2", "CSNEKTB2", "CSFKTB2", "CSFKTB26"],
    ),
    ("Key Token Wrap", ["", "", "CSFWRP", "CSFWRP6"]),
    ("Key Translate", ["CSNBKTR", "CSNEKTR", "CSFKTR", "CSFKTR6"]),
    (
        "Key Translate2",
        ["CSNBKTR2", "CSNEKTR2", "CSFKTR2", "CSFKTR26"],
    ),
    ("MAC Generate", ["CSNBMGN", "CSNEMGN", "CSFMGN", "CSFMGN6"]),
    (
        "MAC Generate",
        ["CSNBMGN1", "CSNEMGN1", "CSFMGN1", "CSFMGN16"],
    ),
    (
        "MAC Generate2",
        ["CSNBMGN2", "CSNEMGN2", "CSFMGN2", "CSFMGN26"],
    ),
    (
        "MAC Generate2",
        ["CSNBMGN3", "CSNEMGN3", "CSFMGN3", "CSFMGN36"],
    ),
    ("MAC Verify", ["CSNBMVR", "CSNEMVR", "CSFMVR", "CSFMVR6"]),
    (
        "MAC Verify",
        ["CSNBMVR1", "CSNEMVR1", "CSFMVR1", "CSFMVR16"],
    ),
    (
        "MAC Verify2",
        ["CSNBMVR2", "CSNEMVR2", "CSFMVR2", "CSFMVR26"],
    ),
    (
        "MAC Verify2",
        ["CSNBMVR3", "CSNEMVR3", "CSFMVR3", "CSFMVR36"],
    ),
    ("MDC Generate", ["CSNBMDG", "CSNEMDG", "CSFMDG", "CSFMDG6"]),
    (
        "MDC Generate",
        ["CSNBMDG1", "CSNEMDG1", "CSFMDG1", "CSFMDG16"],
    ),
    (
        "Multi-MAC Scheme",
        ["CSNBMMS", "CSNEMMS", "CSFMMS", "CSFMMS6"],
    ),
    (
        "Multiple Clear Key Import",
        ["CSNBCKM", "CSNECKM", "CSFCKM", "CSFCKM6"],
    ),
    (
        "Multiple Secure Key Import",
        ["CSNBSKM", "CSNESKM", "CSFSKM", "CSFSKM6"],
    ),
    (
        "One-Way Hash Generate",
        ["CSNBOWH", "CSNEOWH", "CSFOWH", "CSFOWH6"],
    ),
    (
        "One-Way Hash Generate",
        ["CSNBOWH1", "CSNEOWH1", "CSFOWH1", "CSFOWH16"],
    ),
    ("PCI Interface", ["", "", "CSFPCI", "CSFPCI6"]),
    (
        "PIN Change/Unblock",
        ["CSNBPCU", "CSNEPCU", "CSFPCU", "CSFPCU6"],
    ),
    ("PKA Decrypt", ["CSNDPKD", "CSNFPKD", "CSFPKD", "CSFPKD6"]),
    ("PKA Encrypt", ["CSNDPKE", "CSNFPKE", "CSFPKE", "CSFPKE6"]),
    (
        "PKA Key Generate",
        ["CSNDPKG", "CSNFPKG", "CSFPKG", "CSFPKG6"],
    ),
    (
        "PKA Key Import",
        ["CSNDPKI", "CSNFPKI", "CSFPKI", "CSFPKI6"],
    ),
    (
        "PKA Key Token Build",
        ["CSNDPKB", "CSNFPKB", "CSFPKB", "CSFPKB6"],
    ),
    (
        "PKA Key Token Change",
        ["CSNDKTC", "CSNFKTC", "CSFPKTC", "CSFPKTC6"],
    ),
    (
        "PKA Key Translate",
        ["CSNDPKT", "CSNFPKT", "CSFPKT", "CSFPKT6"],
    ),
    (
        "PKA Public Key Extract",
        ["CSNDPKX", "CSNFPKX", "CSFPKX", "CSFPKX6"],
    ),
    ("PKCS #11 Derive Key", ["", "", "CSFPDVK", "CSFPDVK6"]),
    (
        "PKCS #11 Derive Multiple Keys",
        ["", "", "CSFPDMK", "CSFPDMK6"],
    ),
    (
        "PKCS #11 Generate Keyed MAC",
        ["", "", "CSFPHMG", "CSFPHMG6"],
    ),
    (
        "PKCS #11 Generate Key Pair",
        ["", "", "CSFPGKP", "CSFPGKP6"],
    ),
    (
        "PKCS #11 Generate Secret Key",
        ["", "", "CSFPGSK", "CSFPGSK6"],
    ),
    (
        "PKCS #11 Get Attribute Value",
        ["", "", "CSFPGAV", "CSFPGAV6"],
    ),
    (
        "PKCS #11 One-Way Hash, Sign, or Verify",
        ["", "", "CSFPOWH", "CSFPOWH6"],
    ),
    ("PKCS #11 Private Key Sign", ["", "", "CSFPPKS", "CSFPPKS6"]),
    (
        "PKCS #11 Private Key Structure Decrypt",
        ["", "", "CSFPPD2", "CSFPPD26"],
    ),
    (
        "PKCS #11 Private Key Structure Sign",
        ["", "", "CSFPPS2", "CSFPPS26"],
    ),
    (
        "PKCS #11 Pseudo-Random Function",
        ["", "", "CSFPPRF", "CSFPPRF6"],
    ),
    (
        "PKCS #11 Public Key Structure Encrypt",
        ["", "", "CSFPPE2", "CSFPPE26"],
    ),
    (
        "PKCS #11 Public Key Structure Verify",
        ["", "", "CSFPPV2", "CSFPPV26"],
    ),
    (
        "PKCS #11 Public Key Verify",
        ["", "", "CSFPPKV", "CSFPPKV6"],
    ),
    (
        "PKCS #11 Secret Key Decrypt",
        ["", "", "CSFPSKD", "CSFPSKD6"],
    ),
    (
        "PKCS #11 Secret Key Encrypt",
        ["", "", "CSFPSKE", "CSFPSKE6"],
    ),
    (
        "PKCS #11 Secret Key Reencrypt",
        ["", "", "CSFPSKR", "CSFPSKR6"],
    ),
    (
        "PKCS #11 Set Attribute Value",
        ["", "", "CSFPSAV", "CSFPSAV6"],
    ),
    (
        "PKCS #11 Token Record Create",
        ["", "", "CSFPTRC", "CSFPTRC6"],
    ),
    (
        "PKCS #11 Token Record Delete",
        ["", "", "CSFPTRD", "CSFPTRD6"],
    ),
    (
        "PKCS #11 Token Record List",
        ["", "", "CSFPTRL", "CSFPTRL6"],
    ),
    ("PKCS #11 Unwrap Key", ["", "", "CSFPUWK", "CSFPUWK6"]),
    ("PKCS #11 Verify Keyed MAC", ["", "", "CSFPHMV", "CSFPHMV6"]),
    ("PKCS #11 Wrap Key", ["", "", "CSFPWPK", "CSFPWPK6"]),
    (
        "PKDS Key Record Create",
        ["CSNDKRC", "CSNFKRC", "CSFPKRC", "CSFPKRC6"],
    ),
    (
        "PKDS Key Record Delete",
        ["CSNDKRD", "CSNFKRD", "CSFPKRD", "CSFPKRD6"],
    ),
    (
        "PKDS Key Record Read",
        ["CSNDKRR", "CSNFKRR", "CSFPKRR", "CSFPKRR6"],
    ),
    (
        "PKDS Key Record Read2",
        ["CSNDKRR2", "CSNFKRR2", "CSFPRR2", "CSFPRR26"],
    ),
    (
        "PKDS Key Record Write",
        ["CSNDKRW", "CSNFKRW", "CSFPKRW", "CSFPKRW6"],
    ),
    (
        "Prohibit Export",
        ["CSNBPEX", "CSNEPEX", "CSFPEX", "CSFPEX6"],
    ),
    (
        "Prohibit Export Extended",
        ["CSNBPEXX", "CSNEPEXX", "CSFPEXX", "CSFPEXX6"],
    ),
    (
        "Public Infrastructure Certificate",
        ["CSNDPIC", "CSNFPIC", "CSFPIC", "CSFPIC6"],
    ),
    (
        "Random Number Generate",
        ["CSNBRNG", "CSNERNG", "CSFRNG", "CSFRNG6"],
    ),
    (
        "Random Number Generate",
        ["CSNBRNGL", "CSNERNGL", "CSFRNGL", "CSFRNGL6"],
    ),
    (
        "Recover PIN from Offset",
        ["CSNBPFO", "CSNEPFO", "CSFPFO", "CSFPFO6"],
    ),
    (
        "Remote Key Export",
        ["CSNDRKX", "CSNFRKX", "CSFRKX", "CSFRKX6"],
    ),
    (
        "Restrict Key Attribute",
        ["CSNBRKA", "CSNERKA", "CSFRKA", "CSFRKA6"],
    ),
    (
        "Retained Key Delete",
        ["CSNDRKD", "CSNFRKD", "CSFRKD", "CSFRKD6"],
    ),
    (
        "Retained Key List",
        ["CSNDRKL", "CSNFRKL", "CSFRKL", "CSFRKL6"],
    ),
    ("SAF ACEE Selection", ["", "", "CSFACEE", "CSFACEE6"]),
    (
        "Secure Key Import",
        ["CSNBSKI", "CSNESKI", "CSFSKI", "CSFSKI6"],
    ),
    (
        "Secure Key Import2",
        ["CSNBSKI2", "CSNESKI2", "CSFSKI2", "CSFSKI26"],
    ),
    (
        "Secure Messaging for Keys",
        ["CSNBSKY", "CSNESKY", "CSFSKY", "CSFSKY6"],
    ),
    (
        "Secure Messaging for PINs",
        ["CSNBSPN", "CSNESPN", "CSFSPN", "CSFSPN6"],
    ),
    (
        "SET Block Compose",
        ["CSNDSBC", "CSNFSBC", "CSFSBC", "CSFSBC6"],
    ),
    (
        "SET Block Decompose",
        ["CSNDSBD", "CSNFSBD", "CSFSBD", "CSFSBD6"],
    ),
    (
        "Symmetric Algorithm Decipher",
        ["CSNBSAD", "CSNESAD", "CSFSAD", "CSFSAD6"],
    ),
    (
        "Symmetric Algorithm Decipher",
        ["CSNBSAD1", "CSNESAD1", "CSFSAD1", "CSFSAD16"],
    ),
    (
        "Symmetric Algorithm Encipher",
        ["CSNBSAE", "CSNESAE", "CSFSAE", "CSFSAE6"],
    ),
    (
        "Symmetric Algorithm Encipher",
        ["CSNBSAE1", "CSNESAE1", "CSFSAE1", "CSFSAE16"],
    ),
    (
        "Symmetric Key Decipher",
        ["CSNBSYD", "CSNESYD", "CSFSYD", "CSFSYD6"],
    ),
    (
        "Symmetric Key Decipher",
        ["CSNBSYD1", "CSNESYD1", "CSFSYD1", "CSFSYD16"],
    ),
    (
        "Symmetric Key Encipher",
        ["CSNBSYE", "CSNESYE", "CSFSYE", "CSFSYE6"],
    ),
    (
        "Symmetric Key Encipher",
        ["CSNBSYE1", "CSNESYE1", "CSFSYE1", "CSFSYE16"],
    ),
    (
        "Symmetric Key Export",
        ["CSNDSYX", "CSNFSYX", "CSFSYX", "CSFSYX6"],
    ),
    (
        "Symmetric Key Export with Data",
        ["CSNDSXD", "CSNFSXD", "CSFSXD", "CSFSXD6"],
    ),
    (
        "Symmetric Key Generate",
        ["CSNDSYG", "CSNFSYG", "CSFSYG", "CSFSYG6"],
    ),
    (
        "Symmetric Key Import",
        ["CSNDSYI", "CSNFSYI", "CSFSYI", "CSFSYI6"],
    ),
    (
        "Symmetric Key Import2",
        ["CSNDSYI2", "CSNFSYI2", "CSFSYI2", "CSFSYI26"],
    ),
    (
        "Symmetric MAC Generate",
        ["CSNBSMG", "CSNESMG", "CSFSMG", "CSFSMG6"],
    ),
    (
        "Symmetric MAC Generate",
        ["CSNBSMG1", "CSNESMG1", "CSFSMG1", "CSFSMG16"],
    ),
    (
        "Symmetric MAC Verify",
        ["CSNBSMV", "CSNESMV", "CSFSMV", "CSFSMV6"],
    ),
    (
        "Symmetric MAC Verify",
        ["CSNBSMV1", "CSNESMV1", "CSFSMV1", "CSFSMV16"],
    ),
    (
        "TR-31 Create",
        ["CSNBT31C", "CSNET31C", "CSFT31C", "CSFT31C6"],
    ),
    (
        "TR-31 Import",
        ["CSNBT31I", "CSNET31I", "CSFT31I", "CSFT31I6"],
    ),
    (
        "TR-31 Optional Data Build",
        ["CSNBT31O", "CSNET31O", "CSFT31O", "CSFT31O6"],
    ),
    (
        "TR-31 Optional Data Read",
        ["CSNBT31R", "CSNET31R", "CSFT31R", "CSFT31R6"],
    ),
    (
        "TR-31 Parse",
        ["CSNBT31P", "CSNET31P", "CSFT31P", "CSFT31P6"],
    ),
    (
        "TR-31 Translate",
        ["CSNBT31X", "CSNET31X", "CSFT31X", "CSFT31X6"],
    ),
    (
        "TR-34 Bind-Begin",
        ["CSNDT34B", "CSNFT34B", "CSFT34B", "CSFT34B6"],
    ),
    (
        "TR-34 Bind-Complete",
        ["CSNDT34C", "CSNFT34C", "CSFT34C", "CSFT34C6"],
    ),
    (
        "TR-34 Key Distribution",
        ["CSNDT34D", "CSNFT34D", "CSFT34D", "CSFT34D6"],
    ),
    (
        "TR-34 Key Receive",
        ["CSNDT34R", "CSNFT34R", "CSFT34R", "CSFT34R6"],
    ),
    (
        "Transaction Validation",
        ["CSNBTRV", "CSNETRV", "CSFTRV", "CSFTRV6"],
    ),
    (
        "Trusted Block Create",
        ["CSNDTBC", "CSNFTBC", "CSFTBC", "CSFTBC6"],
    ),
    (
        "Unique Key Derive",
        ["CSNBUKD", "CSNEUKD", "CSFUKD", "CSFUKD6"],
    ),
    (
        "VISA CVV Service Generate",
        ["CSNBCSG", "CSNECSG", "CSFCSG", "CSFCSG6"],
    ),
    (
        "VISA CVV Service Verify",
        ["CSNBCSV", "CSNECSV", "CSFCSV", "CSFCSV6"],
    ),
];

/// Entry point names that the headings of the book's chapters give and
/// Table 689 does not: the two 64-bit names it misprints, and one service
/// (chapter 18) it leaves out.
const HEADINGS: [(&str, &str, &str); 4] = [
    (
        "DK PRW Card Number Update2",
        "CSNEDCU2",
        "CCA entry point name, 64-bit",
    ),
    (
        "DK Random PIN Generate2",
        "CSNEDRG2",
        "CCA entry point name, 64-bit",
    ),
    (
        "PKCS #11 Generate Secret Key2",
        "CSFPGK2",
        "ICSF entry point name, 31-bit",
    ),
    (
        "PKCS #11 Generate Secret Key2",
        "CSFPGK26",
        "ICSF entry point name, 64-bit",
    ),
];

/// Callable services of the book's "Utilities" chapter that convert or
/// edit characters and do no cryptography (Character/Nibble Conversion,
/// Code Conversion, X9.9 Data Editing). They have the shape of a service
/// name and are left out of the inventory.
const NOT_CRYPTOGRAPHY: [&str; 5] = ["CSNBXBC", "CSNBXCB", "CSNBXEA", "CSNBXAE", "CSNB9ED"];

const FORMS: [&str; 4] = [
    "CCA entry point name, 31-bit",
    "CCA entry point name, 64-bit",
    "ICSF entry point name, 31-bit",
    "ICSF entry point name, 64-bit",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// The service name as written, upper case.
    pub service: String,
    /// The copybook the name is in. None: the source itself.
    pub file: Option<String>,
    pub line: u32,
    /// True for CALL 'NAME'; false for the name in some other literal.
    pub called: bool,
}

/// The descriptive name the book gives an entry point, and which of its
/// names this is. None for a name the book's table does not hold.
pub fn lookup(name: &str) -> Option<(&'static str, &'static str)> {
    // An empty name would match the places where the book prints N/A.
    if name.is_empty() {
        return None;
    }
    for (title, names) in TABLE.iter() {
        if let Some(k) = names.iter().position(|n| *n == name) {
            return Some((title, FORMS[k]));
        }
    }
    HEADINGS
        .iter()
        .find(|(_, n, _)| *n == name)
        .map(|(t, _, f)| (*t, *f))
}

/// True for a name with the shape the book's naming conventions give
/// callable services (chapter 1, table 1): CSNB, CSNE, CSND, CSNF or CSF,
/// then a short service name.
pub fn is_service(name: &str) -> bool {
    if NOT_CRYPTOGRAPHY.contains(&name) {
        return false;
    }
    if lookup(name).is_some() {
        return true;
    }
    let shaped = (6..=8).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    shaped
        && ["CSNB", "CSNE", "CSND", "CSNF", "CSF"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// The CycloneDX primitive and functions for a service, read off the words
/// of its title and nothing else. Where the title does not say (which
/// cipher an Encipher runs, say), the primitive is "unknown"; a service
/// that manages keys or does something CycloneDX has no word for is
/// "other".
pub fn classify(title: &str) -> (&'static str, &'static [&'static str]) {
    let has = |phrase: &str| title.contains(phrase);
    let word = |w: &str| {
        title
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|x| x == w)
    };
    if has("One-Way Hash, Sign, or Verify") {
        ("other", &["digest", "sign", "verify"])
    } else if word("Hash") {
        ("hash", &["digest"])
    } else if has("MAC Generate") || has("Generate Keyed MAC") {
        ("mac", &["tag"])
    } else if has("MAC Verify") || has("Verify Keyed MAC") {
        ("mac", &["verify"])
    } else if has("Signature Generate")
        || has("Private Key Sign")
        || has("Private Key Structure Sign")
    {
        ("signature", &["sign"])
    } else if has("Signature Verify")
        || has("Public Key Verify")
        || has("Public Key Structure Verify")
    {
        ("signature", &["verify"])
    } else if has("PKA Encrypt") || has("Public Key Structure Encrypt") {
        ("pke", &["encrypt"])
    } else if has("PKA Decrypt") || has("Private Key Structure Decrypt") {
        ("pke", &["decrypt"])
    } else if has("Diffie-Hellman") {
        ("key-agree", &["keyderive"])
    } else if word("Derive") || word("Diversified") || word("Diversify") {
        ("kdf", &["keyderive"])
    } else if word("Encipher") || word("Encrypt") {
        ("unknown", &["encrypt"])
    } else if word("Decipher") || word("Decrypt") {
        ("unknown", &["decrypt"])
    } else if has("Random Number Generate") {
        ("other", &["generate"])
    } else if has("Key Generate") || has("Generate Secret Key") || has("Generate Key Pair") {
        ("other", &["keygen"])
    } else if has("Unwrap Key") {
        ("other", &["decapsulate"])
    } else if has("Wrap Key") || has("Key Token Wrap") {
        ("other", &["encapsulate"])
    } else {
        ("other", &["other"])
    }
}

pub fn scan(src: &str) -> Result<Vec<Finding>, Diag> {
    scan_in(src, &NoLibrary)
}

/// The same, reading the copybooks that COPY names as well. A copybook
/// that is not found is an error: a list of what a program calls cannot
/// leave part of the program unread.
pub fn scan_in(src: &str, library: &dyn Library) -> Result<Vec<Finding>, Diag> {
    let lexed = expand(src, library)?;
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
        let at = lexed.sources.locate(t.line);
        let found = Finding {
            service: name,
            file: at.file,
            line: at.line,
            called,
        };
        // A copybook copied twice holds each of its names once.
        if !out.contains(&found) {
            out.push(found);
        }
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
        let known = lookup(name);
        let (title, form) = known.unwrap_or((
            "not in the book's table of entry points",
            "a name with the shape of an ICSF callable service",
        ));
        let (primitive, functions): (&str, &[&str]) = match known {
            Some((t, _)) => classify(t),
            None => ("unknown", &["unknown"]),
        };
        let description = match known {
            Some(_) => format!(
                "ICSF callable service {} ({}). Found by name only: the algorithm, mode and key length are chosen at run time and are not resolved by COBOL Neo {}.",
                title, form, VERSION
            ),
            None => format!(
                "{} has the shape of an ICSF callable service name but is not in the table of entry points COBOL Neo {} holds. Found by name only.",
                name, VERSION
            ),
        };
        s.push_str("    {\n");
        s.push_str("      \"type\": \"cryptographic-asset\",\n");
        s.push_str(&format!(
            "      \"bom-ref\": {},\n",
            q(&format!("crypto:{}", name))
        ));
        s.push_str(&format!("      \"name\": {},\n", q(name)));
        s.push_str(&format!("      \"description\": {},\n", q(&description)));
        s.push_str("      \"cryptoProperties\": {\n");
        s.push_str("        \"assetType\": \"algorithm\",\n");
        let funcs: Vec<String> = functions.iter().map(|f| q(f)).collect();
        s.push_str(&format!(
            "        \"algorithmProperties\": {{\"primitive\": {}, \"cryptoFunctions\": [{}], \"implementationPlatform\": \"s390x\", \"executionEnvironment\": \"unknown\"}}\n",
            q(primitive),
            funcs.join(", ")
        ));
        s.push_str("      },\n");
        s.push_str("      \"evidence\": {\"occurrences\": [\n");
        let mut occ: Vec<String> = Vec::new();
        for (file, findings) in sources {
            for f in findings.iter().filter(|f| f.service == *name) {
                let o = format!(
                    "        {{\"location\": {}, \"line\": {}, \"additionalContext\": {}}}",
                    q(f.file.as_deref().unwrap_or(file)),
                    f.line,
                    q(if f.called {
                        "CALL with a literal name"
                    } else {
                        "the name in a literal, as used for a dynamic CALL"
                    })
                );
                // A copybook that several sources copy is one place.
                if !occ.contains(&o) {
                    occ.push(o);
                }
            }
        }
        s.push_str(&occ.join(",\n"));
        s.push_str("\n      ]},\n");
        s.push_str("      \"properties\": [\n");
        s.push_str(&format!(
            "        {{\"name\": \"cobol-neo:service-title\", \"value\": {}}},\n",
            q(title)
        ));
        s.push_str(&format!(
            "        {{\"name\": \"cobol-neo:entry-point\", \"value\": {}}},\n",
            q(form)
        ));
        s.push_str(&format!(
            "        {{\"name\": \"cobol-neo:documented-in\", \"value\": {}}}\n",
            q(SOURCE)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_in_the_table_is_found_and_is_one_name() {
        let mut all: Vec<&str> = TABLE
            .iter()
            .flat_map(|(_, n)| n.iter().copied())
            .filter(|n| !n.is_empty())
            .collect();
        all.extend(HEADINGS.iter().map(|(_, n, _)| *n));
        assert_eq!(
            all.len(),
            197 * 4 - 2 * 38 + 4,
            "38 services have no CCA entry point names"
        );
        for n in &all {
            assert!(is_service(n), "{}", n);
            assert!((6..=8).contains(&n.len()) && n.starts_with("CS"), "{}", n);
        }
        let mut sorted = all.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            all.len(),
            "no entry point name stands for two services"
        );
    }

    #[test]
    fn names_are_looked_up_as_the_book_gives_them() {
        assert_eq!(
            lookup("CSNBSAE"),
            Some((
                "Symmetric Algorithm Encipher",
                "CCA entry point name, 31-bit"
            ))
        );
        assert_eq!(
            lookup("CSNESAE1"),
            Some((
                "Symmetric Algorithm Encipher",
                "CCA entry point name, 64-bit"
            ))
        );
        assert_eq!(
            lookup("CSFENC"),
            Some(("Encipher", "ICSF entry point name, 31-bit"))
        );
        assert_eq!(
            lookup("CSFDSG6"),
            Some((
                "Digital Signature Generate",
                "ICSF entry point name, 64-bit"
            ))
        );
        // CSFPKD is PKA Decrypt, not a PKCS #11 service, for all its prefix.
        assert_eq!(lookup("CSFPKD").map(|x| x.0), Some("PKA Decrypt"));
        assert_eq!(
            lookup("CSFPTRC6").map(|x| x.0),
            Some("PKCS #11 Token Record Create")
        );
        assert_eq!(
            lookup("CSNEDCU2").map(|x| x.0),
            Some("DK PRW Card Number Update2")
        );
        assert_eq!(lookup("CSNBZZZ"), None);
        assert_eq!(lookup(""), None);
        assert!(!is_service("") && !is_service(" "));
        assert!(
            is_service("CSNBZZZ"),
            "the shape is enough to be listed, as unclassified"
        );
        assert!(
            !is_service("CSNBXEA"),
            "code conversion is not cryptography"
        );
        assert!(!is_service("PRINTSUB") && !is_service("CSNB") && !is_service("CSNBENC IS"));
    }

    #[test]
    fn classification_reads_the_title() {
        let c = |n: &str| classify(lookup(n).unwrap().0);
        assert_eq!(c("CSNBOWH"), ("hash", &["digest"][..]));
        assert_eq!(c("CSNBENC"), ("unknown", &["encrypt"][..]));
        assert_eq!(c("CSNBSAD"), ("unknown", &["decrypt"][..]));
        assert_eq!(c("CSNBHMG"), ("mac", &["tag"][..]));
        assert_eq!(c("CSNBMVR2"), ("mac", &["verify"][..]));
        assert_eq!(c("CSNDDSV"), ("signature", &["verify"][..]));
        assert_eq!(c("CSNDPKE"), ("pke", &["encrypt"][..]));
        assert_eq!(c("CSNDEDH"), ("key-agree", &["keyderive"][..]));
        assert_eq!(c("CSFPDVK"), ("kdf", &["keyderive"][..]));
        assert_eq!(c("CSNBKGN"), ("other", &["keygen"][..]));
        assert_eq!(c("CSFPUWK"), ("other", &["decapsulate"][..]));
        assert_eq!(c("CSFPWPK"), ("other", &["encapsulate"][..]));
        // "Encrypted PIN Verify" encrypts nothing: the word is Encrypted.
        assert_eq!(c("CSNBPVR"), ("other", &["other"][..]));
        assert_eq!(c("CSNBKRR"), ("other", &["other"][..]));
    }
}
