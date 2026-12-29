use arrayvec::ArrayString;
use nom::{
    IResult, Parser as _,
    branch::alt,
    bytes::complete::{take_while_m_n, take_while1},
    character::complete::char,
    combinator::{all_consuming, map_res, opt, value, verify},
    sequence::{preceded, separated_pair, terminated},
};

use super::{float::float64, utils::array_string};
use crate::{Error, NmeaSentence, SentenceType, TEXT_PARAMETER_MAX_LEN};

/// DTM - Datum Reference
///
/// Reports the offsets between the local datum and the reference datum.
/// The parser does not apply them to the current fix.
///
/// [GPSD](https://gpsd.gitlab.io/gpsd/NMEA.html#_dtm_datum_reference)
/// also documents a short form with only the local datum and subcode.
/// See [Trimble](https://receiverhelp.trimble.com/alloy-gnss/en-us/NMEA-0183messages_GPDTM.html)
/// for the full field layout and offset signs.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DtmData {
    /// Three-character code, including user-defined `999`.
    #[cfg_attr(feature = "defmt", defmt(Display2Format))]
    pub local_datum: ArrayString<3>,
    /// Older [u-blox receivers](https://content.u-blox.com/sites/default/files/documents/M9-ADR-5.15_InterfaceDescription_UBX-22037101.pdf#page=25) may report a datum description here.
    #[cfg_attr(feature = "defmt", defmt(Debug2Format))]
    pub local_datum_subcode: Option<ArrayString<TEXT_PARAMETER_MAX_LEN>>,
    /// Latitude offset in minutes, positive north.
    pub latitude_offset: Option<f64>,
    /// Longitude offset in minutes, positive east.
    pub longitude_offset: Option<f64>,
    /// Altitude offset in meters.
    pub altitude_offset: Option<f64>,
    /// Absent in the short form.
    #[cfg_attr(feature = "defmt", defmt(Debug2Format))]
    pub reference_datum: Option<ArrayString<3>>,
}

fn datum(i: &str) -> IResult<&str, ArrayString<3>> {
    map_res(
        take_while_m_n(3, 3, |c: char| c.is_ascii_alphanumeric()),
        array_string,
    )
    .parse(i)
}

// A missing offset must have both the magnitude and the direction empty.
fn offset(positive: char, negative: char) -> impl Fn(&str) -> IResult<&str, Option<f64>> {
    move |i| {
        let magnitude = verify(float64, |v: &f64| !v.is_sign_negative());
        let direction = alt((char(positive), char(negative)));
        let pair = separated_pair(magnitude, char(','), direction)
            .map(|(v, d)| Some(if d == positive { v } else { -v }));
        alt((value(None, char(',')), pair)).parse(i)
    }
}

fn do_parse_dtm(i: &str) -> IResult<&str, DtmData> {
    let (i, local_datum) = terminated(datum, char(',')).parse(i)?;
    let subcode = take_while1(|c: char| c == ' ' || (c.is_ascii_graphic() && c != ',' && c != '*'));
    let (i, local_datum_subcode) = opt(map_res(subcode, array_string)).parse(i)?;
    let mut data = DtmData {
        local_datum,
        local_datum_subcode,
        latitude_offset: None,
        longitude_offset: None,
        altitude_offset: None,
        reference_datum: None,
    };

    if i.is_empty() {
        return Ok((i, data));
    }

    let (i, lat) = preceded(char(','), offset('N', 'S')).parse(i)?;
    let (i, lon) = preceded(char(','), offset('E', 'W')).parse(i)?;
    let (i, alt) = preceded(char(','), opt(float64)).parse(i)?;
    let (i, reference) = preceded(char(','), datum).parse(i)?;
    data.latitude_offset = lat;
    data.longitude_offset = lon;
    data.altitude_offset = alt;
    data.reference_datum = Some(reference);
    Ok((i, data))
}

