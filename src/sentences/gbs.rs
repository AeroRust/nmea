use crate::decimal::Decimal;

use chrono::NaiveTime;
use nom::{IResult, Parser as _, character::complete::char, combinator::opt};

use crate::{
    Error, SentenceType,
    parse::NmeaSentence,
    sentences::utils::{number, parse_hms},
};

/// GBS - GPS Satellite Fault Detection
///
/// <https://gpsd.gitlab.io/gpsd/NMEA.html#_gbs_gps_satellite_fault_detection>
///
/// ```text
/// 1      2   3   4   5   6   7   8   9
/// |      |   |   |   |   |   |   |   |
/// $--GBS,hhmmss.ss,x.x,x.x,x.x,x.x,x.x,x.x,x.x*hh<CR><LF>
/// ```
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GbsData {
    #[cfg_attr(feature = "defmt", defmt(Debug2Format))]
    pub time: Option<NaiveTime>,
    pub lat_error: Option<Decimal>,
    pub lon_error: Option<Decimal>,
    pub alt_error: Option<Decimal>,
    pub most_likely_failed_sat: Option<u8>,
    pub missed_probability: Option<Decimal>,
    pub bias_estimate: Option<Decimal>,
    pub bias_standard_deviation: Option<Decimal>,
}

/// GBS - GPS Satellite Fault Detection
///
/// ```text
/// 1      2   3   4   5   6   7   8   9
/// |      |   |   |   |   |   |   |   |
/// $--GBS,hhmmss.ss,x.x,x.x,x.x,x.x,x.x,x.x,x.x*hh<CR><LF>
/// ```
fn do_parse_gbs(i: &str) -> IResult<&str, GbsData> {
    // 1. UTC time of the GGA or GNS fix associated with this sentence. hh is hours, mm is minutes, ss.ss is seconds
    let (i, time) = opt(parse_hms).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 2. Expected 1-sigma error in latitude (meters)
    let (i, lat_error) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 3. Expected 1-sigma error in longitude (meters)
    let (i, lon_error) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 4. Expected 1-sigma error in altitude (meters)
    let (i, alt_error) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 5. ID of most likely failed satellite (1 to 138)
    let (i, most_likely_failed_sat) = opt(number::<u8>).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 6. Probability of missed detection for most likely failed satellite
    let (i, missed_probability) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 7. Estimate of bias in meters on most likely failed satellite
    let (i, bias_estimate) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    // 8. Standard deviation of bias estimate
    let (i, bias_standard_deviation) = opt(crate::decimal::decimal).parse(i)?;
    // 9. Checksum

    Ok((
        i,
        GbsData {
            time,
            lat_error,
            lon_error,
            alt_error,
            most_likely_failed_sat,
            missed_probability,
            bias_estimate,
            bias_standard_deviation,
        },
    ))
}

/// # Parse BOD message
///
/// See: <https://gpsd.gitlab.io/gpsd/NMEA.html#_gbs_gps_satellite_fault_detection>
pub fn parse_gbs(sentence: NmeaSentence<'_>) -> Result<GbsData, Error<'_>> {
    if sentence.message_id != SentenceType::GBS {
        Err(Error::WrongSentenceHeader {
            expected: SentenceType::GBS,
            found: sentence.message_id,
        })
    } else {
        Ok(do_parse_gbs(sentence.data)?.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decimal::dec;
    use crate::parse::parse_nmea_sentence;

    fn run_parse_gbs(line: &str) -> Result<GbsData, Error<'_>> {
        let s = parse_nmea_sentence(line).expect("GBS sentence initial parse failed");
        assert_eq!(s.checksum, s.calc_checksum());
        parse_gbs(s)
    }

    #[test]
    fn test_parse_gbs_error_estimates_in_meters() {
        assert_eq!(
            GbsData {
                time: NaiveTime::from_hms_opt(23, 54, 58),
                lat_error: Some(dec("1.4")),
                lon_error: Some(dec("1.3")),
                alt_error: Some(dec("3.1")),
                most_likely_failed_sat: Some(3),
                missed_probability: None,
                bias_estimate: Some(dec("-21.4")),
                bias_standard_deviation: Some(dec("3.8")),
            },
            run_parse_gbs("$GPGBS,235458.00,1.4,1.3,3.1,03,,-21.4,3.8*5B").unwrap()
        );
    }

    #[test]
    fn test_parse_gbs_empty_fields() {
        assert_eq!(
            GbsData {
                time: NaiveTime::from_hms_opt(18, 16, 4),
                lat_error: None,
                lon_error: None,
                alt_error: None,
                most_likely_failed_sat: None,
                missed_probability: None,
                bias_estimate: None,
                bias_standard_deviation: None,
            },
            run_parse_gbs("$GNGBS,181604.00,,,,,,,*7B").unwrap()
        );
    }

    #[test]
    fn test_parse_gbs_rejects_coordinate_fields() {
        assert!(
            run_parse_gbs("$GPGBS,235458.00,4916.45,N,12311.12,W,3.1,03,,-21.4,3.8*7D").is_err()
        );
    }
}
