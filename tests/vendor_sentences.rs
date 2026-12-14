//! Vendor / proprietary sentence parsing (issue #90).
//!
//! Real sentences from the GNSS receivers drone GPS modules and handheld
//! aviation units actually emit: Garmin, u-blox and MediaTek (MTK). Before the
//! fix these failed `parse_nmea_sentence` with `Error::Unknown` because their
//! message ID is not a member of `SentenceType`; `parse_vendor_sentence`
//! parses them and verifies the checksum.

use nmea::{Error, SentenceType, parse_nmea_sentence, parse_vendor_sentence};

/// A real Garmin estimated-position-error sentence. `RME` is not a known
/// `SentenceType`, so the strict parser rejects it.
const PGRME: &str = "$PGRME,3.0,M,10.0,M,3.0,M*1F";
/// A real u-blox DOP / interface sentence (`PUBX`).
const PUBX: &str = "$PUBX,41,1,0003,0007,1854,2346,0,0*24";
/// A real u-blox time-pulse configuration sentence (`PMTC`).
const PMTC: &str = "$PMTC,1,1.0,0.0,0.0*14";
/// A real MediaTek query used by drone GPS modules (`PMTK500`).
const PMTK: &str = "$PMTK500,1*2A";
/// A real Garmin map-datum sentence with a text field containing a space.
const PGRMM: &str = "$PGRMM,WGS 84*06";
/// A standard sentence for contrast; `GGA` is a known `SentenceType`.
const GGA: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";

#[test]
fn vendor_sentences_parse() {
    let v = parse_vendor_sentence(PGRME).expect("PGRME must parse");
    assert_eq!(v.talker_id, "PG");
    assert_eq!(v.message_id, "RME");
    assert_eq!(v.data, "3.0,M,10.0,M,3.0,M");
    assert_eq!(v.checksum, 0x1F);

    let v = parse_vendor_sentence(PUBX).expect("PUBX must parse");
    assert_eq!(v.talker_id, "PU");
    assert_eq!(v.message_id, "BX");
    assert_eq!(v.data, "41,1,0003,0007,1854,2346,0,0");

    let v = parse_vendor_sentence(PMTC).expect("PMTC must parse");
    assert_eq!(v.talker_id, "PM");
    assert_eq!(v.message_id, "TC");

    let v = parse_vendor_sentence(PMTK).expect("PMTK must parse");
    assert_eq!(v.talker_id, "PM");
    // MTK appends the command number to the message ID; the lenient parser
    // keeps the whole span up to the first comma rather than guessing.
    assert_eq!(v.message_id, "TK500");
    assert_eq!(v.data, "1");

    // Text payload may contain spaces.
    let v = parse_vendor_sentence(PGRMM).expect("PGRMM must parse");
    assert_eq!(v.message_id, "RMM");
    assert_eq!(v.data, "WGS 84");
}

#[test]
fn vendor_message_id_is_not_truncated() {
    // The strict parser reads exactly 3 characters as the message ID. Vendor
    // IDs have no fixed length, so the lenient parser keeps the whole span up
    // to the first comma (`TK500`, not `TK`).
    let v = parse_vendor_sentence("$PMTK500,1*2A").unwrap();
    assert_eq!(v.message_id, "TK500");
    assert_ne!(v.message_id, "TK");

    let v = parse_vendor_sentence("$PGRMF,161031,0,5130.02,N,00046.34,W,0,0*53").unwrap();
    assert_eq!(v.talker_id, "PG");
    assert_eq!(v.message_id, "RMF");
}

#[test]
fn calc_checksum_matches_parsed_checksum() {
    for s in [PGRME, PUBX, PMTC, PMTK, PGRMM] {
        let v = parse_vendor_sentence(s).unwrap();
        assert_eq!(v.calc_checksum(), v.checksum, "checksum mismatch for {s}");
    }
}

#[test]
fn bad_checksum_is_rejected() {
    // Flip the last checksum digit of PGRME (1F -> 1E).
    let err = parse_vendor_sentence("$PGRME,3.0,M,10.0,M,3.0,M*1E").unwrap_err();
    assert!(matches!(err, Error::ChecksumMismatch { .. }), "got {err:?}");
}

#[test]
fn terminators_are_accepted() {
    assert!(parse_vendor_sentence("$PGRME,3.0,M,10.0,M,3.0,M*1F\r\n").is_ok());
    assert!(parse_vendor_sentence("$PGRME,3.0,M,10.0,M,3.0,M*1F\n").is_ok());
    assert!(parse_vendor_sentence("$PGRME,3.0,M,10.0,M,3.0,M*1F\r").is_ok());
}

#[test]
fn known_sentences_are_unaffected() {
    // The strict path still works for known types ...
    let s = parse_nmea_sentence(GGA).unwrap();
    assert_eq!(s.talker_id, "GP");
    assert_eq!(s.message_id, SentenceType::GGA);
    // The lenient vendor parser also accepts a known message ID verbatim.
    let v = parse_vendor_sentence(GGA).unwrap();
    assert_eq!(v.message_id, "GGA");

    // The high-level parser still returns GGA data when the feature is on.
    #[cfg(feature = "GGA")]
    assert!(matches!(
        nmea::parse_str(GGA),
        Ok(nmea::ParseResult::GGA(_))
    ));
}

#[test]
fn strict_parser_still_rejects_unknown_types() {
    // Documents the behaviour the vendor parser works around: the strict
    // parser cannot represent RME, so it errors instead of returning the data.
    assert!(parse_nmea_sentence(PGRME).is_err());
}