/// Parse a datum reference without transforming the position.
pub fn parse_dtm(sentence: NmeaSentence<'_>) -> Result<DtmData, Error<'_>> {
    if sentence.message_id != SentenceType::DTM {
        return Err(Error::WrongSentenceHeader {
            expected: SentenceType::DTM,
            found: sentence.message_id,
        });
    }
    Ok(all_consuming(do_parse_dtm).parse(sentence.data)?.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ParseResult, parse_nmea_sentence, parse_str};

    const FULL: &str = "$GNDTM,999,A,0.25,S,1.5,W,-7.5,W84*41";

    #[test]
    fn decodes_offsets_in_minutes_and_meters() {
        let data = parse_dtm(parse_nmea_sentence(FULL).unwrap()).unwrap();
        assert_eq!(data.local_datum.as_str(), "999");
        assert_eq!(data.local_datum_subcode.as_deref(), Some("A"));
        assert_eq!(data.latitude_offset, Some(-0.25));
        assert_eq!(data.longitude_offset, Some(-1.5));
        assert_eq!(data.altitude_offset, Some(-7.5));
        assert_eq!(data.reference_datum.as_deref(), Some("W84"));

        let data =
            parse_dtm(parse_nmea_sentence("$GPDTM,EUR,,1.5,N,2.5,E,,P90*59").unwrap()).unwrap();
        assert_eq!(data.local_datum.as_str(), "EUR");
        assert_eq!(data.local_datum_subcode, None);
        assert_eq!(data.latitude_offset, Some(1.5));
        assert_eq!(data.longitude_offset, Some(2.5));
        assert_eq!(data.altitude_offset, None);
        assert_eq!(data.reference_datum.as_deref(), Some("P90"));
    }

    #[test]
    fn distinguishes_short_form_missing_offsets_and_zero() {
        let short = parse_dtm(parse_nmea_sentence("$GPDTM,W84,C*52").unwrap()).unwrap();
        assert_eq!(short.local_datum_subcode.as_deref(), Some("C"));
        assert_eq!(short.reference_datum, None);
        let blank = parse_dtm(parse_nmea_sentence("$GPDTM,W84,,,,,,,W84*4A").unwrap()).unwrap();
        assert_eq!(blank.latitude_offset, None);
        assert_eq!(blank.longitude_offset, None);
        assert_eq!(blank.reference_datum.as_deref(), Some("W84"));
        let zero = parse_dtm(parse_nmea_sentence("$GPDTM,W84,,0,N,0,E,0,W84*71").unwrap()).unwrap();
        assert_eq!(zero.latitude_offset, Some(0.0));
        assert_eq!(zero.longitude_offset, Some(0.0));
        assert_eq!(zero.altitude_offset, Some(0.0));
    }

    #[test]
    fn accepts_a_datum_description_and_a_single_axis() {
        let sentence = parse_nmea_sentence("$GPDTM,999,Local grid,,,0.5,E,+2.0,W84*34").unwrap();
        let data = parse_dtm(sentence).unwrap();
        assert_eq!(data.local_datum_subcode.as_deref(), Some("Local grid"));
        assert_eq!(data.latitude_offset, None);
        assert_eq!(data.longitude_offset, Some(0.5));
        assert_eq!(data.altitude_offset, Some(2.0));
    }

    #[test]
    fn rejects_bad_headers_incomplete_pairs_and_trailing_data() {
        let dpt = parse_nmea_sentence("$SDDPT,17.9,0.5*6D").unwrap();
        assert!(matches!(
            parse_dtm(dpt),
            Err(Error::WrongSentenceHeader { .. })
        ));
        for data in [
            "W8,,0,N,0,E,0,W84",
            "W84,,1,E,0,N,0,W84",
            "W84,,1,,0,E,0,W84",
            "W84,,1,N,,W,0,W84",
            "W84,,1,N,-2,W,0,W84",
            "W84,,1,N,2,E,NaN,W84",
            "W84,,1,N,2,E,0",
            "W84,,1,N,2,E,0,W84,extra",
        ] {
            let sentence = NmeaSentence {
                data,
                ..parse_nmea_sentence(FULL).unwrap()
            };
            assert!(parse_dtm(sentence).is_err(), "{data}");
        }
    }

    #[test]
    fn dispatch_respects_the_feature() {
        let result = parse_str(FULL);
        if cfg!(feature = "DTM") {
            let result = result.unwrap();
            assert!(matches!(result, ParseResult::DTM(_)));
            assert_eq!(SentenceType::from(&result), SentenceType::DTM);
        } else {
            assert_eq!(result, Err(Error::DisabledSentence));
        }
    }
}
