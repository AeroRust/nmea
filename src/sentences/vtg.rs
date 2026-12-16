use crate::decimal::Decimal;

use nom::{IResult, Parser as _, character::complete::char, combinator::opt};

use crate::{Error, SentenceType, parse::NmeaSentence};

/// VTG - Track made good and Ground speed
///
/// <https://gpsd.gitlab.io/gpsd/NMEA.html#_vtg_track_made_good_and_ground_speed>
///
/// ```text
///          1  2  3  4  5  6  7  8 9
///          |  |  |  |  |  |  |  | |
///  $--VTG,x.x,T,x.x,M,x.x,N,x.x,K*hh<CR><LF>
/// ```
///
// NMEA 2.3:
///
/// ```text
///  $--VTG,x.x,T,x.x,M,x.x,N,x.x,K,m*hh<CR><LF>
/// ```
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VtgData {
    pub true_course: Option<Decimal>,
    pub speed_over_ground: Option<Decimal>,
}

fn do_parse_vtg(i: &str) -> IResult<&str, VtgData> {
    let (i, true_course) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('T')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _magn_course) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('M')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, knots_ground_speed) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('N')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, kph_ground_speed) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('K')).parse(i)?;

    Ok((
        i,
        VtgData {
            true_course,
            speed_over_ground: match (knots_ground_speed, kph_ground_speed) {
                (Some(val), _) => Some(val),
                (_, Some(val)) => Some(val / Decimal::from_scaled(1_852_000_000)),
                (None, None) => None,
            },
        },
    ))
}

/// # Parse VTG message
///
/// From <http://aprs.gids.nl/nmea/#vtg>
///
/// Track Made Good and Ground Speed.
///
/// eg1. `$GPVTG,360.0,T,348.7,M,000.0,N,000.0,K*43`
/// eg2. `$GPVTG,054.7,T,034.4,M,005.5,N,010.2,K`
///
///
/// `054.7,T`      True track made good
/// `034.4,M`      Magnetic track made good
/// `005.5,N`      Ground speed, knots
/// `010.2,K`      Ground speed, Kilometers per hour
///
///
/// eg3. `$GPVTG,t,T,,,s.ss,N,s.ss,K*hh`
/// 1    = Track made good
/// 2    = Fixed text 'T' indicates that track made good is relative to true north
/// 3    = not used
/// 4    = not used
/// 5    = Speed over ground in knots
/// 6    = Fixed text 'N' indicates that speed over ground in in knots
/// 7    = Speed over ground in kilometers/hour
/// 8    = Fixed text 'K' indicates that speed over ground is in kilometers/hour
/// 9    = Checksum
/// The actual track made good and speed relative to the ground.
///
/// $--VTG,x.x,T,x.x,M,x.x,N,x.x,K
/// x.x,T = Track, degrees True
/// x.x,M = Track, degrees Magnetic
/// x.x,N = Speed, knots
/// x.x,K = Speed, Km/hr
pub fn parse_vtg(sentence: NmeaSentence<'_>) -> Result<VtgData, Error<'_>> {
    if sentence.message_id != SentenceType::VTG {
        Err(Error::WrongSentenceHeader {
            expected: SentenceType::VTG,
            found: sentence.message_id,
        })
    } else {
        Ok(do_parse_vtg(sentence.data)?.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decimal::dec;
    use crate::{Error, parse::parse_nmea_sentence};

    fn run_parse_vtg(line: &str) -> Result<VtgData, Error<'_>> {
        let s = parse_nmea_sentence(line).expect("VTG sentence initial parse failed");
        assert_eq!(s.checksum, s.calc_checksum());
        parse_vtg(s)
    }

    #[test]
    fn test_parse_vtg() {
        assert_eq!(
            VtgData {
                true_course: None,
                speed_over_ground: None,
            },
            run_parse_vtg("$GPVTG,,T,,M,,N,,K,N*2C").unwrap()
        );
        assert_eq!(
            VtgData {
                true_course: Some(dec("360.")),
                speed_over_ground: Some(dec("0.")),
            },
            run_parse_vtg("$GPVTG,360.0,T,348.7,M,000.0,N,000.0,K*43").unwrap()
        );
        assert_eq!(
            VtgData {
                true_course: Some(dec("54.7")),
                speed_over_ground: Some(dec("5.5")),
            },
            run_parse_vtg("$GPVTG,054.7,T,034.4,M,005.5,N,010.2,K*48").unwrap()
        );
    }

    #[test]
    fn kph_fallback_converts_to_knots() {
        let (_, data) = do_parse_vtg("054.7,T,034.4,M,,N,010.2,K,").unwrap();
        assert_eq!(data.true_course, Some(dec("54.7")));
        assert_eq!(data.speed_over_ground, Some(dec("5.507559395")));
    }

    #[test]
    fn wrong_sentence_header_is_reported() {
        let sentence = NmeaSentence {
            talker_id: "GP",
            message_id: SentenceType::GGA,
            data: "",
            checksum: 0,
        };
        assert_eq!(
            parse_vtg(sentence),
            Err(Error::WrongSentenceHeader {
                expected: SentenceType::VTG,
                found: SentenceType::GGA,
            })
        );
    }
}
