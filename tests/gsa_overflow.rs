#![cfg(all(feature = "GSA", feature = "GLL"))]

use nmea::{Error, Nmea};

// Builds a GNGSA sentence containing 12 consecutive satellite IDs.
fn make_gngsa_sentence(first_satellite_id: u32) -> String {
    let satellite_ids = (first_satellite_id..first_satellite_id + 12)
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let body = format!("GNGSA,A,3,{satellite_ids},1.0,0.8,0.6,1");
    let checksum = body.bytes().fold(0, |sum, byte| sum ^ byte);
    format!("${body}*{checksum:02X}")
}

// Fills the accumulator with satellite IDs 1 through 72 across six GSA sentences.
fn nmea_with_full_gsa_accumulator() -> Nmea {
    let mut nmea = Nmea::default();
    nmea.parse(&make_gngsa_sentence(1)).unwrap();
    nmea.parse(&make_gngsa_sentence(13)).unwrap();
    nmea.parse(&make_gngsa_sentence(25)).unwrap();
    nmea.parse(&make_gngsa_sentence(37)).unwrap();
    nmea.parse(&make_gngsa_sentence(49)).unwrap();
    nmea.parse(&make_gngsa_sentence(61)).unwrap();
    nmea
}

#[test]
fn gsa_accepts_72_satellites() {
    // The accumulator accepts all 72 unique satellite identities.
    let nmea = nmea_with_full_gsa_accumulator();
    assert_eq!(nmea.fix_satellites_prns.as_ref().unwrap().len(), 72);
}

#[test]
fn parse_reports_gsa_overflow() {
    // Adding a new satellite to a full accumulator returns a capacity error through parse.
    let mut nmea = nmea_with_full_gsa_accumulator();
    let sentence = make_gngsa_sentence(73);

    assert_eq!(
        nmea.parse(&sentence),
        Err(Error::CapacityExceeded(
            "GSA satellite accumulator capacity exceeded"
        ))
    );
}

#[test]
fn parse_for_fix_reports_gsa_overflow() {
    // The parse_for_fix entry point also propagates the capacity error.
    let mut nmea = nmea_with_full_gsa_accumulator();
    let sentence = make_gngsa_sentence(73);

    assert_eq!(
        nmea.parse_for_fix(&sentence),
        Err(Error::CapacityExceeded(
            "GSA satellite accumulator capacity exceeded"
        ))
    );
}

#[test]
fn gsa_accepts_duplicates_when_full() {
    // Already stored satellites need no additional capacity and remain accepted.
    let mut nmea = nmea_with_full_gsa_accumulator();
    let sentence = make_gngsa_sentence(1);

    nmea.parse(&sentence).unwrap();

    assert_eq!(nmea.fix_satellites_prns.as_ref().unwrap().len(), 72);
}

#[test]
fn parse_recovers_after_gsa_overflow() {
    // After overflow, a non-GSA sentence ends the cycle; the next GSA starts a fresh list.
    let mut nmea = nmea_with_full_gsa_accumulator();
    nmea.parse(&make_gngsa_sentence(73)).unwrap_err();

    nmea.parse("$GPGLL,4916.45,N,12311.12,W,225444,A,*1D")
        .unwrap();
    nmea.parse(&make_gngsa_sentence(1)).unwrap();

    assert_eq!(nmea.fix_satellites_prns.as_ref().unwrap().len(), 12);
}

#[test]
fn parse_for_fix_recovers_after_gsa_overflow() {
    // The same cycle recovery works through parse_for_fix.
    let mut nmea = nmea_with_full_gsa_accumulator();
    nmea.parse_for_fix(&make_gngsa_sentence(73)).unwrap_err();

    nmea.parse_for_fix("$GPGLL,4916.45,N,12311.12,W,225444,A,*1D")
        .unwrap();
    nmea.parse_for_fix(&make_gngsa_sentence(1)).unwrap();

    assert_eq!(nmea.fix_satellites_prns.as_ref().unwrap().len(), 12);
}
