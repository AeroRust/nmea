use crate::decimal::Decimal;

use nom::{IResult, Parser as _, character::complete::char, combinator::opt};

use crate::{Error, SentenceType, parse::NmeaSentence};

/// MDA - Meterological Composite
///
/// <https://gpsd.gitlab.io/gpsd/NMEA.html#_mda_meteorological_composite>
///
/// ```text
///          1   2  3    4  5  6 7 8  9 10 11 12 13 14 15 16 17 18 19 20 21
///          |   |  |    |  |  | | |  |  |  |  |  |  |  |  |  |  |  |  |  |
///  $--MDA,n.nn,I,n.nnn,B,n.n,C,n.C,n.n,n,n.n,C,n.n,T,n.n,M,n.n,N,n.n,M*hh<CR><LF>
/// ```
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Debug, PartialEq)]
pub struct MdaData {
    /// Pressure in inches of mercury
    pub pressure_in_hg: Option<Decimal>,
    /// Pressure in bars
    pub pressure_bar: Option<Decimal>,
    /// Air temp, deg celsius
    pub air_temp_deg: Option<Decimal>,
    /// Water temp, deg celsius
    pub water_temp_deg: Option<Decimal>,
    /// Relative humidity, percent
    pub rel_humidity: Option<Decimal>,
    /// Absolute humidity, percent
    pub abs_humidity: Option<Decimal>,
    /// Dew point, degrees celsius
    pub dew_point: Option<Decimal>,
    /// True Wind Direction, NED degrees
    pub wind_direction_true: Option<Decimal>,
    /// Magnetic Wind Direction, NED degrees
    pub wind_direction_magnetic: Option<Decimal>,
    /// Wind speed knots
    pub wind_speed_knots: Option<Decimal>,
    /// Wind speed meters/second
    pub wind_speed_ms: Option<Decimal>,
}

/// # Parse MDA message
///
/// Information from mda:
///
/// NMEA 0183 standard Wind Speed and Angle, in relation to the vessel’s bow/centerline.
/// <https://gpsd.gitlab.io/gpsd/NMEA.html#_mda_meteorological_composite>
///
///  Example: `$WIMDA,29.7544,I,1.0076,B,35.5,C,17.5,C,42.1,30.6,20.6,C,116.4,T,107.7,M,1.2,N,0.6,M*66`
///
///
/// 1. 29.7544     Pressure in inches of mercury
/// 2. I
/// 3. 1.0076      Pressure in bars
/// 4. B
/// 5. 35.5        Air temp, deg celsius
/// 6. C
/// 7. 17.5        Water temp, deg celsius
/// 8. C
/// 9. 42.1        Relative humidity, percent
/// 10. 30.6       Absolute humidity, percent
/// 11. 20.6       Dew point, degrees celsius
/// 12. C
/// 13. 116.4      True Wind Direction, NED degrees
/// 14. T
/// 15. 107.7      Magnetic Wind Direction, NED degrees
/// 16. M
/// 17. 1.2        Wind speed knots
/// 18. N
/// 19. 0.6        Wind speed meters/second
/// 20. M
/// 21. *16        Mandatory NMEA checksum
///
pub fn parse_mda(sentence: NmeaSentence<'_>) -> Result<MdaData, Error<'_>> {
    if sentence.message_id != SentenceType::MDA {
        Err(Error::WrongSentenceHeader {
            expected: SentenceType::MDA,
            found: sentence.message_id,
        })
    } else {
        Ok(do_parse_mda(sentence.data)?.1)
    }
}

fn do_parse_mda(i: &str) -> IResult<&str, MdaData> {
    let (i, pressure_in_hg) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('I')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, pressure_bar) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('B')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, air_temp_deg) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('C')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, water_temp_deg) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('C')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, rel_humidity) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, abs_humidity) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, dew_point) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('C')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, wind_direction_true) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('T')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, wind_direction_magnetic) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('M')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, wind_speed_knots) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('N')).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, wind_speed_ms) = opt(crate::decimal::decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = opt(char('M')).parse(i)?;

    Ok((
        i,
        MdaData {
            pressure_in_hg,
            pressure_bar,
            air_temp_deg,
            water_temp_deg,
            rel_humidity,
            abs_humidity,
            dew_point,
            wind_direction_true,
            wind_direction_magnetic,
            wind_speed_knots,
            wind_speed_ms,
        },
    ))
}

#[cfg(test)]
mod tests {
    use crate::decimal::dec;

    use super::*;
    use crate::parse::parse_nmea_sentence;

    #[test]
    fn test_parse_mda() {
        // Partial sentence from AirMax 150 model weather station
        let s = parse_nmea_sentence(
            "$WIMDA,29.7544,I,1.0076,B,35.5,C,,,42.1,,20.6,C,116.4,T,107.7,M,1.2,N,0.6,M*66",
        )
        .unwrap();
        assert_eq!(s.checksum, s.calc_checksum());
        assert_eq!(s.checksum, 0x66);
        let mda_data = parse_mda(s).unwrap();
        assert_eq!(mda_data.pressure_in_hg.unwrap(), dec("29.7544"));
        assert_eq!(mda_data.pressure_bar.unwrap(), dec("1.0076"));
        assert_eq!(mda_data.air_temp_deg.unwrap(), dec("35.5"));
        assert!(mda_data.water_temp_deg.is_none());
        assert_eq!(mda_data.rel_humidity.unwrap(), dec("42.1"));
        assert!(mda_data.abs_humidity.is_none());
        assert_eq!(mda_data.dew_point.unwrap(), dec("20.6"));
        assert_eq!(mda_data.wind_direction_true.unwrap(), dec("116.4"));
        assert_eq!(mda_data.wind_direction_magnetic.unwrap(), dec("107.7"));
        assert_eq!(mda_data.wind_speed_knots.unwrap(), dec("1.2"));
        assert_eq!(mda_data.wind_speed_ms.unwrap(), dec("0.6"));
    }
}
